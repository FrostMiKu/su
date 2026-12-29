use su_core::model::{
    CoreCmd, CoreEvent, DeleteMode, LinkStyle, MarkdownBlock, RefactorAction, RichSpan,
    SuggestMode, format_journal_day, today_journal_day,
};
use su_core::parser::{
    find_unlinked_occurrences, parse_inline_spans, parse_markdown_blocks,
    split_markdown_into_block_sources, toggle_task_checkbox,
};
use su_core::storage::SuStorage;
use su_core::worker::SuWorkerHandle;

#[test]
fn parser_handles_wikilinks_hashtags_cjk_and_immunities() {
    let md = "\
# 今日复盘

早上和 [[老王|王哥]] 去了 [[公园]]，加班到十点#吐槽，然后写了点 C# 和 v1#2。
参考链接 [mirui](https://mirui.rs/#demos) 和裸链 https://mirui.rs/#guide 。
行内代码 `#[model]` 和代码块不应被识别：
```rust
#[model]
struct Foo { /* #inside_code [[nope]] */ }
```
最后打个多级标签 #情绪/平静，再来一个带标点截断 #健康/跑步（5km）和转义 \\#假标签。";

    let spans = parse_inline_spans(md);
    let summary: Vec<(LinkStyle, &str, Option<&str>, &str)> = spans
        .iter()
        .map(|s| {
            (
                s.style,
                s.target.as_str(),
                s.display_text.as_deref(),
                &md[s.byte_start..s.byte_end],
            )
        })
        .collect();

    assert_eq!(
        summary,
        vec![
            (LinkStyle::WikiLink, "老王", Some("王哥"), "[[老王|王哥]]"),
            (LinkStyle::WikiLink, "公园", None, "[[公园]]"),
            (LinkStyle::Hashtag, "吐槽", None, "#吐槽"),
            (LinkStyle::Hashtag, "情绪/平静", None, "#情绪/平静"),
            (LinkStyle::Hashtag, "健康/跑步", None, "#健康/跑步"),
        ]
    );

    let blocks = parse_markdown_blocks(md);
    assert!(matches!(
        blocks.first(),
        Some(MarkdownBlock::Heading { level: 1, .. })
    ));
    assert!(blocks.iter().any(|b| matches!(
        b,
        MarkdownBlock::CodeBlock {
            lang: Some(lang),
            ..
        } if lang == "rust"
    )));
}

#[test]
fn markdown_blocks_parse_rich_inline_styles_and_toggle_tasks() {
    let md = "\
## 今日计划

- [ ] 和 **[[老王]]** 核对 `API` 与 ~~旧方案~~ #工作/架构
- [x] 整理 *会议纪要*

> 保持专注，一次只做一件事

---";

    let blocks = parse_markdown_blocks(md);
    assert!(matches!(blocks[0], MarkdownBlock::Heading { level: 2, .. }));

    let (checked_0, byte_0, spans_0) = match &blocks[1] {
        MarkdownBlock::TaskItem {
            checked,
            checkbox_byte,
            spans,
            ..
        } => (*checked, *checkbox_byte, spans),
        other => panic!("expected first TaskItem, got {other:?}"),
    };
    assert!(!checked_0);
    assert!(spans_0.iter().any(|s| matches!(
        s,
        RichSpan::WikiLink { target, style, .. } if target == "老王" && style.bold
    )));
    assert!(spans_0.iter().any(|s| matches!(
        s,
        RichSpan::Text { text, style } if text == "API" && style.code
    )));
    assert!(spans_0.iter().any(|s| matches!(
        s,
        RichSpan::Text { text, style } if text == "旧方案" && style.strikethrough
    )));
    assert!(spans_0.iter().any(|s| matches!(
        s,
        RichSpan::Hashtag { tag, .. } if tag == "工作/架构"
    )));

    let toggled = toggle_task_checkbox(md, byte_0).expect("checkbox should toggle");
    assert!(toggled.contains("- [x] 和 **[[老王]]**"));
    let toggled_back = toggle_task_checkbox(&toggled, byte_0).expect("checkbox should toggle back");
    assert_eq!(toggled_back, md);

    assert!(blocks.iter().any(|b| matches!(b, MarkdownBlock::BlockQuote { .. })));
    assert!(blocks.iter().any(|b| matches!(b, MarkdownBlock::Rule)));

    let chunks = split_markdown_into_block_sources(md);
    assert_eq!(chunks.len(), 5, "heading + 2 tasks + blockquote + rule = 5 independent AST blocks");
    assert_eq!(chunks[0], "## 今日计划");
    assert!(chunks[1].starts_with("- [ ] 和 **[[老王]]**"));
    assert!(chunks[2].starts_with("- [x] 整理"));
    assert!(chunks[3].starts_with("> 保持专注"));
    assert_eq!(chunks[4], "---");
}

#[test]
fn unified_page_model_cross_date_backlinks_and_standalone_pages() {
    let mut storage = SuStorage::open_in_memory().unwrap();

    // 1. Write a block on today's journal page referencing a future date page [[2026-12-31]] and [[老王]]
    storage
        .create_block(
            "2026-12-29",
            "记得在 [[2026-12-31]] 给 [[老王]] 发送年终复盘",
        )
        .unwrap();

    // 2. Standalone topic page "老王" also holds its own blocks
    storage
        .create_block("老王", "大学室友，Rust 架构专家")
        .unwrap();

    // 3. Opening future date page "2026-12-31" automatically shows the incoming backlink from 2026-12-29
    let future_view = storage.load_page_view("2026-12-31").unwrap();
    assert_eq!(future_view.page.journal_day, Some(20261231));
    assert_eq!(future_view.blocks.len(), 0);
    assert_eq!(future_view.backlinks.len(), 1);
    assert_eq!(future_view.backlinks[0].page_name, "2026-12-29");

    // 4. Opening "老王" shows both its own block and its backlink from 2026-12-29
    let wang_view = storage.load_page_view("老王").unwrap();
    assert_eq!(wang_view.page.journal_day, None);
    assert_eq!(wang_view.blocks.len(), 1);
    assert_eq!(wang_view.backlinks.len(), 1);
    assert_eq!(wang_view.backlinks[0].page_name, "2026-12-29");
}

#[test]
fn unified_page_for_wikilink_and_hashtag_plus_orphan_policy() {
    let mut storage = SuStorage::open_in_memory().unwrap();

    let b1 = storage
        .create_block("2026-12-28", "早上完成 5km [[跑步]]，状态很好")
        .unwrap();
    let b2 = storage
        .create_block("2026-12-28", "晚上拉伸一下 #跑步 顺便记录错别字 [[老汪]]")
        .unwrap();

    let pages = storage.list_all_pages().unwrap();
    let run_page = pages.iter().find(|p| p.name == "跑步").unwrap();
    assert_eq!(run_page.backlink_count, 2);
    assert!(run_page.has_wikilink && run_page.has_hashtag);

    // Implicit orphan cleanup when link is removed
    storage
        .update_block(b2.id, "晚上拉伸一下 #跑步")
        .unwrap();
    assert!(
        storage
            .list_all_pages()
            .unwrap()
            .iter()
            .all(|p| p.name != "老汪"),
        "implicit orphan page should be auto-cleaned"
    );

    // Explicit page (pinned or with own blocks) stays even after all backlinks are removed
    storage
        .update_page_meta(run_page.id, true, &[])
        .unwrap();
    storage.delete_block(b1.id).unwrap();
    storage.delete_block(b2.id).unwrap();
    assert!(
        storage
            .list_all_pages()
            .unwrap()
            .iter()
            .any(|p| p.name == "跑步"),
        "explicit page should remain when backlink_count == 0"
    );
}

#[test]
fn multilevel_tag_aggregation_on_this_day_and_search() {
    let mut storage = SuStorage::open_in_memory().unwrap();

    storage
        .create_block("2025-12-28", "去年今天完成了 Rust 架构设计 #工作/架构")
        .unwrap();
    storage
        .create_block("2026-12-28", "今天继续推进 #工作/研发 与 #工作")
        .unwrap();

    let work_view = storage.load_page_view("工作").unwrap();
    assert_eq!(work_view.backlinks.len(), 2);
    assert_eq!(work_view.child_pages.len(), 2);

    let tree = storage.build_tag_tree().unwrap();
    let work_node = tree.iter().find(|n| n.segment == "工作").unwrap();
    assert_eq!(work_node.direct_count, 1);
    assert_eq!(work_node.total_count, 3);

    let otd = storage.query_on_this_day(20261228).unwrap();
    assert_eq!(otd.len(), 1);
    assert_eq!(otd[0].page_journal_day, Some(20251228));

    let hits = storage.search_blocks("架构设计", 20).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].snippet.contains("架构设计"));
}

