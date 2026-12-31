use su_core::model::{LinkStyle, RichSpan};
use su_core::parser::{
    LineMarker, MarkdownDocument, page_source, parse_inline_spans, toggle_task_checkbox,
};
use su_core::storage::SuStorage;

#[test]
fn ranges_preserve_containers_aliases_and_whitespace() {
    let source = "# 标题\n\n- [ ] **[[页面|页]]**\n- 乙\n  - 子项\n\n> 引用\n> 内容\n\n```rust\n## 代码\n\n- 内容\n```\n\n| a | b |\n|---|---|\n|甲|乙|\n";
    let doc = MarkdownDocument::parse(source);
    assert_eq!(doc.blocks.len(), 5, "{:?}", doc.blocks);
    assert_eq!(doc.records(source).join("\n\n"), source);
    assert_eq!(&source[doc.lines[2].text.positions[0].clone()], "页");
    assert_eq!(
        doc.lines[2].text.positions[0].start,
        source.find("|页").unwrap() + 1
    );
    assert!(matches!(
        doc.lines[2].marker,
        Some(LineMarker::Task { checked: false, .. })
    ));
    assert_eq!(doc.lines[4].indent, 2);
    assert_eq!(doc.lines[7].quote, 1);
    assert!(doc.lines[10].code);
    assert_eq!(doc.lines[15].cells.len(), 2);
    assert_eq!(doc.lines[17].cells.len(), 2);
}

#[test]
fn page_edits_are_atomic_preserve_untouched_records_and_detect_conflicts() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let title = db.create_block("测试", "# 标题").unwrap();
    let body = db.create_block("测试", "正文 [[旧链接]]").unwrap();
    let old = "# 标题\n\n正文 [[旧链接]]";
    let next = "正文 [[旧链接]]\n\n# 标题\n\n- 甲\n- 乙\n";
    db.save_document("测试", None, old, next).unwrap();
    let blocks = db.load_page_view("测试").unwrap().blocks;
    assert_eq!(blocks[0], body);
    assert_eq!(blocks[1], title);
    assert_eq!(blocks.len(), 3);
    assert_eq!(page_source(&blocks), next);
    assert!(db.save_document("测试", None, old, "过期").is_err());
    assert_eq!(
        page_source(&db.load_page_view("测试").unwrap().blocks),
        next
    );
    db.save_document("测试", None, next, "合并 [[新链接]]")
        .unwrap();
    assert_eq!(db.load_page_view("新链接").unwrap().backlinks.len(), 1);
    db.save_document("测试", None, "合并 [[新链接]]", "")
        .unwrap();
    assert!(db.load_page_view("测试").unwrap().blocks.is_empty());
}

#[test]
fn repeated_visible_text_points_into_its_own_line_and_alias() {
    let source = "**重复**\n**重复**\n\n- 重复\n- 重复\n\n> 重复\n> 重复\n\n[[重复|重复]]";
    let doc = MarkdownDocument::parse(source);
    let offsets: Vec<_> = doc
        .lines
        .iter()
        .filter_map(|line| line.text.positions.first().map(|p| p.start))
        .collect();
    let mut expected: Vec<_> = source.match_indices("重复").map(|(i, _)| i).collect();
    expected.remove(expected.len() - 2);
    assert_eq!(offsets, expected);
    assert_eq!(doc.blocks.len(), 4);
}

#[test]
fn adjacent_syntax_blocks_and_extra_blank_lines_roundtrip_exactly() {
    for source in [
        "# 标题\n正文\n> 引用\n\n\n尾段\n",
        "\n\n# 标题\n\n\n\n尾段",
        "\n",
        "- a\n\n- b",
        "\n\n",
    ] {
        let mut db = SuStorage::open_in_memory().unwrap();
        db.save_document("笔记", None, "", source).unwrap();
        assert_eq!(
            page_source(&db.load_page_view("笔记").unwrap().blocks),
            source
        );
    }
}

