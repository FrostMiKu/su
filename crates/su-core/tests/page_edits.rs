use su_core::model::RefactorAction;
use su_core::storage::SuStorage;

fn edited(db: &SuStorage, name: &str) -> i64 {
    db.find_page_by_name(name).unwrap().unwrap().updated_at
}

#[test]
fn child_pages_keep_direct_page_metadata_and_count_all_stored_descendants_for_rename() {
    let mut db = SuStorage::open_in_memory().unwrap();
    db.ensure_page("项目", true).unwrap();
    db.ensure_page("项目/设计/草图", true).unwrap();
    db.ensure_page("项目/设计/原型", true).unwrap();
    db.ensure_page("项目/开发", true).unwrap();
    let design = db.ensure_page("项目/设计", true).unwrap();
    db.update_page_meta(design, true, &["设计稿".into()])
        .unwrap();
    db.create_block("来源", "[[项目/设计/草图]]").unwrap();
    db.create_block("来源", "[[项目/设计]]").unwrap();
    let root = db.load_page_view("项目").unwrap();
    assert_eq!(root.descendant_count, 4);
    assert_eq!(root.child_pages.len(), 2);
    assert_eq!(
        root.child_pages[0],
        db.find_page_by_name("项目/设计").unwrap().unwrap()
    );
    assert_eq!(root.child_pages[1].name, "项目/开发");
    assert_eq!(root.backlinks.len(), 2);
    let preview = db
        .preview_refactor(&RefactorAction::Rename {
            page_id: root.page.id,
            new_name: "计划".into(),
            cascade_children: true,
            keep_old_as_alias: false,
        })
        .unwrap();
    assert_eq!(preview.affected_children.len(), root.descendant_count);

    let design = db.load_page_view("设计稿").unwrap();
    assert_eq!(design.child_pages.len(), 2);
    assert_eq!(design.child_pages[0].name, "项目/设计/草图");
    assert_eq!(design.child_pages[1].name, "项目/设计/原型");
}

#[test]
fn virtual_children_group_deeper_pages_without_creating_records() {
    let mut db = SuStorage::open_in_memory().unwrap();
    db.create_block("来源", "[[项目/设计/草图]] [[项目/设计/原型/手机]]")
        .unwrap();
    db.create_block("另一个来源", "[[项目/设计/原型/手机]]")
        .unwrap();
    db.ensure_page("项目/设计/原型/桌面", true).unwrap();
    let root = db.load_page_view("项目").unwrap();
    assert_eq!(root.descendant_count, 3);
    assert_eq!(root.child_pages.len(), 1);
    let design = db.load_page_view("项目/设计").unwrap();
    assert_eq!(root.child_pages[0], design.page);
    assert_eq!(design.page.backlink_count, 2);
    assert_eq!(design.child_pages.len(), 2);
    let prototype = db.load_page_view("项目/设计/原型").unwrap();
    assert_eq!(design.child_pages[0], prototype.page);
    assert_eq!(design.child_pages[1].name, "项目/设计/草图");
    assert_eq!(prototype.child_pages.len(), 2);
    assert!(
        db.load_page_view("项目/设计/草图")
            .unwrap()
            .child_pages
            .is_empty()
    );
    for name in ["项目", "项目/设计", "项目/设计/原型"] {
        assert!(db.find_page_by_name(name).unwrap().is_none());
    }
}

#[test]
fn directory_and_subpages_order_by_pin_then_backlinks_then_edit_time_then_name() {
    let mut db = SuStorage::open_in_memory().unwrap();
    db.create_block_with_ts("主题/A", "一", 10).unwrap();
    db.create_block_with_ts("主题/A", "二", 20).unwrap();
    db.create_block_with_ts("主题/B", "三", 30).unwrap();
    db.create_block_with_ts("主题/C", "四", 30).unwrap();
    db.create_block_with_ts("主题/D", "五", 1).unwrap();
    db.create_block_with_ts("来源", "[[主题/D]]", 80).unwrap();
    db.ensure_page("主题/E", true).unwrap();
    db.toggle_page_pin("主题/E").unwrap();
    db.ensure_page("主题/F", true).unwrap();

    assert_eq!(edited(&db, "主题/D"), 1);
    for name in ["主题/E", "主题/F"] {
        let page = db.find_page_by_name(name).unwrap().unwrap();
        assert_eq!(page.updated_at, page.created_at);
    }
    for pages in [
        db.list_all_pages().unwrap(),
        db.load_page_view("主题").unwrap().child_pages,
    ] {
        let names: Vec<_> = pages
            .iter()
            .filter_map(|p| p.name.strip_prefix("主题/"))
            .collect();
        assert_eq!(names, ["E", "D", "F", "B", "C", "A"]);
    }
}

