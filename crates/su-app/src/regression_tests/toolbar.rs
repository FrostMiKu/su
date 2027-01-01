use super::{
    HeadlessHarness, click_label, click_tool, snapshot, text_rect, text_rects, toolbar_rect,
};
use crate::models::Route;
use crate::window::{TOOLBAR_HEIGHT, tooltip_matches};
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

fn has_tool(h: &HeadlessHarness, name: &str) -> bool {
    h.app
        .world
        .query::<Tooltip>()
        .iter()
        .filter(|(_, tooltip)| tooltip_matches(tooltip, name))
        .filter(|(entity, _)| !mirui::ui::branch::is_hidden_in_tree(&h.app.world, *entity))
        .filter_map(|(entity, _)| h.app.rect_of(entity))
        .any(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO && r.x >= Fixed::ZERO)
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
    // Open sidebar keeps the Journal topbar calm with zero duplicated navigation entries.
    assert!(!has_tool(&h, "搜索"));
    assert!(!has_tool(&h, "回到今日"));
    assert!(!has_tool(&h, "更多"));

    let journal = su_core::model::today_page_name();
    h.focus_page(&journal, 0);
    h.type_text("新草稿");
    click_tool(&mut h, "收起侧边栏");
    assert!(!h.prefs.sidebar_open());
    h.app.try_step().unwrap();
    snapshot(&mut h, "toolbar-collapsed");
    let collapsed_toggle = toolbar_rect(&h, "展开侧边栏");
    assert!(collapsed_toggle.x < Fixed::from_int(150));
    assert!(has_tool(&h, "搜索"));
    assert!(toolbar_rect(&h, "搜索").x > collapsed_toggle.x + collapsed_toggle.w);
    assert!(h.editor.active().is_some());
    h.type_text("继续");
    assert!(h.editor.edit_draft_text().starts_with("新草稿继续"));

    click_tool(&mut h, "展开侧边栏");
    assert!(h.prefs.sidebar_open());
    h.app.try_step().unwrap();
    assert!(toolbar_rect(&h, "收起侧边栏").x > collapsed_toggle.x);
    assert!(!has_tool(&h, "搜索"));
    assert!(h.editor.active().is_some());
}

#[test]
fn page_title_follows_scroll_and_management_modal_keeps_position_and_manages_aliases() {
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
    assert!(text_rect(&h, "工作").y < Fixed::from_int(TOOLBAR_HEIGHT));
    assert!(text_rect(&h, "开发").y < Fixed::from_int(TOOLBAR_HEIGHT));
    assert!(text_rects(&h, "1 条正文  ·  0 条反向链接").is_empty());
    snapshot(&mut h, "toolbar-page");

    scroll_down(&mut h);
    snapshot(&mut h, "toolbar-scroll");
    assert!(in_toolbar(&h));

    // Open Page Management modal without losing the document's scroll position.
    click_tool(&mut h, "更多");
    h.app.try_step().unwrap();
    assert!(!text_rects(&h, "删除页面").is_empty());
    click_label(&mut h, "页面管理");
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    snapshot(&mut h, "toolbar-management");
    assert!(h.state.page_settings_open());
    assert!(!text_rects(&h, name).is_empty());
    assert!(in_toolbar(&h));
    assert!(!text_rects(&h, "页面名称").is_empty());
    assert!(!text_rects(&h, "页面别名").is_empty());
    // Reference cleanup stays hidden on pages with zero backlinks.
    assert!(text_rects(&h, "解除链接并保留文字").is_empty());

    // Typing an existing page name switches the rename CTA to "合并页面" with a clear notice.
    let _ = h.state.rename_input_doc().set_text("TODO");
    h.app.try_step().unwrap();
    assert!(!text_rects(&h, "合并页面").is_empty());

    // Adding an alias saves immediately and renders an interactive alias chip.
    let _ = h.state.page_aliases_doc().set_text("发版清单");
    h.app.try_step().unwrap();
    click_label(&mut h, "添加");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state
            .active_page()
            .is_some_and(|d| d.page.aliases.iter().any(|a| a == "发版清单"))
    }));
    h.app.try_step().unwrap();
    assert!(!text_rects(&h, "发版清单").is_empty());
    assert!(h.state.page_aliases_doc().read(|s| s.is_empty()));

    // Clicking the dimmed backdrop closes Page Management cleanly.
    super::mouse_click(&mut h.app, Fixed::from_int(30), Fixed::from_int(30));
    assert!(!h.state.page_settings_open());

    // Pinning updates toolbar state and back returns to Journal.
    click_tool(&mut h, "置顶页面");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.active_page().is_some_and(|d| d.page.pinned)
    }));
    assert!(has_tool(&h, "取消置顶"));

    click_tool(&mut h, "返回");
    assert!(h.nav.is_empty());
    assert!(h.state.active_page().is_none());
}