#[test]
fn global_rename_cascade_alias_protection_and_undo() {
    let mut storage = SuStorage::open_in_memory().unwrap();

    let b1 = storage
        .create_block("2026-12-28", "今天写 [[老王]] 和 [[老王|王哥]]，还有 #老王/项目")
        .unwrap();
    let b2 = storage
        .create_block("2026-12-28", "代码里 `[[老王]]` 不应被修改，但 #老王 要升级")
        .unwrap();

    let old_page = storage.find_page_by_name("老王").unwrap().unwrap();
    let action = RefactorAction::Rename {
        page_id: old_page.id,
        new_name: "王 明".to_string(),
        cascade_children: true,
        keep_old_as_alias: true,
    };

    let preview = storage.preview_refactor(&action).unwrap();
    assert_eq!(preview.affected_blocks, 2);
    assert_eq!(preview.affected_occurrences, 4);
    assert_eq!(preview.affected_children, vec!["老王/项目".to_string()]);

    let res = storage.execute_refactor(&action).unwrap();
    assert_eq!(res.affected_blocks, 2);

    let updated_b1 = storage.get_block(b1.id).unwrap().unwrap();
    let updated_b2 = storage.get_block(b2.id).unwrap().unwrap();
    assert_eq!(
        updated_b1.content,
        "今天写 [[王 明]] 和 [[王 明|王哥]]，还有 [[王 明/项目]]"
    );
    assert_eq!(
        updated_b2.content,
        "代码里 `[[老王]]` 不应被修改，但 [[王 明]] 要升级"
    );

    // Undo restores exact original text and page names
    storage.undo_refactor(Some(res.log_id)).unwrap();
    assert_eq!(
        storage.get_block(b1.id).unwrap().unwrap().content,
        "今天写 [[老王]] 和 [[老王|王哥]]，还有 #老王/项目"
    );
    assert!(storage.find_page_by_name("老王").unwrap().is_some());
}

