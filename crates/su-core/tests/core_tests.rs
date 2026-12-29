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

#[test]
fn undo_refactor_preserves_text_written_after_rename() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    storage.create_block("老王", "老王原始正文").unwrap();
    let b_edited = storage
        .create_block("2026-12-28", "今天见了 [[老王]]")
        .unwrap();
    let b_untouched = storage
        .create_block("2026-12-28", "记得提醒 [[老王]] 开会")
        .unwrap();

    let old_page = storage.find_page_by_name("老王").unwrap().unwrap();
    let res = storage
        .execute_refactor(&RefactorAction::Rename {
            page_id: old_page.id,
            new_name: "王明".to_string(),
            cascade_children: false,
            keep_old_as_alias: false,
        })
        .unwrap();

    // Write new text into the renamed page and edit one referencing block after rename
    let new_block = storage
        .create_block("王明", "重命名后补写的新正文")
        .unwrap();
    storage
        .update_block(b_edited.id, "今天见了 [[王明]]，会后补写了纪要")
        .unwrap();

    storage.undo_refactor(Some(res.log_id)).unwrap();

    // New text written into renamed page stays intact
    assert_eq!(
        storage.get_block(new_block.id).unwrap().unwrap().content,
        "重命名后补写的新正文"
    );
    // Edited referencing block keeps the user's newer text
    assert_eq!(
        storage.get_block(b_edited.id).unwrap().unwrap().content,
        "今天见了 [[王明]]，会后补写了纪要"
    );
    // Unedited referencing block and page name are still restored
    assert_eq!(
        storage.get_block(b_untouched.id).unwrap().unwrap().content,
        "记得提醒 [[老王]] 开会"
    );
    assert!(storage.find_page_by_name("老王").unwrap().is_some());
}

#[test]
fn undo_refactor_preserves_recreated_page_with_old_name() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    let old_own = storage.create_block("老王", "原始老王正文").unwrap();
    let b_ref = storage
        .create_block("2026-12-28", "今天联系了 [[老王]]")
        .unwrap();

    let old_page = storage.find_page_by_name("老王").unwrap().unwrap();
    let res = storage
        .execute_refactor(&RefactorAction::Rename {
            page_id: old_page.id,
            new_name: "王明".to_string(),
            cascade_children: false,
            keep_old_as_alias: false,
        })
        .unwrap();

    // User recreates a brand-new page with the old name after the rename
    let recreated_block = storage
        .create_block("老王", "重新创建的同名页面内容")
        .unwrap();

    storage.undo_refactor(Some(res.log_id)).unwrap();

    // Recreated page and its block must remain intact
    let wang_view = storage.load_page_view("老王").unwrap();
    assert!(
        wang_view
            .blocks
            .iter()
            .any(|b| b.id == recreated_block.id && b.content == "重新创建的同名页面内容"),
        "undo must preserve the recreated page and its blocks"
    );
    // Original own block must also remain intact
    assert_eq!(
        storage.get_block(old_own.id).unwrap().unwrap().content,
        "原始老王正文"
    );
    // Untouched link still rolls back cleanly
    assert_eq!(
        storage.get_block(b_ref.id).unwrap().unwrap().content,
        "今天联系了 [[老王]]"
    );
}

#[test]
fn undo_refactor_ordinary_rename_restores_name_and_links() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    let b_ref = storage
        .create_block("2026-12-28", "推进 [[产品]] 与 #产品/路线图")
        .unwrap();

    let page = storage.find_page_by_name("产品").unwrap().unwrap();
    let res = storage
        .execute_refactor(&RefactorAction::Rename {
            page_id: page.id,
            new_name: "核心产品".to_string(),
            cascade_children: true,
            keep_old_as_alias: true,
        })
        .unwrap();
    assert_eq!(
        storage.get_block(b_ref.id).unwrap().unwrap().content,
        "推进 [[核心产品]] 与 #核心产品/路线图"
    );

    storage.undo_refactor(Some(res.log_id)).unwrap();

    assert_eq!(
        storage.get_block(b_ref.id).unwrap().unwrap().content,
        "推进 [[产品]] 与 #产品/路线图"
    );
    assert!(storage.find_page_by_name("产品").unwrap().is_some());
    assert!(storage.find_page_by_name("产品/路线图").unwrap().is_some());
    let view = storage.load_page_view("产品").unwrap();
    assert_eq!(view.backlinks.len(), 1);
}