#[test]
fn editing_a_backlink_preserves_the_other_records_and_their_order() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let a = db.create_block("日记", "开头").unwrap();
    let b = db.create_block("日记", "[[页面]]").unwrap();
    let c = db.create_block("日记", "末尾").unwrap();
    db.save_document("日记", Some(b.id), "[[页面]]", "[[页面]]\n\n补充")
        .unwrap();
    let blocks = db.load_page_view("日记").unwrap().blocks;
    assert_eq!(blocks[0], a);
    assert_eq!(blocks[1], b);
    assert_eq!(blocks[2].content, "补充");
    assert_eq!(blocks[3], c);
    assert_eq!(
        db.load_page_view("页面").unwrap().backlinks,
        vec![b.clone()]
    );
    assert!(
        db.save_document("日记", Some(b.id), "[[页面]]", "删除过期内容")
            .is_err()
    );
    db.save_document("日记", Some(b.id), "[[页面]]\n\n补充", "")
        .unwrap();
    assert_eq!(db.load_page_view("日记").unwrap().blocks, vec![a, c]);
}

#[test]
fn excerpt_revisions_track_only_the_edited_range_even_after_clearing_it() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let start = db.create_block("来源", "重复").unwrap();
    let b = db.create_block("来源", "甲 [[页面]]").unwrap();
    let end = db.create_block("来源", "重复").unwrap();
    let two = "甲 [[页面]]\n\n重复";
    let three = "甲 [[页面]]\n\n重复\n\n乙 [[页面]]";
    for (expected, draft) in [
        (b.content.as_str(), two),
        (two, three),
        (three, ""),
        ("", three),
    ] {
        db.save_document("来源", Some(b.id), expected, draft)
            .unwrap();
        let blocks = db.load_page_view("来源").unwrap().blocks;
        assert_eq!(blocks.first(), Some(&start));
        assert_eq!(blocks.last(), Some(&end));
        assert_eq!(page_source(&blocks[1..blocks.len() - 1]), draft);
    }
    db.finish_excerpt(b.id);
    let blocks = db.load_page_view("来源").unwrap().blocks;
    let links = db.load_backlinks_for_page_name("页面").unwrap();
    assert_eq!(links.len(), 2);
    assert!(links.contains(&blocks[1]) && links.contains(&blocks[3]));
    db.save_document("来源", Some(blocks[1].id), "甲 [[页面]]", "甲")
        .unwrap();
    assert_eq!(
        db.load_backlinks_for_page_name("页面").unwrap(),
        vec![blocks[3].clone()]
    );
    assert_eq!(
        &db.load_page_view("来源").unwrap().blocks[2..],
        &blocks[2..]
    );
}

#[test]
fn excerpt_rejects_concurrent_edits_and_preserves_markdown_containers() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let a = db.create_block("来源", "[[页面]]").unwrap();
    let draft = "[[页面]]\n段内换行\n\n~~~\n代码\n\n[[页面]]\n~~~";
    db.save_document("来源", Some(a.id), &a.content, draft)
        .unwrap();
    let blocks = db.load_page_view("来源").unwrap().blocks;
    assert_eq!(blocks.len(), 2);
    assert_eq!(
        db.load_backlinks_for_page_name("页面").unwrap(),
        vec![blocks[0].clone()]
    );
    db.create_block_after("来源", Some(a.id), "插入内容")
        .unwrap();
    let before = db.load_page_view("来源").unwrap().blocks;
    assert!(db.save_document("来源", Some(a.id), draft, "覆盖").is_err());
    assert_eq!(db.load_page_view("来源").unwrap().blocks, before);
}

#[test]
fn transfer_checks_both_pages_and_moves_an_entire_list_with_its_links() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let list = "- 甲\n- 乙 [[主题]]";
    let block = db.create_block("来源", list).unwrap();
    db.create_block("目标", "开头").unwrap();
    assert!(
        db.transfer_block("来源", list, 0, "目标", "旧内容", 0)
            .is_err()
    );
    assert_eq!(db.load_page_view("来源").unwrap().blocks[0], block);
    db.transfer_block("来源", list, 0, "目标", "开头", 1)
        .unwrap();
    let target = db.load_page_view("目标").unwrap().blocks;
    assert_eq!(target[1].id, block.id);
    assert_eq!(target[1].content, list);
    assert!(db.load_page_view("来源").unwrap().blocks.is_empty());
    assert_eq!(
        db.load_page_view("主题").unwrap().backlinks[0].page_name,
        "目标"
    );
}

#[test]
fn transfer_can_extract_one_syntax_block_from_a_shared_record() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let source = "# 标题\n原文\n> 引用";
    db.create_block("来源", source).unwrap();
    db.transfer_block("来源", source, 1, "目标", "", 0).unwrap();
    assert_eq!(
        page_source(&db.load_page_view("来源").unwrap().blocks),
        "# 标题\n> 引用"
    );
    assert_eq!(
        page_source(&db.load_page_view("目标").unwrap().blocks),
        "原文"
    );
}

