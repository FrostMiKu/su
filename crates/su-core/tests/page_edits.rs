use su_core::storage::SuStorage;

fn edited(db: &SuStorage, name: &str) -> Option<i64> {
    db.find_page_by_name(name).unwrap().unwrap().last_edited_at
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

    assert_eq!(edited(&db, "主题/D"), Some(1));
    assert_eq!(edited(&db, "主题/E"), None);
    for pages in [
        db.list_all_pages().unwrap(),
        db.load_page_view("主题").unwrap().child_pages,
    ] {
        let names: Vec<_> = pages
            .iter()
            .filter_map(|p| p.name.strip_prefix("主题/"))
            .collect();
        assert_eq!(names, ["E", "D", "B", "C", "A", "F"]);
    }
}

#[test]
fn edits_follow_the_source_page_through_backlinks_reordering_and_deletion() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let a = db.create_block_with_ts("日记", "[[读书]]", 100).unwrap();
    db.save_document("日记", Some(a.id), "[[读书]]", "今天 [[读书]]")
        .unwrap();
    assert!(edited(&db, "日记").unwrap() > 100);
    assert_eq!(edited(&db, "读书"), None);
    db.create_block_with_ts("清单", "A", 100).unwrap();
    db.create_block_with_ts("清单", "B", 200).unwrap();
    db.save_document("清单", None, "A\n\nB", "B\n\nA").unwrap();
    assert!(edited(&db, "清单").unwrap() > 200);
    let only = db.create_block_with_ts("便签", "待办", 100).unwrap();
    db.delete_block(only.id).unwrap();
    assert!(edited(&db, "便签").unwrap() > 100);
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
         INSERT INTO blocks VALUES(10, 1, 1, 100, 500, '第一段');
         INSERT INTO blocks VALUES(11, 1, 2, 200, 300, '第二段');",
    )
    .unwrap();
    drop(old);
    let db = SuStorage::open(&path).unwrap();
    assert_eq!(edited(&db, "旧页面"), Some(500));
    drop(db);
    assert_eq!(
        edited(&SuStorage::open(&path).unwrap(), "旧页面"),
        Some(500)
    );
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
