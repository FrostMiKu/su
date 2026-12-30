use su_core::model::{CoreCmd, CoreEvent, today_journal_day};
use su_core::storage::SuStorage;
use su_core::worker::SuWorkerHandle;

#[test]
fn delete_page_removes_own_blocks_unwraps_backlinks_and_cleans_implicit_orphans() {
    let mut storage = SuStorage::open_in_memory().unwrap();

    // Target page with own blocks linking to an implicit orphan target, plus an alias
    storage
        .create_block("老王", "老王自己的笔记，提到 [[仅老王引用的隐式页]]")
        .unwrap();
    let target = storage.find_page_by_name("老王").unwrap().unwrap();
    storage
        .update_page_meta(target.id, true, &["王哥".to_string()])
        .unwrap();

    // Another page referencing both canonical name and alias + hashtag
    let ref_block = storage
        .create_block("2026-12-30", "今天见了 [[老王|老同学]] 和 [[王哥]] #老王")
        .unwrap();

    // Empty explicit page can also be deleted cleanly
    let empty_id = storage.ensure_page("空白待删页", true).unwrap();

    let (deleted_name, deleted_blocks, unwrapped_links) = storage.delete_page(target.id).unwrap();
    assert_eq!(deleted_name, "老王");
    assert_eq!(deleted_blocks, 1);
    assert_eq!(unwrapped_links, 3);

    // Target page and its implicit-only linked page are gone
    assert!(storage.find_page_by_name("老王").unwrap().is_none());
    assert!(
        storage
            .find_page_by_name("仅老王引用的隐式页")
            .unwrap()
            .is_none()
    );

    // Incoming reference block had its links unwrapped to plain readable text
    let updated_ref = storage.get_block(ref_block.id).unwrap().unwrap();
    assert_eq!(updated_ref.content, "今天见了 老同学 和 王哥 老王");

    // Editing that referencing block later keeps deleted page gone (no resurrection)
    storage
        .update_block(ref_block.id, &format!("{}，晚饭很愉快", updated_ref.content))
        .unwrap();
    assert!(storage.find_page_by_name("老王").unwrap().is_none());

    // Empty explicit page deletes cleanly with zero blocks/links
    let (empty_name, eb, el) = storage.delete_page(empty_id).unwrap();
    assert_eq!(empty_name, "空白待删页");
    assert_eq!(eb, 0);
    assert_eq!(el, 0);
    assert!(storage.find_page_by_name("空白待删页").unwrap().is_none());
}

#[test]
fn clear_all_data_wipes_demo_workspace_and_allows_clean_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("clear_all.db");
    let worker = SuWorkerHandle::spawn(db_path);

    worker.send(CoreCmd::SeedDemoData);
    let mut seeded = false;
    for _ in 0..10 {
        if let CoreEvent::DemoDataSeeded { block_count } = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            assert!(block_count > 0);
            seeded = true;
            break;
        }
    }
    assert!(seeded);

    worker.send(CoreCmd::ClearAllData);
    let mut cleared = None;
    let mut sidebar_pages = None;
    for _ in 0..10 {
        match worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            CoreEvent::AllDataCleared {
                deleted_pages,
                deleted_blocks,
            } => {
                cleared = Some((deleted_pages, deleted_blocks));
            }
            CoreEvent::SidebarDataLoaded { all_pages, .. } if cleared.is_some() => {
                sidebar_pages = Some(all_pages);
                break;
            }
            _ => {}
        }
    }

    let (pages, blocks) = cleared.expect("expected AllDataCleared event");
    assert!(pages > 0 && blocks > 0);
    // Only today's freshly ensured empty journal page (or zero pages) remains, with zero blocks
    let remaining = sidebar_pages.expect("expected sidebar refresh after clear");
    assert!(remaining.iter().all(|p| p.block_count == 0));

    // Fresh user note can be written cleanly after reset
    worker.send(CoreCmd::CreateBlock {
        page_name: "正式笔记".to_string(),
        after_block_id: None,
        content: "清空示例后的第一条真实记录".to_string(),
        focus_after_create: false,
    });
    let mut created = false;
    for _ in 0..10 {
        if let CoreEvent::BlockSaved { block, .. } = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            assert_eq!(block.page_name, "正式笔记");
            assert_eq!(block.content, "清空示例后的第一条真实记录");
            created = true;
            break;
        }
    }
    assert!(created);

    // Search returns only new user content, never old demo notes
    worker.send(CoreCmd::SearchBlocks {
        request_id: 1,
        query: "瓦尔登湖".to_string(),
        limit: 10,
    });
    let mut old_hits = None;
    for _ in 0..10 {
        if let CoreEvent::SearchResults { hits, .. } = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            old_hits = Some(hits);
            break;
        }
    }
    assert!(old_hits.expect("search results").is_empty());

    // Keep today_journal_day import exercised
    let _ = today_journal_day();
}