#[test]
fn moving_an_implicit_link_between_changed_records_preserves_the_target_id() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let before = "第一段 [[思路]]\n\n第二段";
    db.save_document("正文", None, "", before).unwrap();
    let page = db.load_page_view("思路").unwrap().page;
    db.save_document("正文", None, before, "第一段\n\n第二段 [[思路]]")
        .unwrap();
    assert_eq!(db.load_page_view("思路").unwrap().page.id, page.id);
}

#[test]
fn wikilinks_require_a_page_name_immediately_after_the_opening_brackets() {
    let literal = "[[ wow ]] [[\tTab]] [[　全角|别名]] [[\u{a0}空格]]";
    let source = format!("{literal} [[Project Notes | 项目]] [[wow]]");
    let links = parse_inline_spans(&source);
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].target, "Project Notes");
    assert_eq!(links[0].display_text.as_deref(), Some("项目"));
    assert_eq!(
        &source[links[0].byte_start..links[0].byte_end],
        "[[Project Notes | 项目]]"
    );
    assert_eq!(links[1].target, "wow");

    let doc = MarkdownDocument::parse(&source);
    let spans = &doc.lines[0].text.spans;
    assert!(matches!(&spans[0], RichSpan::Text { text, .. } if text == &format!("{literal} ")));
    assert!(
        matches!(&spans[1], RichSpan::WikiLink { target, display, .. }
        if target == "Project Notes" && display == "项目")
    );
}

#[test]
fn reopening_notes_corrects_stale_wikilinks_and_preserves_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.db");
    let mut db = SuStorage::open(&path).unwrap();
    let block = db
        .create_block("来源", "例 [[ wow ]] [[　保留]] [[Project Notes]] #工作")
        .unwrap();
    assert!(db.find_page_by_name("wow").unwrap().is_none());
    let implicit = db.ensure_page("wow", false).unwrap();
    let explicit = db.ensure_page("保留", true).unwrap();
    drop(db);

    // Simulate the link index written when leading whitespace was trimmed.
    let conn = rusqlite::Connection::open(&path).unwrap();
    for (raw, id) in [("[[ wow ]]", implicit), ("[[　保留]]", explicit)] {
        let start = block.content.find(raw).unwrap();
        conn.execute(
            "INSERT INTO block_links (block_id, target_page_id, style, byte_start, byte_end)
             VALUES (?1, ?2, 'wikilink', ?3, ?4)",
            rusqlite::params![block.id, id, start, start + raw.len()],
        )
        .unwrap();
    }
    conn.pragma_update(None, "user_version", 0).unwrap();
    drop(conn);

    let db = SuStorage::open(path).unwrap();
    assert!(db.find_page_by_name("wow").unwrap().is_none());
    assert!(db.load_page_view("保留").unwrap().backlinks.is_empty());
    for page in ["Project Notes", "工作"] {
        assert_eq!(
            db.load_page_view(page).unwrap().backlinks,
            vec![block.clone()]
        );
    }
    assert_eq!(db.load_page_view("来源").unwrap().blocks, vec![block]);
}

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

    let doc = MarkdownDocument::parse(md);
    assert_eq!(doc.lines[0].heading, 1);
    assert!(
        doc.lines
            .iter()
            .any(|line| line.code && &md[line.source.clone()] == "```rust")
    );
}

#[test]
fn markdown_blocks_parse_rich_inline_styles_and_toggle_tasks() {
    let md = "\
## 今日计划

- [ ] 和 **[[老王]]** 核对 `API` 与 ~~旧方案~~ #工作/架构
- [x] 整理 *会议纪要*

> 保持专注，一次只做一件事

---";

    let doc = MarkdownDocument::parse(md);
    assert_eq!(doc.lines[0].heading, 2);
    let task = &doc.lines[2];
    let Some(LineMarker::Task {
        checked: checked_0,
        byte: byte_0,
    }) = task.marker
    else {
        panic!("expected a task");
    };
    let spans_0 = &task.text.spans;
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

    assert!(doc.lines.iter().any(|l| l.quote == 1));
    assert!(doc.lines.iter().any(|l| l.marker == Some(LineMarker::Rule)));
    let chunks: Vec<_> = doc.blocks.iter().map(|r| &md[r.clone()]).collect();
    assert_eq!(chunks.len(), 4);
    assert_eq!(chunks[0], "## 今日计划");
    assert!(chunks[1].starts_with("- [ ] 和 **[[老王]]**"));
    assert!(chunks[1].contains("\n- [x] 整理"));
    assert!(chunks[2].starts_with("> 保持专注"));
    assert_eq!(chunks[3], "---");
}

