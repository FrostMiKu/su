use su_core::model::{format_journal_day, shift_journal_day, today_journal_day, today_page_name};
use su_core::parser::page_source;
use su_core::storage::SuStorage;

#[test]
fn reading_today_is_virtual_until_the_first_save() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let today = today_page_name();
    for _ in 0..2 {
        let (days, more) = db.load_journal_stream(1).unwrap();
        assert!(!more);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].page.name, today);
        assert_eq!(days[0].page.id, 0);
        assert!(days[0].blocks.is_empty());
        assert!(db.list_all_pages().unwrap().is_empty());
    }

    db.save_document(&today, None, "", "记录").unwrap();
    let page = db.find_page_by_name(&today).unwrap().unwrap();
    assert!(page.is_explicit);
    db.save_document(&today, None, "记录", "").unwrap();
    let (days, more) = db.load_journal_stream(7).unwrap();
    assert!(!more);
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].page.id, page.id);
    assert!(days[0].page.is_explicit);
    assert!(days[0].blocks.is_empty());

    db.delete_page(page.id).unwrap();
    assert_eq!(db.load_journal_stream(1).unwrap().0[0].page.id, 0);
    assert!(db.list_all_pages().unwrap().is_empty());
}

#[test]
fn reading_a_referenced_date_preserves_its_implicit_lifetime() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let today = today_page_name();
    let link = format!("[[{today}]]");
    db.save_document("计划", None, "", &link).unwrap();
    let (days, _) = db.load_journal_stream(7).unwrap();
    assert_eq!(days.len(), 1);
    assert!(days[0].page.id > 0);
    assert!(!days[0].page.is_explicit);
    assert_eq!(days[0].backlinks[0].page_name, "计划");

    db.save_document("计划", None, &link, "").unwrap();
    assert!(db.find_page_by_name(&today).unwrap().is_none());
    assert_eq!(db.load_journal_stream(7).unwrap().0[0].page.id, 0);
}

#[test]
fn journal_pages_survive_the_last_reference_after_an_explicit_action() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let links = "[[2020-01-01]] [[2020-01-02]] [[2020-01-03]] [[2020-01-04]]";
    db.save_document("日程", None, "", links).unwrap();
    db.toggle_page_pin("2020-01-01").unwrap();
    db.toggle_page_pin("2020-01-01").unwrap();
    let id = db.find_page_by_name("2020-01-02").unwrap().unwrap().id;
    db.update_page_meta(id, false, &["出发".into()]).unwrap();
    db.update_page_meta(id, false, &[]).unwrap();
    db.ensure_page("2020-01-03", true).unwrap();
    db.save_document("2020-01-04", None, "", "记录").unwrap();
    db.save_document("2020-01-04", None, "记录", "").unwrap();
    db.save_document("日程", None, links, "").unwrap();
    let (older, more) = db.load_more_older_days(today_journal_day(), 7).unwrap();
    assert!(!more);
    assert_eq!(older.len(), 4);
    for day in older {
        assert!(day.page.is_explicit);
        assert!(day.blocks.is_empty() && day.backlinks.is_empty());
    }
}

#[test]
fn journal_paginates_all_stored_dates_from_today_backwards() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let today = today_journal_day();
    let tomorrow = format_journal_day(shift_journal_day(today, 1));
    db.create_block(&tomorrow, "计划").unwrap();
    db.create_block("2020-01-01", "日记").unwrap();
    db.create_block("日程", "[[2020-01-02]]").unwrap();
    db.save_document("2020-01-03", None, "", " \n\t").unwrap();
    let blank = db.ensure_page("2020-01-04", true).unwrap();

    let (first, more) = db.load_journal_stream(1).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].page.journal_day, Some(today));
    assert!(more);
    let (first, more) = db.load_journal_stream(2).unwrap();
    assert!(more);
    assert_eq!(first.len(), 2);
    assert_eq!(first[1].page.id, blank);
    let (second, more) = db.load_more_older_days(20200104, 2).unwrap();
    assert!(more);
    assert_eq!(second.len(), 2);
    assert_eq!(second[0].page.name, "2020-01-03");
    assert_eq!(page_source(&second[0].blocks), " \n\t");
    assert_eq!(second[1].page.name, "2020-01-02");
    assert_eq!(second[1].backlinks[0].page_name, "日程");
    let (older, more) = db.load_more_older_days(20200102, 2).unwrap();
    assert!(!more);
    assert_eq!(older.len(), 1);
    assert_eq!(older[0].page.name, "2020-01-01");
}