#[test]
fn export_markdown_avoids_filename_collisions_and_preserves_display_order() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    storage
        .create_block("工作/项目", "斜杠路径页面正文")
        .unwrap();
    storage
        .create_block("工作_项目", "下划线页面正文")
        .unwrap();
    storage
        .create_block("工作%2F项目", "百分号页面正文")
        .unwrap();

    let b1 = storage.create_block_with_ts("排序页", "第一条", 1000).unwrap();
    let b2 = storage.create_block_with_ts("排序页", "第二条", 2000).unwrap();
    let b3 = storage.create_block_with_ts("排序页", "第三条", 3000).unwrap();
    // Reorder display order to: b3, b1, b2
    assert!(storage.move_block(b3.id, "排序页", None).unwrap());
    assert!(storage.move_block(b1.id, "排序页", Some(b3.id)).unwrap());
    assert!(storage.move_block(b2.id, "排序页", Some(b1.id)).unwrap());

    let dir = tempfile::tempdir().unwrap();
    let (file_count, block_count) = storage.export_markdown(dir.path()).unwrap();
    assert_eq!(file_count, 4);
    assert_eq!(block_count, 6);

    let pages_dir = dir.path().join("pages");
    let exported_files: Vec<String> = std::fs::read_dir(&pages_dir)
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert_eq!(exported_files.len(), 4);
    assert!(exported_files.iter().any(|c| c.contains("斜杠路径页面正文") && !c.contains("下划线页面正文")));
    assert!(exported_files.iter().any(|c| c.contains("下划线页面正文") && !c.contains("斜杠路径页面正文")));
    assert!(exported_files.iter().any(|c| c.contains("百分号页面正文") && !c.contains("斜杠路径页面正文")));

    let ordered_md = std::fs::read_to_string(pages_dir.join("排序页.md")).unwrap();
    let p3 = ordered_md.find("第三条").unwrap();
    let p1 = ordered_md.find("第一条").unwrap();
    let p2 = ordered_md.find("第二条").unwrap();
    assert!(p3 < p1 && p1 < p2, "exported markdown must follow sort_order, got:\n{ordered_md}");
}

#[test]
fn rename_skips_alias_that_names_another_page_and_preview_matches_execute() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    storage.ensure_page("甲", true).unwrap();
    storage.ensure_page("乙", true).unwrap();
    let page_a = storage.find_page_by_name("甲").unwrap().unwrap();
    storage
        .update_page_meta(page_a.id, false, &["乙".to_string(), "甲别名".to_string()])
        .unwrap();

    let b_both = storage
        .create_block("2026-12-28", "同时提及 [[甲]]、[[甲别名]] 和 [[乙]]")
        .unwrap();
    let b_only_b = storage
        .create_block("2026-12-28", "单独提及 [[乙]]")
        .unwrap();

    let action = RefactorAction::Rename {
        page_id: page_a.id,
        new_name: "甲新版".to_string(),
        cascade_children: false,
        keep_old_as_alias: false,
    };
    let preview = storage.preview_refactor(&action).unwrap();
    let res = storage.execute_refactor(&action).unwrap();

    assert_eq!(preview.affected_blocks, res.affected_blocks);
    assert_eq!(preview.affected_occurrences, res.affected_occurrences);
    assert_eq!(
        storage.get_block(b_both.id).unwrap().unwrap().content,
        "同时提及 [[甲新版]]、[[甲新版|甲别名]] 和 [[乙]]"
    );
    assert_eq!(
        storage.get_block(b_only_b.id).unwrap().unwrap().content,
        "单独提及 [[乙]]"
    );
}

#[test]
fn rename_collision_preview_matches_applied_count_and_uses_updated_wording() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    storage
        .create_block("2026-12-28", "主页面 [[项目]]")
        .unwrap();
    storage
        .create_block("2026-12-28", "子页面 #项目/子项")
        .unwrap();
    storage
        .create_block("2026-12-28", "已有目标 [[目标]]")
        .unwrap();

    let proj = storage.find_page_by_name("项目").unwrap().unwrap();
    let action = RefactorAction::Rename {
        page_id: proj.id,
        new_name: "目标".to_string(),
        cascade_children: true,
        keep_old_as_alias: false,
    };
    let preview = storage.preview_refactor(&action).unwrap();
    assert!(preview.is_collision);
    let res = storage.execute_refactor(&action).unwrap();
    assert_eq!(preview.affected_blocks, res.affected_blocks);
    assert_eq!(preview.affected_occurrences, res.affected_occurrences);
    assert_eq!(res.affected_blocks, 1);
    assert_eq!(res.affected_occurrences, 1);

    let target = storage.find_page_by_name("目标").unwrap().unwrap();
    let delete_preview = storage
        .preview_refactor(&RefactorAction::DeleteLinks {
            page_id: target.id,
            mode: DeleteMode::UnwrapText,
        })
        .unwrap();
    assert!(delete_preview.summary.contains("保留文字并移除链接"));
    assert!(!delete_preview.summary.contains("脱壳"));
}