#[test]
fn fence_ranges_distinguish_literal_markers_and_the_last_empty_code_line() {
    let source = "  ~~~~rust extra\n~~~\n~~~~\n\n~~~\nx~~~\n";
    let doc = MarkdownDocument::parse(source);
    let first = doc.fenced_code(1).unwrap();
    assert_eq!(&source[first.delimiter.clone()], "~~~~");
    assert_eq!(first.lines, 0..3);
    assert_eq!(doc.lines[0].marker, Some(LineMarker::FenceStart));
    assert_eq!(doc.lines[1].marker, None);
    assert_eq!(doc.lines[2].marker, Some(LineMarker::FenceEnd));
    assert!(doc.fenced_code(3).is_none());
    assert_eq!(doc.fenced_code(6).unwrap().lines, 4..7);
    assert!(doc.lines[6].code);
    for source in ["~~~\nx~~~", "~~~~\n~~~", "~~~\n    ~~~", "~~~\n~~~abc"] {
        let doc = MarkdownDocument::parse(source);
        assert_eq!(doc.lines[1].marker, None, "{source:?}");
    }
    let closed = MarkdownDocument::parse("~~~\n~~~\n");
    assert_eq!(closed.lines[1].marker, Some(LineMarker::FenceEnd));
    assert!(!closed.lines[2].code);
}

#[test]
fn reopening_splits_combined_backlinks_once_and_preserves_source_and_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.db");
    let mut db = SuStorage::open(&path).unwrap();
    let first = db.create_block("笔记", "开头").unwrap();
    let combined = db
        .create_block_with_ts(
            "笔记",
            "读 [[书]]\n段内换行\n\n跑步三公里\n\n读 [[书]]",
            100,
        )
        .unwrap();
    let code = db
        .create_block("笔记", "[[书]]\n\n~~~\n甲\n\n乙\n~~~")
        .unwrap();
    let last = db.create_block("笔记", "末尾").unwrap();
    let before = page_source(&db.load_page_view("笔记").unwrap().blocks);
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", 1).unwrap();
    drop(conn);

    let db = SuStorage::open(&path).unwrap();
    let blocks = db.load_page_view("笔记").unwrap().blocks;
    assert_eq!(page_source(&blocks), before);
    assert_eq!(blocks.len(), 7);
    assert_eq!(blocks[0], first);
    assert_eq!(blocks[1].id, combined.id);
    assert!(
        blocks[1..4]
            .iter()
            .all(|b| b.created_at == combined.created_at && b.updated_at == combined.updated_at)
    );
    assert_eq!(blocks[4].id, code.id);
    assert_eq!(blocks[5].content, "~~~\n甲\n\n乙\n~~~");
    assert_eq!(blocks[6], last);
    let hits = db.search_blocks("跑步三公里", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].block_id, blocks[2].id);
    let links = db.load_backlinks_for_page_name("书").unwrap();
    assert_eq!(links.len(), 3);
    for i in [1, 3, 4] {
        assert!(links.contains(&blocks[i]));
    }
    drop(db);
    let db = SuStorage::open(&path).unwrap();
    assert_eq!(db.load_page_view("笔记").unwrap().blocks, blocks);
}