#[test]
fn management_modal_separates_reference_cleanup_tab_for_linked_pages() {
    let mut h = workspace();
    h.open_detail("TODO");
    h.app.try_step().unwrap();
    click_tool(&mut h, "更多");
    h.app.try_step().unwrap();
    click_label(&mut h, "页面管理");
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    assert!(h.state.page_settings_open());
    // Basic info tab shows interactive alias chips and keeps bulk reference tools on tab 2.
    assert!(!text_rects(&h, "待办").is_empty());
    assert!(text_rects(&h, "解除链接并保留文字").is_empty());
    snapshot(&mut h, "management-todo-basics");

    // Switch to the Reference Cleanup tab.
    let ref_tab = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).starts_with("引用整理"))
        .filter_map(|(ent, _)| h.app.rect_of(ent))
        .next()
        .expect("reference cleanup tab visible for linked page");
    super::mouse_click(&mut h.app, ref_tab.x + ref_tab.w / 2, ref_tab.y + ref_tab.h / 2);
    h.app.advance_ms(300);
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    assert_eq!(h.state.page_settings_tab(), 1);
    assert!(!text_rects(&h, "解除链接并保留文字").is_empty());
    assert!(!text_rects(&h, "移除 # 标签引用").is_empty());
    snapshot(&mut h, "management-todo-references");
}

#[test]
fn directory_search_lives_in_page_and_creates_a_page() {
    let mut h = workspace();
    let count = h.state.all_pages_len();
    click_label(&mut h, "全部页面");
    h.app.try_step().unwrap();
    assert_eq!(h.nav.top(), Some(Route::AllPages));

    // The page heading and create action live inside the page body rather than the topbar.
    let heading_in_body = text_rects(&h, "全部页面")
        .into_iter()
        .any(|r| r.x >= Fixed::from_int(210) && r.y >= Fixed::from_int(TOOLBAR_HEIGHT));
    assert!(heading_in_body);
    let links = text_rect(&h, "反向链接");
    let edited = text_rect(&h, "最近编辑");
    assert!(links.x + links.w <= edited.x);
    assert!(text_rects(&h, "正文").is_empty());
    snapshot(&mut h, "directory");
    assert!(text_rect(&h, "新建页面").y >= Fixed::from_int(TOOLBAR_HEIGHT));

    click_label(&mut h, "新建页面");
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
    assert!(!text_rects(&h, "新建页面「新的计划」").is_empty());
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

    click_label(&mut h, "新建页面");
    h.app.try_step().unwrap();
    h.type_text("新的计划");
    assert!(h.wait_until(Duration::from_secs(3), |h| h.state.directory_len() == 1));
    h.app.try_step().unwrap();
    assert!(text_rects(&h, "今天").iter().any(|date| date.x > links.x));
}

#[test]
fn star_pins_a_virtual_parent_in_one_click() {
    let mut h = HeadlessHarness::new(false);
    h.create_block("资料/会议", "整理讨论记录");
    h.open_detail("资料");
    h.app.try_step().unwrap();
    click_tool(&mut h, "置顶页面");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.pinned_pages().iter().any(|p| p.page_name == "资料")
            && h.state.active_page().is_some_and(|v| v.page.pinned)
    }));
    click_tool(&mut h, "取消置顶");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.pinned_pages().is_empty()
    }));
}

#[test]
fn today_appears_on_journal_scroll_and_restores_the_start() {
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
    assert!(!has_tool(&h, "回到今日"));
    scroll_down(&mut h);
    assert!(journal_offset(&h) > Fixed::ZERO);
    assert!(has_tool(&h, "回到今日"));

    click_tool(&mut h, "回到今日");
    h.app.advance_ms(500);
    h.app.try_step().unwrap();
    assert!(h.nav.is_empty());
    assert_eq!(journal_offset(&h), Fixed::ZERO);
    assert!(!has_tool(&h, "回到今日"));
}

#[test]
fn graph_tools_fit_the_minimum_canvas_and_filter_popover_manages_node_query() {
    let width = crate::window::MIN_WINDOW_WIDTH;
    let mut h = HeadlessHarness::build(true, None, usize::from(width) * 2);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() > 1));
    h.state.dismiss_toast();
    h.app.try_step().unwrap();
    click_label(&mut h, "关系图谱");
    h.app.try_step().unwrap();
    assert_eq!(h.nav.top(), Some(Route::Graph));

    let filter = toolbar_rect(&h, "筛选");
    let layout = toolbar_rect(&h, "布局");
    assert!(filter.x + filter.w <= layout.x);
    assert!(layout.x + layout.w <= Fixed::from_int(i32::from(width)));

    // Open unified Filters popover and verify node filter + active removable chip.
    click_tool(&mut h, "筛选");
    h.app.try_step().unwrap();
    assert!(text_rect(&h, "孤立页面").y > filter.y + filter.h);
    let _ = h.state.graph_query().set_text("TODO");
    h.app.try_step().unwrap();
    assert!(has_tool(&h, "清除节点筛选"));
    snapshot(&mut h, "toolbar-narrow");

    // Dismiss popover then clear the active filter chip in one click.
    h.key(PhysicalKey::Escape, Default::default());
    h.app.try_step().unwrap();
    click_tool(&mut h, "清除节点筛选");
    h.app.try_step().unwrap();
    assert!(h.state.graph_query().read(|s| s.is_empty()));
    assert!(!has_tool(&h, "清除节点筛选"));
}
