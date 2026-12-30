use su_core::refactor::RefactorError;
use su_core::storage::SuStorage;

#[test]
fn alias_mention_converts_to_aliased_wikilink_and_rejects_stale_repeat() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    let todo_id = storage.ensure_page("TODO", true).unwrap();
    storage
        .update_page_meta(todo_id, true, &["待办".to_string()])
        .unwrap();

    let b1 = storage
        .create_block("2026-12-30", "先整理今天的待办，再确认明天安排")
        .unwrap();
    let b2 = storage
        .create_block("2026-12-29", "昨天遗留的待办也要跟进")
        .unwrap();

    let (canonical, mentions) = storage.load_unlinked_mentions("TODO").unwrap();
    assert_eq!(canonical, "TODO");
    assert_eq!(mentions.len(), 2);

    let first = mentions.iter().find(|m| m.block_id == b1.id).unwrap();
    assert_eq!(first.matched_text, "待办");

    storage
        .convert_unlinked_mention(
            first.block_id,
            first.byte_start,
            first.byte_end,
            &first.matched_text,
            "TODO",
        )
        .unwrap();

    let expected_b1 = "先整理今天的[[TODO|待办]]，再确认明天安排";
    assert_eq!(storage.get_block(b1.id).unwrap().unwrap().content, expected_b1);

    // Repeating with the stale offset (which now points at `"[[TODO"` - exact 6-byte char boundary)
    // must be rejected without corrupting the block.
    let repeat_err = storage
        .convert_unlinked_mention(
            first.block_id,
            first.byte_start,
            first.byte_end,
            &first.matched_text,
            "TODO",
        )
        .unwrap_err();
    assert!(matches!(repeat_err, RefactorError::MentionStale));
    assert_eq!(storage.get_block(b1.id).unwrap().unwrap().content, expected_b1);

    // Even if a caller passed the current bytes `"[[TODO"`, it sits inside an existing WikiLink
    // and must still be rejected.
    let inside_link_err = storage
        .convert_unlinked_mention(
            first.block_id,
            first.byte_start,
            first.byte_end,
            "[[TODO",
            "TODO",
        )
        .unwrap_err();
    assert!(matches!(inside_link_err, RefactorError::MentionStale));
    assert_eq!(storage.get_block(b1.id).unwrap().unwrap().content, expected_b1);

    let (_, remaining_mentions) = storage.load_unlinked_mentions("TODO").unwrap();
    assert_eq!(remaining_mentions.len(), 1);
    assert_eq!(remaining_mentions[0].block_id, b2.id);

    let after = storage.load_page_view("TODO").unwrap();
    assert!(after.backlinks.iter().any(|b| b.id == b1.id));
}

#[test]
fn overlapping_page_name_and_alias_prefer_longest_without_duplicates() {
    let mut storage = SuStorage::open_in_memory().unwrap();

    // Case 1: Page name is a prefix of its alias ("发布" vs "发布计划")
    let pub_id = storage.ensure_page("发布", true).unwrap();
    storage
        .update_page_meta(pub_id, false, &["发布计划".to_string()])
        .unwrap();
    let b1 = storage
        .create_block("2026-12-30", "今天同步发布计划的里程碑")
        .unwrap();

    let (_, pub_mentions) = storage.load_unlinked_mentions("发布").unwrap();
    assert_eq!(pub_mentions.len(), 1);
    let m1 = &pub_mentions[0];
    assert_eq!(m1.matched_text, "发布计划");
    storage
        .convert_unlinked_mention(m1.block_id, m1.byte_start, m1.byte_end, &m1.matched_text, "发布")
        .unwrap();
    assert_eq!(
        storage.get_block(b1.id).unwrap().unwrap().content,
        "今天同步[[发布|发布计划]]的里程碑"
    );

    // Case 2: Alias is a suffix inside page name ("项目/产品发布" vs "产品发布")
    let proj_id = storage.ensure_page("项目/产品发布", true).unwrap();
    storage
        .update_page_meta(proj_id, false, &["产品发布".to_string()])
        .unwrap();
    let b2 = storage
        .create_block("2026-12-29", "请检查项目/产品发布和产品发布清单")
        .unwrap();

    let (_, proj_mentions) = storage.load_unlinked_mentions("项目/产品发布").unwrap();
    let matched_texts: Vec<&str> = proj_mentions
        .iter()
        .filter(|m| m.block_id == b2.id)
        .map(|m| m.matched_text.as_str())
        .collect();
    assert_eq!(matched_texts, vec!["项目/产品发布", "产品发布"]);
}

