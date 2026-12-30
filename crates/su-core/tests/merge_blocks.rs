use su_core::model::BlockDirection::{Next, Previous};
use su_core::storage::SuStorage;

#[test]
fn merging_keeps_left_id_and_reindexes_the_join_and_links() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let left = db.create_block("正文", "计划").unwrap();
    let right = db.create_block("正文", "去[[海边]]").unwrap();
    let link_id = db.find_page_by_name("海边").unwrap().unwrap().id;
    let tail = db.create_block("正文", "明天").unwrap();

    let (merged, caret) = db
        .merge_blocks(right.id, left.id, Previous, "一起去[[海边]]")
        .unwrap();
    assert_eq!(merged.id, left.id);
    assert_eq!(&merged.content[..caret], "计划");
    assert_eq!(&merged.content[caret..], "一起去[[海边]]");
    assert_eq!(
        db.load_page_view("正文").unwrap().blocks,
        [merged.clone(), tail.clone()]
    );
    assert_eq!(db.load_page_view("海边").unwrap().backlinks, [merged]);
    assert_eq!(db.find_page_by_name("海边").unwrap().unwrap().id, link_id);
    assert_eq!(
        db.search_blocks("计划一起", 5).unwrap()[0].block_id,
        left.id
    );

    let (merged, caret) = db.merge_blocks(left.id, tail.id, Next, "改到 ").unwrap();
    assert_eq!(merged.content, "改到 明天");
    assert_eq!(caret, "改到 ".len());
    assert!(db.find_page_by_name("海边").unwrap().is_none());
    assert!(db.search_blocks("计划一起", 5).unwrap().is_empty());
}

#[test]
fn only_immediate_neighbors_on_the_same_page_can_merge() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let a = db.create_block("正文", "甲").unwrap();
    let b = db.create_block("正文", "乙").unwrap();
    let c = db.create_block("正文", "丙").unwrap();
    let d = db.create_block("另一页", "丁").unwrap();
    for neighbor in [&a, &c, &d] {
        assert!(db.merge_blocks(a.id, neighbor.id, Next, "新内容").is_err());
    }
    assert!(db.merge_blocks(a.id, b.id, Previous, "新内容").is_err());
    assert_eq!(db.load_page_view("正文").unwrap().blocks, [a, b, c]);
    assert_eq!(db.load_page_view("另一页").unwrap().blocks, [d]);
}

#[test]
fn failed_removal_rolls_back_the_entire_merge() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("su.db");
    let mut db = SuStorage::open(&path).unwrap();
    let a = db.create_block("正文", "昨天的计划").unwrap();
    let b = db.create_block("正文", "今天的[[记录]]").unwrap();
    rusqlite::Connection::open(path).unwrap().execute_batch(
        "CREATE TRIGGER fail_delete BEFORE DELETE ON blocks BEGIN SELECT RAISE(ABORT, 'busy'); END;"
    ).unwrap();
    assert!(db.merge_blocks(a.id, b.id, Next, "新内容").is_err());
    assert_eq!(
        db.load_page_view("正文").unwrap().blocks,
        [a.clone(), b.clone()]
    );
    assert_eq!(db.load_page_view("记录").unwrap().backlinks, [b]);
    assert_eq!(db.search_blocks("昨天的计划", 5).unwrap()[0].block_id, a.id);
}
