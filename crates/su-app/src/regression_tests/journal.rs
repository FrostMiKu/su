use super::{HeadlessHarness, snapshot, text_rect, text_rects};
use crate::bridge::{apply_core_event, navigate_back, navigate_home};
use mirui::prelude::*;
use mirui::surface::InputEvent;
use std::time::Duration;
use su_core::model::{
    CoreCmd, CoreEvent, JournalPageBundle, format_journal_day, format_journal_day_zh,
    shift_journal_day, today_journal_day, today_page_name,
};
use su_core::storage::SuStorage;

fn refresh(h: &mut HeadlessHarness, days: Vec<JournalPageBundle>) {
    apply_core_event(
        CoreEvent::JournalStreamLoaded {
            days,
            has_more_older: false,
            replace: true,
        },
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
}

fn today_heading(h: &HeadlessHarness, day: i32) -> Rect {
    let heading = text_rect(h, &format_journal_day_zh(day));
    let tags = text_rects(h, "今天");
    assert_eq!(tags.len(), 1);
    let center = tags[0].y + tags[0].h / 2;
    assert!(center >= heading.y && center < heading.y + heading.h);
    heading
}

#[test]
fn midnight_moves_the_large_heading_and_today_tag_while_writing() {
    let (mut h, _commands, _worker) = HeadlessHarness::new_with_cmd_proxy(false);
    let mut db = SuStorage::open_in_memory().unwrap();
    db.create_block("2026-12-31", "年末").unwrap();
    let december = db.load_journal_day_bundle(20261231).unwrap();
    let january = db.load_journal_day_bundle(20270101).unwrap();
    refresh(&mut h, vec![december.clone()]);
    let large = today_heading(&h, 20261231).h;
    let editor = h.focus_page("2026-12-31", "年末".len());
    h.type_text("草稿");
    refresh(&mut h, vec![january, december]);
    assert_eq!(today_heading(&h, 20270101).h, large);
    assert!(text_rect(&h, &format_journal_day_zh(20261231)).h < large);
    assert_eq!(h.app.focused(), Some(editor));
    assert_eq!(h.editor.edit_draft_text(), "年末草稿");
    assert_eq!(h.editor.cursor_byte(), "年末草稿".len());
    snapshot(&mut h, "journal-midnight");
}

// Show the journal as it looked before midnight, with the worker on the new date.
fn overnight() -> (HeadlessHarness, String) {
    let mut h = HeadlessHarness::new(false);
    let day = shift_journal_day(today_journal_day(), -1);
    let name = format_journal_day(day);
    h.create_block(&name, "昨晚");
    assert!(h.wait_until(Duration::from_secs(3), |h| h.state.has_journal_content()));
    let previous = h
        .state
        .journal_days()
        .into_iter()
        .find(|d| d.page.name == name)
        .unwrap();
    refresh(&mut h, vec![previous]);
    today_heading(&h, day);
    (h, name)
}

fn assert_rolled_over(h: &mut HeadlessHarness) {
    let today = today_journal_day();
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state
            .journal_days()
            .first()
            .is_some_and(|d| d.page.journal_day == Some(today))
    }));
    h.app.try_step().unwrap();
    h.app.render().unwrap();
    today_heading(h, today);
}

