use su_core::model::RefactorAction;
use su_core::storage::SuStorage;

/// Defect 6 (P1): Exporting `Work` and `work` on a case-insensitive filesystem must write
/// two distinct files so both pages survive with their own content intact.
#[test]
fn export_markdown_disambiguates_case_colliding_page_names() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("export_case.db");
    let export_dir = dir.path().join("exported");

    let mut storage = SuStorage::open(&db_path).unwrap();
    storage.create_block("Work", "大写 Work 页面的独立正文").unwrap();
    storage.create_block("work", "小写 work 页面的独立正文").unwrap();
    storage
        .create_block("work-2", "原本名为 work-2 页面的独立正文")
        .unwrap();

    let (file_count, block_count) = storage.export_markdown(&export_dir).unwrap();
    assert_eq!(file_count, 3);
    assert_eq!(block_count, 3);

    let pages_dir = export_dir.join("pages");
    let mut contents: Vec<String> = std::fs::read_dir(&pages_dir)
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    contents.sort();

    assert_eq!(
        contents.len(),
        3,
        "case-colliding page names must produce distinct files on disk"
    );
    assert!(
        contents
            .iter()
            .any(|c| c.contains("# Work") && c.contains("大写 Work 页面的独立正文") && !c.contains("小写 work")),
        "Work page content must survive intact"
    );
    assert!(
        contents
            .iter()
            .any(|c| c.contains("# work") && c.contains("小写 work 页面的独立正文") && !c.contains("大写 Work")),
        "work page content must survive intact"
    );
    assert!(
        contents
            .iter()
            .any(|c| c.contains("# work-2") && c.contains("原本名为 work-2 页面的独立正文")),
        "existing work-2 page must survive without being overwritten by disambiguation"
    );
}

/// Defect 7 (P1): Renaming 甲 to a name that is 乙's alias must be detected as a collision
/// in the shared plan builder so preview and execute agree, and 乙's links keep resolving to 乙.
#[test]
fn rename_to_other_pages_alias_detects_collision_and_preserves_target_backlinks() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("alias_collision.db");
    let mut storage = SuStorage::open(&db_path).unwrap();

    storage.ensure_page("甲", true).unwrap();
    storage.ensure_page("乙", true).unwrap();
    let page_a = storage.find_page_by_name("甲").unwrap().unwrap();
    let page_b = storage.find_page_by_name("乙").unwrap().unwrap();
    storage
        .update_page_meta(page_b.id, false, &["乙别名".to_string()])
        .unwrap();

    let b_ref_b = storage
        .create_block("2026-12-28", "今天引用了 [[乙别名]]")
        .unwrap();
    let b_ref_a = storage
        .create_block("2026-12-28", "昨天引用了 [[甲]]")
        .unwrap();
    assert_eq!(storage.load_page_view("乙").unwrap().backlinks.len(), 1);

    let action = RefactorAction::Rename {
        page_id: page_a.id,
        new_name: "乙别名".to_string(),
        cascade_children: true,
        keep_old_as_alias: false,
    };

    let preview = storage.preview_refactor(&action).unwrap();
    assert!(
        preview.is_collision,
        "renaming to another page's alias must report collision in preview"
    );
    assert_eq!(preview.collision_target_id, Some(page_b.id));
    assert_eq!(preview.collision_target_name.as_deref(), Some("乙"));

    let res = storage.execute_refactor(&action).unwrap();
    assert_eq!(preview.affected_blocks, res.affected_blocks);
    assert_eq!(preview.affected_occurrences, res.affected_occurrences);

    // 乙 keeps resolving [[乙别名]] and also receives merged [[甲]] -> [[乙]]
    let b_view = storage.load_page_view("乙").unwrap();
    assert_eq!(
        b_view.backlinks.len(),
        2,
        "乙 must keep its [[乙别名]] backlink and gain 甲's merged backlink"
    );
    assert!(b_view.backlinks.iter().any(|b| b.id == b_ref_b.id));
    assert!(b_view.backlinks.iter().any(|b| b.id == b_ref_a.id));
    assert_eq!(
        storage.get_block(b_ref_b.id).unwrap().unwrap().content,
        "今天引用了 [[乙别名]]"
    );
    assert_eq!(
        storage.get_block(b_ref_a.id).unwrap().unwrap().content,
        "昨天引用了 [[乙]]"
    );
    assert_eq!(storage.load_page_view("乙别名").unwrap().page.name, "乙");
}