#[test]
fn global_merge_migrates_own_blocks_and_delete_modes_work() {
    let mut storage = SuStorage::open_in_memory().unwrap();

    let b1 = storage
        .create_block("2026-12-28", "和 [[老汪]] 喝咖啡，顺便提醒老王明天开会")
        .unwrap();
    let b2 = storage
        .create_block("2026-12-28", "下午和 [[老王]] 复盘 #失眠 真难受")
        .unwrap();
    let src_own = storage
        .create_block("老汪", "这条块原本写在老汪独立页面里")
        .unwrap();

    let src = storage.find_page_by_name("老汪").unwrap().unwrap();
    let dst = storage.find_page_by_name("老王").unwrap().unwrap();

    let merge = RefactorAction::Merge {
        source_page_id: src.id,
        target_page_id: dst.id,
        keep_old_as_alias: true,
    };
    let merge_res = storage.execute_refactor(&merge).unwrap();
    assert_eq!(
        storage.get_block(b1.id).unwrap().unwrap().content,
        "和 [[老王]] 喝咖啡，顺便提醒老王明天开会"
    );
    // Source page's own block migrated to target page
    assert_eq!(storage.get_block(src_own.id).unwrap().unwrap().page_name, "老王");

    // Undo restores block ownership too
    storage.undo_refactor(Some(merge_res.log_id)).unwrap();
    assert_eq!(storage.get_block(src_own.id).unwrap().unwrap().page_name, "老汪");

    // Unlinked mention detection & conversion
    let unlinked = find_unlinked_occurrences(&storage.get_block(b1.id).unwrap().unwrap().content, "老王");
    assert_eq!(unlinked.len(), 1);
    storage
        .convert_unlinked_mention(b1.id, unlinked[0].start, unlinked[0].end, "老王")
        .unwrap();
    assert!(
        storage
            .get_block(b1.id)
            .unwrap()
            .unwrap()
            .content
            .contains("提醒[[老王]]明天开会")
    );

    // DeleteLinks RemoveHashtagAndSpaces
    let insomnia = storage.find_page_by_name("失眠").unwrap().unwrap();
    storage
        .execute_refactor(&RefactorAction::DeleteLinks {
            page_id: insomnia.id,
            mode: DeleteMode::RemoveHashtagAndSpaces,
        })
        .unwrap();
    assert_eq!(
        storage.get_block(b2.id).unwrap().unwrap().content,
        "下午和 [[老王]] 复盘 真难受"
    );
}