#[test]
fn returning_to_the_journal_refreshes_the_date() {
    for navigate in [navigate_back, navigate_home] {
        let (mut h, yesterday) = overnight();
        h.open_detail(&yesterday);
        navigate(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
        h.app.advance_ms(1000);
        assert_rolled_over(&mut h);
    }
}

#[test]
fn saving_after_midnight_refreshes_the_date_and_keeps_writing_in_yesterday() {
    let (mut h, yesterday) = overnight();
    let node = h.focus_page(&yesterday, "昨晚".len());
    h.type_text("的记录");
    h.app.advance_ms(500);
    assert_rolled_over(&mut h);
    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(h.editor.edit_draft_text(), "昨晚的记录");
    assert!(h.today_source().is_empty());
}

fn window_focus(h: &mut HeadlessHarness, focused: bool) {
    h.app.send_input(InputEvent::HostFocus { focused });
    h.app.try_step().unwrap();
}

#[test]
fn refocusing_after_midnight_updates_the_journal_without_leaving_the_draft() {
    let (mut h, commands, worker) = HeadlessHarness::new_with_cmd_proxy(false);
    let yesterday = shift_journal_day(today_journal_day(), -1);
    let name = format_journal_day(yesterday);
    let db = SuStorage::open(&h.db_path).unwrap();
    refresh(&mut h, vec![db.load_journal_day_bundle(yesterday).unwrap()]);
    let node = h.focus_page(&name, 0);
    h.type_text("未保存的草稿");
    window_focus(&mut h, false);
    window_focus(&mut h, true);
    // Keep autosave pending so it cannot trigger a refresh on its own.
    for cmd in commands.try_iter() {
        if !matches!(cmd, CoreCmd::SaveDocument { .. }) {
            worker.send(cmd).unwrap();
        }
    }
    assert_rolled_over(&mut h);
    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(h.editor.edit_draft_text(), "未保存的草稿");
    assert_eq!(h.editor.cursor_byte(), "未保存的草稿".len());
    assert!(h.today_source().is_empty());
    assert!(db.list_all_pages().unwrap().is_empty());
    assert_eq!(h.state.journal_days().len(), 2);
    assert_ne!(h.focus_page(&today_page_name(), 0), node);
    assert!(h.editor.edit_draft_text().is_empty());
}

#[test]
fn focus_changes_only_request_a_refresh_for_a_stale_journal() {
    let (mut h, commands, _worker) = HeadlessHarness::new_with_cmd_proxy(false);
    let mut db = SuStorage::open_in_memory().unwrap();
    let (days, _) = db.load_journal_stream(7).unwrap();
    refresh(&mut h, days);
    window_focus(&mut h, false);
    window_focus(&mut h, true);
    assert!(commands.is_empty());
    let yesterday = shift_journal_day(today_journal_day(), -1);
    db.create_block(&format_journal_day(yesterday), "昨天")
        .unwrap();
    refresh(&mut h, vec![db.load_journal_day_bundle(yesterday).unwrap()]);
    window_focus(&mut h, false);
    assert!(commands.is_empty());
    window_focus(&mut h, true);
    assert!(matches!(
        commands.try_recv(),
        Ok(CoreCmd::RefreshJournalDate)
    ));
    assert!(commands.is_empty());
}

#[test]
fn refocusing_after_midnight_updates_an_idle_journal() {
    let (mut h, _) = overnight();
    window_focus(&mut h, false);
    window_focus(&mut h, true);
    assert_rolled_over(&mut h);
}

fn blank_journal() -> HeadlessHarness {
    let mut h = HeadlessHarness::new(false);
    h.bus.send(CoreCmd::LoadJournalStream { limit_days: 7 });
    assert_rolled_over(&mut h);
    assert_eq!(h.state.journal_days().len(), 1);
    assert!(!h.state.has_canonical_page(&today_page_name()));
    assert_eq!(h.state.journal_page_count(), 0);
    h
}

fn wait_for_save(h: &mut HeadlessHarness, text: &str) {
    h.app.advance_ms(500);
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.today_source() == text && h.state.journal_page_count() == 1
    }));
    h.app.try_step().unwrap();
}

#[test]
fn creating_and_pinning_blank_dates_updates_the_open_journal() {
    let mut h = blank_journal();
    let yesterday = format_journal_day(shift_journal_day(today_journal_day(), -1));
    h.bus.send(CoreCmd::CreatePage {
        page_name: yesterday.clone(),
    });
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state
            .journal_days()
            .get(1)
            .is_some_and(|day| day.page.name == yesterday)
            && h.state.journal_page_count() == 1
    }));
    h.bus.send(CoreCmd::TogglePagePin {
        page_name: today_page_name(),
    });
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.journal_days()[0].page.pinned && h.state.journal_page_count() == 2
    }));
}