#[test]
fn backlinks_show_journals_by_date_then_pages_by_creation_time() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let today = db
        .create_block_with_ts("2027-01-01", "[[读书]]", 10)
        .unwrap();
    let yesterday = db
        .create_block_with_ts("2026-12-31", "[[读书]]", 20)
        .unwrap();
    db.create_block_with_ts("A", "旧笔记", 30).unwrap();
    let first = db.create_block_with_ts("Z", "第一段 [[读书]]", 40).unwrap();
    let tied = db.create_block_with_ts("B", "[[读书]]", 40).unwrap();
    let middle = db.create_block_with_ts("Z", "摘录", 50).unwrap();
    let last = db.create_block_with_ts("Z", "末段 [[读书]]", 60).unwrap();
    let recent_link = db.create_block_with_ts("A", "[[读书]]", 70).unwrap();

    let view = db.load_page_view("读书").unwrap();
    assert_eq!(
        view.backlinks.iter().collect::<Vec<_>>(),
        [&today, &yesterday, &tied, &first, &last, &recent_link]
    );
    let retained = db
        .load_page_view_with_retained("读书", &[middle.id].into())
        .unwrap();
    assert_eq!(
        retained.backlink_section_items(),
        [
            (&today, true),
            (&yesterday, true),
            (&tied, true),
            (&first, true),
            (&middle, false),
            (&last, true),
            (&recent_link, true),
        ]
    );
}

#[test]
fn edits_follow_the_source_page_through_backlinks_reordering_and_deletion() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let a = db.create_block_with_ts("日记", "[[读书]]", 100).unwrap();
    db.save_document("日记", Some(a.id), "[[读书]]", "今天 [[读书]]")
        .unwrap();
    assert!(edited(&db, "日记") > 100);
    assert_eq!(edited(&db, "读书"), 100);
    db.create_block_with_ts("来源", "[[读书]]", 200).unwrap();
    assert_eq!(edited(&db, "读书"), 100);
    db.create_block_with_ts("读书", "笔记", 300).unwrap();
    assert_eq!(edited(&db, "读书"), 300);
    db.create_block_with_ts("清单", "A", 100).unwrap();
    db.create_block_with_ts("清单", "B", 200).unwrap();
    db.save_document("清单", None, "A\n\nB", "B\n\nA").unwrap();
    assert!(edited(&db, "清单") > 200);
    let only = db.create_block_with_ts("便签", "待办", 100).unwrap();
    db.delete_block(only.id).unwrap();
    assert!(edited(&db, "便签") > 100);
}

#[test]
fn existing_pages_recover_the_latest_saved_edit_when_opened() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.db");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(
        "PRAGMA user_version = 2;
         CREATE TABLE pages(id INTEGER PRIMARY KEY, name TEXT UNIQUE, journal_day INTEGER,
                            is_explicit INTEGER, pinned INTEGER, created_at INTEGER);
         CREATE TABLE blocks(id INTEGER PRIMARY KEY, page_id INTEGER, sort_order REAL,
                             created_at INTEGER, updated_at INTEGER, content TEXT);
         INSERT INTO pages VALUES(1, '旧页面', NULL, 1, 0, 100);
         INSERT INTO pages VALUES(2, '空页面', NULL, 1, 0, 200);
         INSERT INTO blocks VALUES(10, 1, 1, 100, 500, '第一段');
         INSERT INTO blocks VALUES(11, 1, 2, 200, 300, '第二段');",
    )
    .unwrap();
    drop(old);
    let db = SuStorage::open(&path).unwrap();
    assert_eq!(edited(&db, "旧页面"), 500);
    assert_eq!(edited(&db, "空页面"), 200);
    drop(db);
    assert_eq!(edited(&SuStorage::open(&path).unwrap(), "旧页面"), 500);
}