#[test]
fn worker_editing_older_journal_day_keeps_28_day_window() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("su.db");

    // Seed 28 distinct journal days ending today
    let today = today_journal_day();
    let today_date = chrono::NaiveDate::from_ymd_opt(
        today / 10000,
        ((today / 100) % 100) as u32,
        (today % 100) as u32,
    )
    .unwrap();

    let mut older_block_id = 0i64;
    {
        let mut storage = SuStorage::open(&db_path).unwrap();
        for offset in 0..28i64 {
            let d = today_date - chrono::Duration::days(offset);
            let day_int = chrono::Datelike::year(&d) * 10000
                + (chrono::Datelike::month(&d) as i32) * 100
                + (chrono::Datelike::day(&d) as i32);
            let name = format_journal_day(day_int);
            let blk = storage
                .create_block(&name, &format!("第 {offset} 天前日记"))
                .unwrap();
            if offset == 24 {
                older_block_id = blk.id;
            }
        }
    }

    let worker = SuWorkerHandle::spawn(db_path);
    worker.send(CoreCmd::LoadJournalStream { limit_days: 14 });
    let first_batch = recv_journal_stream(&worker);
    assert_eq!(first_batch.0.len(), 14);
    assert!(first_batch.1);
    let oldest_first = first_batch.0.last().unwrap().page.journal_day.unwrap();

    worker.send(CoreCmd::LoadMoreOlderDays {
        before_day: oldest_first,
        limit_days: 14,
    });
    let second_batch = recv_journal_stream(&worker);
    assert_eq!(second_batch.0.len(), 14);
    assert!(!second_batch.2);

    // Edit a block from day #25 (outside the initial 14-day window)
    worker.send(CoreCmd::UpdateBlock {
        block_id: older_block_id,
        content: "第 24 天前日记（已修改）".to_string(),
        save_seq: Some(1),
    });

    let mut saw_saved = false;
    let mut refreshed_days = None;
    for _ in 0..10 {
        let ev = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        match ev {
            CoreEvent::BlockSaved { block, is_new, .. } => {
                assert!(!is_new);
                assert_eq!(block.id, older_block_id);
                saw_saved = true;
            }
            CoreEvent::JournalStreamLoaded { days, .. } => {
                refreshed_days = Some(days);
            }
            _ => {}
        }
        if saw_saved && refreshed_days.is_some() {
            break;
        }
    }

    let days = refreshed_days.expect("expected journal refresh after edit");
    assert_eq!(days.len(), 28, "editing an older day must preserve the 28-day window");
    assert!(days.iter().any(|d| d
        .blocks
        .iter()
        .any(|b| b.id == older_block_id && b.content == "第 24 天前日记（已修改）")));
}

#[test]
fn split_block_commits_atomically_and_rolls_back_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("split.db");
    let mut storage = SuStorage::open(&db_path).unwrap();

    let b1 = storage.create_block("拆分页", "第一段").unwrap();
    let b2 = storage
        .create_block("拆分页", "前半段后半段 [[关联页]]")
        .unwrap();
    let b3 = storage.create_block("拆分页", "第三段").unwrap();

    let (orig, created) = storage
        .split_block(b2.id, "前半段", "后半段 [[关联页]]")
        .unwrap();
    assert_eq!(orig.id, b2.id);
    assert_eq!(orig.content, "前半段");
    assert_ne!(created.id, b2.id);
    assert_eq!(created.content, "后半段 [[关联页]]");

    let contents: Vec<String> = storage
        .load_page_view("拆分页")
        .unwrap()
        .blocks
        .into_iter()
        .map(|b| b.content)
        .collect();
    assert_eq!(contents, vec!["第一段", "前半段", "后半段 [[关联页]]", "第三段"]);
    assert_eq!(storage.load_page_view("关联页").unwrap().backlinks.len(), 1);

    // Simulate a database write failure during the insert half of split_block
    let raw_conn = rusqlite::Connection::open(&db_path).unwrap();
    raw_conn
        .execute_batch(
            "CREATE TRIGGER fail_block_insert
             BEFORE INSERT ON blocks
             BEGIN
                 SELECT RAISE(ABORT, 'simulated insert failure');
             END;",
        )
        .unwrap();

    let err = storage.split_block(orig.id, "被截断的前半段", "无法写入的后半段");
    assert!(err.is_err());

    // Original block and block count must remain completely unchanged after rollback
    assert_eq!(
        storage.get_block(orig.id).unwrap().unwrap().content,
        "前半段"
    );
    assert_eq!(storage.load_page_view("拆分页").unwrap().blocks.len(), 4);
    assert_eq!(b1.id, storage.load_page_view("拆分页").unwrap().blocks[0].id);
    assert_eq!(b3.id, storage.load_page_view("拆分页").unwrap().blocks[3].id);
}