#[test]
fn shadowed_aliases_are_excluded_from_unlinked_mentions() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    let a_id = storage.ensure_page("方案甲", true).unwrap();
    storage.ensure_page("方案乙", true).unwrap();
    storage
        .update_page_meta(a_id, false, &["方案乙".to_string(), "甲计划".to_string()])
        .unwrap();

    let blk = storage
        .create_block("2026-12-30", "先推进方案乙，再补充甲计划的细节")
        .unwrap();

    let view_a = storage.load_page_view("方案甲").unwrap();
    assert_eq!(view_a.shadowed_aliases, vec!["方案乙".to_string()]);
    let (_, mentions_a) = storage.load_unlinked_mentions("方案甲").unwrap();
    assert_eq!(mentions_a.len(), 1);
    assert_eq!(mentions_a[0].block_id, blk.id);
    assert_eq!(mentions_a[0].matched_text, "甲计划");

    let (_, mentions_b) = storage.load_unlinked_mentions("方案乙").unwrap();
    assert_eq!(mentions_b.len(), 1);
    assert_eq!(mentions_b[0].matched_text, "方案乙");
}

#[test]
fn fts_and_short_alias_mentions_task_checkboxes_and_child_prefix_case_sensitivity() {
    let mut storage = SuStorage::open_in_memory().unwrap();

    // Mix of >=3 char FTS needles ("产品路线图") and <3 char LIKE needles ("路线")
    let p_id = storage.ensure_page("产品路线图", true).unwrap();
    storage
        .update_page_meta(p_id, false, &["路线".to_string()])
        .unwrap();
    storage
        .create_block("2026-12-30", "讨论产品路线图与短期路线")
        .unwrap();

    let (_, mentions) = storage.load_unlinked_mentions("产品路线图").unwrap();
    let texts: Vec<&str> = mentions.iter().map(|m| m.matched_text.as_str()).collect();
    assert_eq!(texts, vec!["产品路线图", "路线"]);

    // Task checkbox `[x]` must never be matched as an unlinked mention of page "x"
    storage.ensure_page("x", true).unwrap();
    storage.create_block("2026-12-28", "- [x] 完成验收").unwrap();
    let (_, x_mentions) = storage.load_unlinked_mentions("x").unwrap();
    assert!(x_mentions.is_empty());

    // Exact case-sensitive child page prefix matching
    storage.ensure_page("Proj", true).unwrap();
    storage.ensure_page("Proj/Alpha", true).unwrap();
    storage.ensure_page("proj/beta", true).unwrap();
    storage.ensure_page("ProjExtra", true).unwrap();

    let proj_view = storage.load_page_view("Proj").unwrap();
    let child_names: Vec<&str> = proj_view
        .child_pages
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(child_names, vec!["Proj/Alpha"]);
}

#[test]
fn conversion_rejects_non_roundtripping_markdown_emphasis_in_alias_link() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    let p_id = storage.ensure_page("a*b", true).unwrap();
    storage
        .update_page_meta(p_id, false, &["c*d".to_string()])
        .unwrap();
    let blk = storage.create_block("2026-12-30", "看看 c*d 效果").unwrap();

    let start = blk.content.find("c*d").unwrap();
    let end = start + "c*d".len();
    let err = storage
        .convert_unlinked_mention(blk.id, start, end, "c*d", "a*b")
        .unwrap_err();
    assert!(matches!(err, RefactorError::InvalidWikiLinkMention));
    assert_eq!(storage.get_block(blk.id).unwrap().unwrap().content, "看看 c*d 效果");
}