#[test]
fn first_save_keeps_focus_caret_and_undo_when_today_becomes_a_stored_page() {
    let mut h = blank_journal();
    let today = today_page_name();
    let node = h.focus_page(&today, 0);
    h.type_text("新记录");
    wait_for_save(&mut h, "新记录");
    let id = h.state.journal_days()[0].page.id;
    assert!(id > 0);
    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(h.editor.cursor_byte(), "新记录".len());
    h.key(
        PhysicalKey::KeyZ,
        mirui::input::event::input::KeyModifiers::PRIMARY,
    );
    wait_for_save(&mut h, "");
    assert_eq!(h.state.journal_days()[0].page.id, id);
    assert!(h.state.has_canonical_page(&today));
    h.type_text("接着写");
    wait_for_save(&mut h, "接着写");
    assert_eq!(h.state.journal_days()[0].page.id, id);
}

#[test]
fn opening_todays_heading_keeps_it_virtual_and_editable() {
    let mut h = blank_journal();
    let today = today_page_name();
    let heading = today_heading(&h, today_journal_day());
    super::mouse_click(
        &mut h.app,
        heading.x + heading.w / 2,
        heading.y + heading.h / 2,
    );
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.active_page().is_some_and(|v| v.page.name == today)
    }));
    h.app.advance_ms(1000);
    let node = h.focus_page(&today, 0);
    let db = SuStorage::open(&h.db_path).unwrap();
    assert!(db.list_all_pages().unwrap().is_empty());
    assert!(h.state.recent_pages().is_empty());
    h.type_text("从详情开始");
    wait_for_save(&mut h, "从详情开始");
    assert_eq!(h.app.focused(), Some(node));
    assert!(db.find_page_by_name(&today).unwrap().unwrap().is_explicit);
}

#[test]
fn saving_an_alias_from_todays_heading_creates_the_page_on_submit() {
    let mut h = blank_journal();
    let today = today_page_name();
    h.open_detail(&today);
    super::click_tool(&mut h, "更多");
    h.app.try_step().unwrap();
    super::click_label(&mut h, "页面管理");
    h.app.try_step().unwrap();
    assert!(!text_rects(&h, "页面别名").is_empty());
    assert!(text_rects(&h, "删除页面").is_empty());
    let _ = h.state.page_aliases_doc().set_text("出发日");
    h.app.try_step().unwrap();
    let db = SuStorage::open(&h.db_path).unwrap();
    assert!(db.list_all_pages().unwrap().is_empty());
    super::click_label(&mut h, "添加");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        let page = &h.state.journal_days()[0].page;
        page.is_explicit && page.aliases == ["出发日"] && h.state.journal_page_count() == 1
    }));
    assert_eq!(db.canonical_page_name("出发日").unwrap(), today);
}

#[test]
fn an_untouched_virtual_day_drops_out_at_midnight() {
    let mut h = HeadlessHarness::new(false);
    let yesterday = shift_journal_day(today_journal_day(), -1);
    let db = SuStorage::open(&h.db_path).unwrap();
    refresh(&mut h, vec![db.load_journal_day_bundle(yesterday).unwrap()]);
    h.focus_page(&format_journal_day(yesterday), 0);
    window_focus(&mut h, false);
    window_focus(&mut h, true);
    assert_rolled_over(&mut h);
    assert_eq!(h.state.journal_days().len(), 1);
    assert!(db.list_all_pages().unwrap().is_empty());
    h.focus_page(&today_page_name(), 0);
    assert!(h.editor.edit_draft_text().is_empty());
}

#[test]
fn deleting_today_or_clearing_the_workspace_leaves_a_fresh_writable_journal() {
    for clear_all in [false, true] {
        let mut h = HeadlessHarness::editing("旧记录", 0);
        let today = today_page_name();
        let page_id = h.state.journal_days()[0].page.id;
        h.bus.send(if clear_all {
            CoreCmd::ClearAllData
        } else {
            CoreCmd::DeletePage { page_id }
        });
        assert!(h.wait_until(Duration::from_secs(3), |h| {
            h.state.journal_days()[0].page.id == 0 && h.state.all_pages_len() == 0
        }));
        h.focus_page(&today, 0);
        assert!(h.editor.edit_draft_text().is_empty());
        h.type_text("重新开始");
        wait_for_save(&mut h, "重新开始");
    }
}
