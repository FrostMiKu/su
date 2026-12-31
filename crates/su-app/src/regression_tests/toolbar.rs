use super::{
    HeadlessHarness, click_label, click_tool, snapshot, text_rect, text_rects, toolbar_rect,
};
use crate::models::Route;
use crate::window::TOOLBAR_HEIGHT;
use mirui::prelude::*;
use mirui::surface::InputEvent;
use std::time::Duration;

fn workspace() -> HeadlessHarness {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() > 1));
    h.state.dismiss_toast();
    h.app.try_step().unwrap();
    h.app.render().unwrap();
    h
}

fn scroll_down(h: &mut HeadlessHarness) {
    h.app.send_input(InputEvent::Wheel {
        x: Fixed::from_int(518),
        y: Fixed::from_int(275),
        dx: Fixed::ZERO,
        dy: Fixed::from_int(-155),
    });
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    h.app.render().unwrap();
}

#[test]
fn sidebar_toggle_moves_next_to_window_controls_and_preserves_the_draft() {
    let mut h = workspace();
    let journal = su_core::model::today_page_name();
    h.focus_page(&journal, 0);
    h.type_text("新草稿");
    let toggle = "切换侧栏";
    click_tool(&mut h, toggle);
    assert!(!h.prefs.sidebar_open());
    h.app.try_step().unwrap();
    snapshot(&mut h, "toolbar-collapsed");
    let r = toolbar_rect(&h, toggle);
    assert!(r.x + r.w < toolbar_rect(&h, "回到今日").x);
    assert!(r.x < Fixed::from_int(150));
    assert!(h.editor.active().is_some());
    h.type_text("继续");
    assert!(h.editor.edit_draft_text().starts_with("新草稿继续"));
    click_tool(&mut h, toggle);
    assert!(h.prefs.sidebar_open());
    h.app.try_step().unwrap();
    assert!(toolbar_rect(&h, toggle).x > r.x);
    assert!(h.editor.active().is_some());
}

#[test]
fn page_title_follows_scroll_and_page_menu_returns_to_management() {
    let mut h = workspace();
    let name = "工作/开发/发布计划";
    h.create_block(name, &"准备发版\n\n".repeat(48));
    h.open_detail(name);
    h.app.try_step().unwrap();
    h.app.render().unwrap();
    let in_toolbar = |h: &HeadlessHarness| {
        text_rects(h, "发布计划")
            .iter()
            .any(|r| r.y >= Fixed::ZERO && r.y < Fixed::from_int(TOOLBAR_HEIGHT))
    };
    assert!(!in_toolbar(&h));
    snapshot(&mut h, "toolbar-page");
    scroll_down(&mut h);
    snapshot(&mut h, "toolbar-scroll");
    assert!(in_toolbar(&h));
    click_tool(&mut h, "更多");
    h.app.try_step().unwrap();
    click_label(&mut h, "页面管理");
    h.app.try_step().unwrap();
    h.app.advance_ms(500);
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    snapshot(&mut h, "toolbar-management");
    assert!(h.state.page_settings_open());
    assert!(!in_toolbar(&h));
    assert!(text_rect(&h, "页面别名").y < Fixed::from_int(350));
    let _ = h.state.page_aliases_doc().set_text("正在编辑的别名");
    click_tool(&mut h, "切换置顶");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.active_page().is_some_and(|d| d.page.pinned)
    }));
    assert!(h.state.page_aliases_doc().read(|s| s == "正在编辑的别名"));
    assert!(h.state.active_page().unwrap().page.aliases.is_empty());
    click_tool(&mut h, "回到今日");
    assert!(h.nav.is_empty());
    assert!(h.state.active_page().is_none());
}

#[test]
fn directory_search_keeps_the_workspace_index_and_creates_a_page() {
    let mut h = workspace();
    let count = h.state.all_pages_len();
    click_label(&mut h, "全部页面");
    h.app.try_step().unwrap();
    assert_eq!(h.nav.top(), Some(Route::AllPages));
    click_tool(&mut h, "新建或打开页面");
    h.app.try_step().unwrap();
    h.type_text("todo");
    h.app.try_step().unwrap();
    snapshot(&mut h, "toolbar-directory");
    assert_eq!(h.state.directory_len(), 1);
    assert_eq!(
        h.state.directory_pages().get(0).unwrap().page_name(),
        "TODO"
    );
    assert_eq!(h.state.all_pages_len(), count);
    assert!(h.state.has_canonical_page("快速上手"));
    let _ = h.state.new_page_input().set_text("新的计划");
    h.app.try_step().unwrap();
    assert_eq!(h.state.directory_len(), 0);
    h.key(PhysicalKey::Enter, Default::default());
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state
            .active_page()
            .is_some_and(|d| d.page.name == "新的计划")
    }));
    click_tool(&mut h, "返回");
    assert_eq!(h.nav.top(), Some(Route::AllPages));
    assert!(
        h.wait_until(Duration::from_secs(3), |h| h.state.directory_len()
            == count + 1)
    );
}

#[test]
fn star_pins_a_virtual_parent_in_one_click() {
    let mut h = HeadlessHarness::new(false);
    h.create_block("资料/会议", "整理讨论记录");
    h.open_detail("资料");
    h.app.try_step().unwrap();
    click_tool(&mut h, "切换置顶");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.pinned_pages().iter().any(|p| p.page_name == "资料")
            && h.state.active_page().is_some_and(|v| v.page.pinned)
    }));
    click_tool(&mut h, "切换置顶");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.pinned_pages().is_empty()
    }));
}

#[test]
fn today_restores_the_start_of_the_journal() {
    let mut h = workspace();
    let journal_offset = |h: &HeadlessHarness| {
        let (node, _) = h
            .app
            .world
            .query::<crate::views::toolbar::DocumentScroll>()
            .iter()
            .next()
            .unwrap();
        h.app
            .world
            .get::<mirui::input::event::scroll::ScrollOffset>(node)
            .unwrap()
            .y
    };
    scroll_down(&mut h);
    assert!(journal_offset(&h) > Fixed::ZERO);
    click_tool(&mut h, "回到今日");
    h.app.advance_ms(500);
    h.app.try_step().unwrap();
    assert!(h.nav.is_empty());
    assert_eq!(journal_offset(&h), Fixed::ZERO);
}

#[test]
fn graph_tools_fit_the_minimum_canvas_and_keep_their_actions() {
    let width = crate::window::MIN_WINDOW_WIDTH;
    let mut h = HeadlessHarness::build(true, None, usize::from(width) * 2);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() > 1));
    h.state.dismiss_toast();
    h.app.try_step().unwrap();
    click_label(&mut h, "关系图谱");
    h.app.try_step().unwrap();
    assert_eq!(h.nav.top(), Some(Route::Graph));
    let search = toolbar_rect(&h, "搜索页面");
    let filter = toolbar_rect(&h, "筛选");
    let layout = toolbar_rect(&h, "布局");
    assert!(search.x + search.w <= filter.x && filter.x + filter.w <= layout.x);
    assert!(layout.x + layout.w <= Fixed::from_int(i32::from(width)));
    click_tool(&mut h, "筛选");
    h.app.try_step().unwrap();
    assert!(text_rect(&h, "孤立页面").y > filter.y + filter.h);
    snapshot(&mut h, "toolbar-narrow");
}