/// Defect 8 (P1): Undo must preserve post-rename aliases and pinned state, leave blocks
/// moved after the rename in their new page, and re-index newly created [[乙]] links so
/// they resolve to 乙 rather than staying indexed to restored 甲.
#[test]
fn undo_refactor_preserves_post_rename_meta_moves_and_reindexes_new_links() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("undo_surgical.db");
    let mut storage = SuStorage::open(&db_path).unwrap();

    storage.ensure_page("甲", true).unwrap();
    let page_a = storage.find_page_by_name("甲").unwrap().unwrap();
    storage
        .update_page_meta(page_a.id, false, &["旧别名".to_string()])
        .unwrap();

    let b_ref = storage
        .create_block("2026-12-28", "原始记录 [[甲]]")
        .unwrap();

    let res = storage
        .execute_refactor(&RefactorAction::Rename {
            page_id: page_a.id,
            new_name: "乙".to_string(),
            cascade_children: false,
            keep_old_as_alias: true,
        })
        .unwrap();

    // 1. After rename, user pins the page and adds a new alias
    let renamed = storage.find_page_by_name("乙").unwrap().unwrap();
    assert_eq!(renamed.id, page_a.id);
    let mut updated_aliases = renamed.aliases.clone();
    updated_aliases.push("后加别名".to_string());
    storage
        .update_page_meta(renamed.id, true, &updated_aliases)
        .unwrap();

    // 2. After rename, user moves b_ref from 2026-12-28 to 待办
    assert!(storage.move_block(b_ref.id, "待办", None).unwrap());
    assert_eq!(storage.get_block(b_ref.id).unwrap().unwrap().page_name, "待办");

    // 3. After rename, user writes a brand-new block linking to [[乙]]
    let b_new_link = storage
        .create_block("2026-12-29", "重命名后新写的 [[乙]]")
        .unwrap();

    // Undo the rename
    storage.undo_refactor(Some(res.log_id)).unwrap();

    // Page name restored to 甲, while post-rename pinned state and alias survive
    let restored_a = storage.find_page_by_name("甲").unwrap().unwrap();
    assert!(
        restored_a.pinned,
        "post-rename pinned state must survive undo"
    );
    assert!(
        restored_a.aliases.iter().any(|a| a == "后加别名"),
        "post-rename alias must survive undo, got: {:?}",
        restored_a.aliases
    );
    assert!(
        restored_a.aliases.iter().any(|a| a == "旧别名"),
        "pre-rename alias must remain intact, got: {:?}",
        restored_a.aliases
    );
    assert!(
        !restored_a.aliases.iter().any(|a| a == "甲"),
        "rename-added alias 甲 must be removed when 甲 is restored"
    );

    // Block moved after rename stays on 待办, with its content reverted to [[甲]]
    let restored_b_ref = storage.get_block(b_ref.id).unwrap().unwrap();
    assert_eq!(
        restored_b_ref.page_name, "待办",
        "block moved after rename must stay on its post-rename page"
    );
    assert_eq!(restored_b_ref.content, "原始记录 [[甲]]");

    // Newly created [[乙]] link must now resolve to 乙 (NOT 甲)
    let a_view = storage.load_page_view("甲").unwrap();
    assert!(
        a_view.backlinks.iter().any(|b| b.id == b_ref.id),
        "甲 should have original block as backlink"
    );
    assert!(
        a_view.backlinks.iter().all(|b| b.id != b_new_link.id),
        "post-rename [[乙]] block must not remain indexed under restored 甲"
    );

    let b_view = storage.load_page_view("乙").unwrap();
    assert!(
        b_view.backlinks.iter().any(|b| b.id == b_new_link.id),
        "post-rename [[乙]] block must resolve to 乙 after undo"
    );
}