#[test]
fn worker_async_channel_journal_stream_and_markdown_export() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("su.db");
    let export_dir = dir.path().join("export");

    let worker = SuWorkerHandle::spawn(db_path);
    let today_name = format_journal_day(today_journal_day());
    worker.send(CoreCmd::CreateBlock {
        page_name: today_name.clone(),
        after_block_id: None,
        content: "通过异步 Worker 写入 [[测试页面]] #工作/测试".to_string(),
        focus_after_create: false,
    });

    let mut got_saved = false;
    let mut got_stream = false;
    for _ in 0..10 {
        if let Ok(ev) = worker.event_rx.recv_timeout(std::time::Duration::from_secs(2)) {
            match ev {
                CoreEvent::BlockSaved { block, is_new, .. } => {
                    assert!(is_new);
                    assert_eq!(block.page_name, today_name);
                    got_saved = true;
                }
                CoreEvent::JournalStreamLoaded { days, .. } => {
                    assert!(!days.is_empty());
                    assert_eq!(days[0].page.name, today_name);
                    got_stream = true;
                }
                _ => {}
            }
            if got_saved && got_stream {
                break;
            }
        }
    }
    assert!(got_saved && got_stream);

    worker.send(CoreCmd::QuerySuggest {
        request_id: 42,
        mode: SuggestMode::WikiLink,
        query: "测试".to_string(),
        limit: 8,
    });
    let mut got_suggest = false;
    for _ in 0..10 {
        if let Ok(ev) = worker.event_rx.recv_timeout(std::time::Duration::from_secs(2)) {
            if let CoreEvent::SuggestResult {
                request_id, items, ..
            } = ev
            {
                assert_eq!(request_id, 42);
                assert!(!items.is_empty());
                got_suggest = true;
                break;
            }
        }
    }
    assert!(got_suggest);

    worker.send(CoreCmd::ExportMarkdown {
        output_dir: export_dir.clone(),
    });
    let mut exported = false;
    for _ in 0..10 {
        if let Ok(ev) = worker.event_rx.recv_timeout(std::time::Duration::from_secs(2)) {
            if let CoreEvent::ExportCompleted {
                file_count,
                block_count,
                ..
            } = ev
            {
                assert_eq!(file_count, 1);
                assert_eq!(block_count, 1);
                exported = true;
                break;
            }
        }
    }
    assert!(exported);
    assert!(export_dir.join("journals").join(format!("{today_name}.md")).exists());
}

#[test]
fn move_block_reorders_within_and_across_pages() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    let b1 = storage.create_block("测试页", "第一块").unwrap();
    let b2 = storage.create_block("测试页", "第二块").unwrap();
    let b3 = storage.create_block("测试页", "第三块").unwrap();

    // Move b3 to the very top (after_block_id = None)
    assert!(storage.move_block(b3.id, "测试页", None).unwrap());
    let ids: Vec<i64> = storage
        .load_page_view("测试页")
        .unwrap()
        .blocks
        .into_iter()
        .map(|b| b.id)
        .collect();
    assert_eq!(ids, vec![b3.id, b1.id, b2.id]);

    // Move b3 right after b1
    assert!(storage.move_block(b3.id, "测试页", Some(b1.id)).unwrap());
    let ids: Vec<i64> = storage
        .load_page_view("测试页")
        .unwrap()
        .blocks
        .into_iter()
        .map(|b| b.id)
        .collect();
    assert_eq!(ids, vec![b1.id, b3.id, b2.id]);
}
