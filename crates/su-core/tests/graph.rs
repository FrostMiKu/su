use su_core::model::GraphLink;
use su_core::storage::SuStorage;

#[test]
fn graph_groups_references_by_resolved_page_pair() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let a = db.ensure_page("2026-12-31", true).unwrap();
    let b = db.ensure_page("阅读", true).unwrap();
    db.update_page_meta(b, false, &["读书".into()]).unwrap();
    db.create_block("2026-12-31", "[[读书]] [[阅读|书单]] #阅读 [[2026-12-31]]")
        .unwrap();
    db.create_block("阅读", "[[2026-12-31]]").unwrap();
    db.ensure_page("独立页面", true).unwrap();

    let graph = db.load_graph().unwrap();
    assert_eq!(graph.pages.len(), 3);
    assert!(graph.pages[0].is_journal);
    assert_eq!(
        graph.links,
        [GraphLink {
            a,
            b,
            a_to_b: 3,
            b_to_a: 1,
        }]
    );
    assert_eq!(graph.links[0].references(), 4);
}

#[test]
fn graph_tracks_implicit_pages_as_links_are_edited() {
    let mut db = SuStorage::open_in_memory().unwrap();
    let block = db
        .create_block("起点", "[[目标]] `[[代码]]` [[ 空格 ]]")
        .unwrap();
    let graph = db.load_graph().unwrap();
    assert_eq!(graph.pages.len(), 2);
    assert!(!graph.pages[1].is_explicit);
    assert_eq!(graph.links.len(), 1);
    assert_eq!(graph.links[0].a_to_b, 1);
    assert_eq!(graph.links[0].b_to_a, 0);
    db.update_block(block.id, "正文").unwrap();
    let graph = db.load_graph().unwrap();
    assert_eq!(graph.pages.len(), 1);
    assert_eq!(graph.pages[0].name, "起点");
    assert!(graph.links.is_empty());
}