#[test]
fn worker_emits_split_and_block_save_failure_acknowledgements() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("worker_split.db");

    let initial_block_id = {
        let mut storage = SuStorage::open(&db_path).unwrap();
        storage.create_block("编辑页", "原始内容").unwrap().id
    };

    let worker = SuWorkerHandle::spawn(db_path.clone());

    // 1. UpdateBlock success echoes block id and save_seq with is_new = false
    worker.send(CoreCmd::UpdateBlock {
        block_id: initial_block_id,
        content: "更新后的内容".to_string(),
        save_seq: Some(7),
    });
    let mut got_update_ok = false;
    for _ in 0..10 {
        if let CoreEvent::BlockSaved {
            block,
            is_new,
            save_seq,
            ..
        } = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            assert_eq!(block.id, initial_block_id);
            assert!(!is_new);
            assert_eq!(save_seq, Some(7));
            got_update_ok = true;
            break;
        }
    }
    assert!(got_update_ok);

    // 2. UpdateBlock failure carries block_id and op via BlockSaveFailed
    worker.send(CoreCmd::UpdateBlock {
        block_id: 999_999,
        content: "不存在的块".to_string(),
        save_seq: Some(8),
    });
    let mut got_update_fail = false;
    for _ in 0..10 {
        if let CoreEvent::BlockSaveFailed { block_id, op, .. } = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            assert_eq!(block_id, 999_999);
            assert_eq!(
                op,
                su_core::model::BlockWriteOp::Update { save_seq: Some(8) }
            );
            got_update_fail = true;
            break;
        }
    }
    assert!(got_update_fail);

    // 3. SplitBlock success emits BlockSplit with both halves and new block id
    worker.send(CoreCmd::SplitBlock {
        split_id: 11,
        block_id: initial_block_id,
        left_content: "左半边".to_string(),
        right_content: "右半边".to_string(),
        focus_after_create: true,
    });
    let mut split_new_id = None;
    for _ in 0..10 {
        if let CoreEvent::BlockSplit {
            split_id,
            original_block,
            new_block,
            focus_after_create,
        } = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            assert_eq!(split_id, 11);
            assert_eq!(original_block.id, initial_block_id);
            assert_eq!(original_block.content, "左半边");
            assert_ne!(new_block.id, initial_block_id);
            assert_eq!(new_block.content, "右半边");
            assert!(focus_after_create);
            split_new_id = Some(new_block.id);
            break;
        }
    }
    assert!(split_new_id.is_some());

    // 4. SplitBlock failure emits BlockSaveFailed carrying block_id and split_id and leaves original intact
    let raw_conn = rusqlite::Connection::open(&db_path).unwrap();
    raw_conn
        .execute_batch(
            "CREATE TRIGGER fail_worker_split_insert
             BEFORE INSERT ON blocks
             BEGIN
                 SELECT RAISE(ABORT, 'simulated worker split failure');
             END;",
        )
        .unwrap();

    worker.send(CoreCmd::SplitBlock {
        split_id: 12,
        block_id: initial_block_id,
        left_content: "不应落盘".to_string(),
        right_content: "也不会落盘".to_string(),
        focus_after_create: true,
    });
    let mut got_split_fail = false;
    for _ in 0..10 {
        if let CoreEvent::BlockSaveFailed { block_id, op, .. } = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            assert_eq!(block_id, initial_block_id);
            assert_eq!(op, su_core::model::BlockWriteOp::Split { split_id: 12 });
            got_split_fail = true;
            break;
        }
    }
    assert!(got_split_fail);

    drop(worker);
    let verify_storage = SuStorage::open(&db_path).unwrap();
    assert_eq!(
        verify_storage
            .get_block(initial_block_id)
            .unwrap()
            .unwrap()
            .content,
        "左半边"
    );
}

fn recv_journal_stream(
    worker: &SuWorkerHandle,
) -> (Vec<su_core::model::JournalPageBundle>, bool, bool) {
    for _ in 0..10 {
        let ev = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        if let CoreEvent::JournalStreamLoaded {
            days,
            has_more_older,
            replace,
        } = ev
        {
            return (days, has_more_older, replace);
        }
    }
    panic!("timed out waiting for JournalStreamLoaded");
}