#[test]
fn upgrading_nullable_edit_times_preserves_edits_and_linked_pages() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.db");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(
        "PRAGMA user_version = 3;
         CREATE TABLE pages(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT UNIQUE,
                            journal_day INTEGER, is_explicit INTEGER, pinned INTEGER,
                            created_at INTEGER NOT NULL, last_edited_at INTEGER);
         CREATE TABLE blocks(id INTEGER PRIMARY KEY,
                             page_id INTEGER REFERENCES pages(id) ON DELETE CASCADE,
                             sort_order REAL, created_at INTEGER, updated_at INTEGER, content TEXT);
         CREATE TABLE block_links(block_id INTEGER REFERENCES blocks(id) ON DELETE CASCADE,
                                  target_page_id INTEGER REFERENCES pages(id) ON DELETE CASCADE,
                                  style TEXT, display_text TEXT, byte_start INTEGER, byte_end INTEGER);
         INSERT INTO pages VALUES(1, '来源', NULL, 1, 0, 100, 500),
                                 (2, '目标', NULL, 0, 0, 200, NULL);
         INSERT INTO blocks VALUES(10, 1, 1, 100, 300, '[[目标]]');
         INSERT INTO block_links VALUES(10, 2, 'wikilink', NULL, 0, 10);
         CREATE TRIGGER page_edited_on_insert AFTER INSERT ON blocks BEGIN
             UPDATE pages SET last_edited_at = NEW.updated_at WHERE id = NEW.page_id;
         END;",
    )
    .unwrap();
    drop(old);

    let mut db = SuStorage::open(&path).unwrap();
    assert_eq!(edited(&db, "来源"), 500);
    let target = db.load_page_view("目标").unwrap();
    assert_eq!(target.page.updated_at, 200);
    assert_eq!(target.backlinks[0].content, "[[目标]]");
    db.create_block_with_ts("目标", "新内容", 600).unwrap();
    db.create_block_with_ts("目标", "更早的记录", 400).unwrap();
    drop(db);

    let conn = rusqlite::Connection::open(&path).unwrap();
    let err = conn
        .execute("UPDATE pages SET updated_at = NULL WHERE id = 2", [])
        .unwrap_err();
    assert_eq!(
        err.sqlite_error_code(),
        Some(rusqlite::ErrorCode::ConstraintViolation)
    );
    drop(conn);
    assert_eq!(edited(&SuStorage::open(&path).unwrap(), "目标"), 600);
}

#[test]
fn undoing_a_merge_restores_the_creation_time_of_an_unedited_page() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let source_page_id = db.ensure_page("未编辑", true).unwrap();
    let target_page_id = db.ensure_page("目标", true).unwrap();
    let created = db.find_page_by_name("未编辑").unwrap().unwrap().created_at;
    db.execute_refactor(&su_core::model::RefactorAction::Merge {
        source_page_id,
        target_page_id,
        keep_old_as_alias: false,
    })
    .unwrap();
    db.undo_refactor(None).unwrap();
    assert_eq!(edited(&db, "未编辑"), created);
}

#[test]
fn suggestions_rank_saved_content_once_and_keep_referenced_pages() {
    use su_core::model::SuggestMode;

    let mut db = SuStorage::open_in_memory().unwrap();
    db.ensure_page("候选A", true).unwrap();
    db.save_document("候选B", None, "", "一段").unwrap();
    db.save_document("候选C", None, "", "一段\n\n二段\n\n三段")
        .unwrap();
    db.ensure_page("候选D", false).unwrap();
    db.create_block("来源", "[[候选E]]").unwrap();
    db.save_document("候选F", None, "", " \n\t").unwrap();
    let suggestions = |db: &SuStorage| {
        db.query_suggest(SuggestMode::WikiLink, "候选", 10)
            .unwrap()
            .into_iter()
            .map(|item| item.page_name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        suggestions(&db),
        ["候选B", "候选C", "候选E", "候选A", "候选F"]
    );
    db.save_document("候选B", None, "一段", "").unwrap();
    assert_eq!(
        suggestions(&db),
        ["候选C", "候选E", "候选A", "候选B", "候选F"]
    );
}

#[test]
fn journal_windows_include_referenced_days_and_preserve_whitespace_for_editing() {
    use su_core::parser::page_source;

    let mut db = SuStorage::open_in_memory().unwrap();
    db.create_block("2020-01-01", "日记").unwrap();
    db.create_block("日程", "[[2020-01-02]]").unwrap();
    db.save_document("2020-01-03", None, "", " \n\t").unwrap();
    db.ensure_page("2020-01-04", true).unwrap();
    let (first, has_more) = db.load_journal_stream(2).unwrap();
    assert!(has_more);
    assert_eq!(
        first[0].page.journal_day,
        Some(su_core::model::today_journal_day())
    );
    assert_eq!(first[1].page.name, "2020-01-02");
    assert_eq!(first[1].backlinks[0].page_name, "日程");
    let (older, more) = db.load_more_older_days(20200102, 2).unwrap();
    assert!(!more);
    assert_eq!(older.len(), 1);
    assert_eq!(older[0].page.name, "2020-01-01");
    let blank = db.load_page_view("2020-01-03").unwrap();
    assert_eq!(page_source(&blank.blocks), " \n\t");
}