#[test]
fn retained_backlink_query_orders_by_source_document_and_excludes_invalid_candidates() {
    use std::collections::BTreeSet;

    let mut db = SuStorage::open_in_memory().unwrap();
    let own = db.create_block("读书", "本页正文").unwrap();
    let first = db.create_block("2026-12-31", "今天 [[读书]]").unwrap();
    let middle = db.create_block("2026-12-31", "晚上跑步").unwrap();
    let third = db.create_block("2026-12-31", "明天也 [[读书]]").unwrap();
    let deleted = db.create_block("2026-12-31", "稍后删除").unwrap();
    db.delete_block(deleted.id).unwrap();

    let retained = BTreeSet::from([own.id, first.id, middle.id, deleted.id, 999_999]);
    let view = db.load_page_view_with_retained("读书", &retained).unwrap();

    assert_eq!(view.backlinks, vec![first.clone(), third.clone()]);
    assert_eq!(view.retained_blocks, vec![middle.clone()]);
    assert_eq!(view.page.backlink_count, 2);
    assert_eq!(view.heatmap.len(), 1);
    assert_eq!(view.heatmap[0].count, 2);
    assert_eq!(
        view.backlink_section_items(),
        vec![(&first, true), (&middle, false), (&third, true)]
    );

    // An implicit page whose only link was removed stays open while its edited block is retained.
    let implicit_ref = db.create_block("2026-12-31", "想到 [[临时主题]]").unwrap();
    db.save_document(
        "2026-12-31",
        Some(implicit_ref.id),
        &implicit_ref.content,
        "改了主意",
    )
    .unwrap();
    let ids = db.finish_excerpt(implicit_ref.id);
    let kept = db
        .load_page_view_with_retained("临时主题", &ids.into_iter().collect())
        .unwrap();
    assert!(kept.has_page_record());
    assert!(kept.has_backlink_section());
    assert!(kept.backlinks.is_empty());
    assert_eq!(kept.retained_blocks.len(), 1);
    assert_eq!(kept.retained_blocks[0].content, "改了主意");

    let fresh = db.load_page_view("临时主题").unwrap();
    assert!(!fresh.has_page_record());
    assert!(!fresh.has_backlink_section());
}

#[test]
fn worker_visit_retains_finished_excerpt_until_next_open_page() {
    use std::time::Duration;
    use su_core::model::{CoreCmd, CoreEvent};
    use su_core::worker::SuWorkerHandle;

    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("visit.db");
    let mut db = SuStorage::open(&db_path).unwrap();
    let blk = db.create_block("2026-12-31", "今天 [[读书]]").unwrap();
    drop(db);

    let worker = SuWorkerHandle::spawn(db_path);
    let recv_page = |expected: &str| {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Ok(CoreEvent::PageLoaded(view)) =
                worker.event_rx.recv_timeout(Duration::from_millis(50))
                && view.page.name == expected
            {
                return view;
            }
        }
        panic!("timed out waiting for PageLoaded({expected})");
    };

    worker.send(CoreCmd::OpenPage {
        page_name: "读书".into(),
    });
    let initial = recv_page("读书");
    assert_eq!(initial.backlinks.len(), 1);
    assert!(initial.retained_blocks.is_empty());

    worker.send(CoreCmd::SaveDocument {
        page_name: "2026-12-31".into(),
        excerpt: Some(blk.id),
        expected: "今天 [[读书]]".into(),
        source: "今天 [[读书]]\n\n晚上跑步".into(),
        sequence: 1,
    });
    worker.send(CoreCmd::FinishExcerpt {
        block_id: blk.id,
        target_page: "读书".into(),
    });
    let after_finish = recv_page("读书");
    assert_eq!(after_finish.backlinks.len(), 1);
    assert_eq!(after_finish.retained_blocks.len(), 1);
    assert_eq!(after_finish.retained_blocks[0].content, "晚上跑步");

    // LoadPage refreshes within the same visit and keeps retained blocks.
    worker.send(CoreCmd::LoadPage {
        page_name: "读书".into(),
    });
    let refreshed = recv_page("读书");
    assert_eq!(refreshed.retained_blocks.len(), 1);

    // OpenPage starts a fresh visit and clears retained blocks.
    worker.send(CoreCmd::OpenPage {
        page_name: "读书".into(),
    });
    let reopened = recv_page("读书");
    assert_eq!(reopened.backlinks.len(), 1);
    assert!(reopened.retained_blocks.is_empty());
}

#[test]
fn headings_keep_document_order_and_use_visible_inline_text() {
    let source = "# **第一章** 和 [[页面|显示名]]\n## 两次\n### [资料](myapp://doc) #标签\n#### 两次\n##### 五\n###### 六\n\n多行\n标题\n---\n\n```md\n## 代码\n```\n\n#标签";
    let doc = MarkdownDocument::parse(source);
    assert_eq!(
        doc.headings().collect::<Vec<_>>(),
        vec![
            (0, "第一章 和 显示名".into()),
            (1, "两次".into()),
            (2, "资料 #标签".into()),
            (3, "两次".into()),
            (4, "五".into()),
            (5, "六".into()),
            (7, "多行 标题".into()),
        ]
    );
}
