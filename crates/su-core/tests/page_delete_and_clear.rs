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

    let (deleted_name, unwrapped_links) = storage.delete_page(target.id).unwrap();
    assert_eq!(deleted_name, "老王");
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
    let (empty_name, unwrapped_links) = storage.delete_page(empty_id).unwrap();
    assert_eq!(empty_name, "空白待删页");
    assert_eq!(unwrapped_links, 0);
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
        if let CoreEvent::DemoDataSeeded = worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            seeded = true;
            break;
        }
    }
    assert!(seeded);

    worker.send(CoreCmd::ClearAllData);
    let mut cleared = None;
    let mut journal = None;
    let mut sidebar_pages = None;
    for _ in 0..10 {
        match worker
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
        {
            CoreEvent::AllDataCleared { deleted_pages } => cleared = Some(deleted_pages),
            CoreEvent::JournalStreamLoaded { days, .. } if cleared.is_some() => journal = Some(days),
            CoreEvent::SidebarDataLoaded { all_pages, .. } if cleared.is_some() => {
                sidebar_pages = Some(all_pages);
                break;
            }
            _ => {}
        }
    }

    assert!(cleared.expect("expected AllDataCleared event") > 0);
    let remaining = sidebar_pages.expect("expected sidebar refresh after clear");
    assert!(remaining.is_empty());
    let days = journal.expect("expected journal refresh after clear");
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].page.journal_day, Some(today_journal_day()));
    assert_eq!(days[0].page.id, 0);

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
        query: "日程提醒".to_string(),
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

}

#[test]
fn loading_examples_preserves_existing_quick_commands_notes() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    let page = "快捷命令";
    let note = "我常用的命令是 `/周末`";
    storage.create_block(page, note).unwrap();
    storage.seed_demo_data().unwrap();
    let guide = storage.load_page_view(page).unwrap();
    assert_eq!(su_core::parser::page_source(&guide.blocks), note);
}

#[test]
fn tutorial_seed_data_demonstrates_todo_project_hub_and_past_to_today_reminder() {
    let mut storage = SuStorage::open_in_memory().unwrap();
    storage.seed_demo_data().unwrap();

    // 1. Pinned TODO page aggregates #TODO tasks from multiple days and projects via backlinks
    let todo = storage.load_page_view("TODO").unwrap();
    assert!(todo.page.pinned);
    assert!(todo.page.aliases.contains(&"待办".to_string()));
    assert!(!todo.blocks.is_empty());
    assert!(
        todo.backlinks.len() >= 4,
        "TODO should collect backlinks across days and projects, got {}",
        todo.backlinks.len()
    );

    // 2. Past journal links to today's journal page for schedule reminders
    let today_name = su_core::model::format_journal_day(today_journal_day());
    let today_view = storage.load_page_view(&today_name).unwrap();
    assert!(
        today_view
            .backlinks
            .iter()
            .any(|b| b.content.contains("日程提醒")),
        "today's page should receive the schedule reminder backlink written in yesterday's journal"
    );

    // 3. Sub-path project page aggregates under parent page `项目` and resolves alias `发布计划`
    let project_parent = storage.load_page_view("项目").unwrap();
    assert!(
        project_parent
            .child_pages
            .iter()
            .any(|c| c.name == "项目/产品发布")
    );
    let via_alias = storage.load_page_view("发布计划").unwrap();
    assert_eq!(via_alias.page.name, "项目/产品发布");

    // 4. `阅读清单` demonstrates lazy unlinked mention discovery
    let (reading_name, reading_mentions) = storage.load_unlinked_mentions("阅读清单").unwrap();
    assert_eq!(reading_name, "阅读清单");
    assert!(!reading_mentions.is_empty());
}
