use std::time::Duration;

use mirui::ui::widgets::recipes::ToastTone;
use su_core::model::{CoreCmd, today_journal_day};

use super::HeadlessHarness;
use crate::bridge::{navigate_back, navigate_home, open_page, open_workspace_route};
use crate::models::Route;
use crate::widgets::lucide::{Lucide, LucideIcon};

fn page_icons(h: &HeadlessHarness, label: &str) -> Vec<Lucide> {
    super::text_rects(h, label)
        .into_iter()
        .filter_map(|text| {
            let midline = text.y + text.h / 2;
            h.app
                .world
                .query::<LucideIcon>()
                .iter()
                .filter(|(node, _)| !mirui::ui::branch::is_hidden_in_tree(&h.app.world, *node))
                .filter_map(|(node, icon)| Some((h.app.rect_of(node)?, icon.icon)))
                .filter(|(r, _)| r.x + r.w <= text.x && (r.y..r.y + r.h).contains(&midline))
                .max_by_key(|(r, _)| r.x)
                .map(|(_, icon)| icon)
        })
        .collect()
}

#[test]
fn recent_and_directory_icons_follow_the_first_and_last_subpage() {
    let mut h = HeadlessHarness::new(false);
    let timeout = Duration::from_secs(3);
    h.create_block("项目", "计划");
    h.create_block("项目集/笔记", "同名前缀");
    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::AllPages);
    assert!(h.wait_until(timeout, |h| h.state.has_canonical_page("项目集/笔记")));
    h.app.advance_ms(1000);
    h.app.try_step().unwrap();
    assert_eq!(page_icons(&h, "项目"), [Lucide::FileText; 2]);

    // A deeper page also belongs to 项目 when the intermediate page is virtual.
    let leaf = "项目/设计/草图";
    h.bus.send(CoreCmd::CreatePage { page_name: leaf.into() });
    assert!(h.wait_until(timeout, |h| h.state.has_canonical_page(leaf)));
    h.app.try_step().unwrap();
    assert_eq!(page_icons(&h, "项目"), [Lucide::Files; 2]);
    assert_eq!(page_icons(&h, leaf), [Lucide::FileText]);

    let (page_id, _) = h.state.find_page_meta(leaf).unwrap();
    h.bus.send(CoreCmd::DeletePage { page_id });
    assert!(h.wait_until(timeout, |h| !h.state.has_canonical_page(leaf)));
    h.app.try_step().unwrap();
    assert_eq!(page_icons(&h, "项目"), [Lucide::FileText; 2]);
}

#[test]
fn search_and_child_lists_distinguish_nested_parents_from_leaves() {
    let mut h = HeadlessHarness::new(false);
    h.create_block("项目/设计", "设计笔记");
    h.create_block("项目/设计/草图", "线稿");
    h.open_detail("项目");
    h.app.try_step().unwrap();
    super::text_rect(&h, "子页面 · 1");
    assert_eq!(page_icons(&h, "设计"), [Lucide::Files]);
    assert!(super::text_rects(&h, "设计/草图").is_empty());
    assert!(super::text_rects(&h, "草图").is_empty());

    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::Search);
    let _ = h.state.search_query().set_text("设计笔记");
    assert!(h.wait_until(Duration::from_secs(3), |h| h.state.search_hits_len() == 1));
    h.app.advance_ms(1000);
    h.app.try_step().unwrap();
    assert_eq!(page_icons(&h, "项目/设计"), [Lucide::Files; 2]);
}

#[test]
fn subpage_navigation_opens_virtual_parents_one_level_at_a_time() {
    let mut h = HeadlessHarness::new(false);
    h.create_block("项目", "计划");
    h.create_block("项目/设计/草图", "线稿");
    h.create_block("项目/设计/原型", "交互");
    h.create_block("项目/开发", "迭代");
    assert!(h.wait_until(Duration::from_secs(3), |h| h.state.has_canonical_page("项目/开发")));
    h.open_detail("项目");
    h.app.try_step().unwrap();
    super::text_rect(&h, "子页面 · 2");
    assert_eq!(page_icons(&h, "设计"), [Lucide::Files]);
    assert_eq!(page_icons(&h, "开发"), [Lucide::FileText]);
    super::snapshot(&mut h, "subpages-root");

    super::click_label(&mut h, "设计");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.active_page().is_some_and(|d| d.page.name == "项目/设计")
    }));
    h.app.advance_ms(1000);
    h.app.try_step().unwrap();
    super::text_rect(&h, "子页面 · 2");
    assert_eq!(page_icons(&h, "草图"), [Lucide::FileText]);
    assert_eq!(page_icons(&h, "原型"), [Lucide::FileText]);
    super::snapshot(&mut h, "subpages-design");

    super::click_label(&mut h, "草图");
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.active_page().is_some_and(|d| d.page.name == "项目/设计/草图")
    }));
    h.app.advance_ms(1000);
    h.app.try_step().unwrap();
    assert!(super::text_rects(&h, "子页面 · 2").is_empty());
}

#[test]
fn settings_route_opens_without_duplicate_stacking_and_renders_all_tabs() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content()));

    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::Settings);
    assert_eq!(h.nav.top(), Some(Route::Settings));
    assert_eq!(h.nav.len(), 1);

    // Repeating navigation to Settings keeps a single entry at the top of the stack
    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::Settings);
    assert_eq!(h.nav.len(), 1);

    h.app.try_step().expect("mount settings page");
    h.app.advance_ms(1000);
    h.app.try_step().expect("settle settings transition");

    for tab_idx in 0..=3u8 {
        h.state.set_settings_tab(tab_idx);
        h.app.try_step().expect("step settings tab");
        h.app.advance_ms(300);
        h.app.try_step().expect("settle tab indicator");
        h.app.render().expect("render settings tab cleanly");
        assert!(
            h.app.last_text_layout_failure().is_none(),
            "settings tab {tab_idx} rendered with text layout failure"
        );
        if let Ok(dir) = std::env::var("SU_SNAPSHOT_SETTINGS_TABS_DIR") {
            let path = std::path::Path::new(&dir).join(format!("settings_tab_{tab_idx}.rgba"));
            let _ = std::fs::write(path, &*h.fb.borrow());
        }
    }

    // Switching between top-level tool routes replaces the previous tool route cleanly
    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::AllPages);
    h.app.try_step().expect("switch to AllPages");
    assert_eq!(h.nav.len(), 1);
    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::Settings);
    h.app.try_step().expect("re-open Settings from AllPages");
    assert_eq!(h.nav.len(), 1);

    // Even when Settings is opened above a Page route that sits above an earlier Settings route,
    // mounting a second Settings page instance must succeed without widget ID collisions.
    open_page(&h.bus, &h.nav, &h.editor, &h.suggest, "TODO".to_string());
    h.app.try_step().expect("push Page over Settings");
    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::Settings);
    h.app.try_step().expect("push second Settings above Page without id collision");
    assert_eq!(h.nav.top(), Some(Route::Settings));

    navigate_back(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
    assert_eq!(h.nav.top(), Some(Route::Page("TODO".to_string())));
    navigate_home(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
    assert!(h.nav.is_empty(), "navigating home returns to Journal root");

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn appearance_typography_and_workspace_preferences_update_and_reset_cleanly() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content()));
    h.app.try_step().expect("layout journal stream");

    // Daily journal headings render bold
    let today_heading = su_core::model::format_page_heading(
        &su_core::model::format_journal_day(today_journal_day()),
        Some(today_journal_day()),
    );
    let journal_heading_bold = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .find(|(_, t)| t.resolve(None).as_ref() == today_heading)
        .is_some_and(|(_, t)| t.paragraph().text_style.is_bold());
    assert!(
        journal_heading_bold,
        "daily journal headings in the main journal stream must render bold"
    );

    // Theme switching updates active MirUI theme resource
    h.prefs.set_dark_mode(true);
    h.app.try_step().expect("apply dark theme");
    assert_eq!(
        h.app.world.resource::<mirui::prelude::Theme>().unwrap().id().as_str(),
        "su-dusk"
    );
    h.prefs.set_dark_mode(false);
    h.app.try_step().expect("apply light theme");
    assert_eq!(
        h.app.world.resource::<mirui::prelude::Theme>().unwrap().id().as_str(),
        "su-paper"
    );

    // Body font size defaults to 16px and clamps to valid bounds
    assert_eq!(h.prefs.body_font_size(), 16);
    h.prefs.set_body_font_size(20);
    h.prefs.step_body_font_size(5);
    assert_eq!(h.prefs.body_font_size(), 20);
    h.prefs.set_body_font_size(12);
    h.prefs.step_body_font_size(-5);
    assert_eq!(h.prefs.body_font_size(), 12);

    // Content width presets map consistently and reset with typography defaults
    h.prefs.set_content_width_mode(0);
    assert_eq!(h.prefs.content_max_width(), 640);
    h.prefs.set_content_width_mode(2);
    assert_eq!(h.prefs.content_max_width(), 840);
    h.prefs.reset_typography_defaults();
    h.app.try_step().expect("reset typography defaults");
    assert_eq!(h.prefs.body_font_size(), 16);
    assert_eq!(h.prefs.content_max_width(), 720);

    // Sidebar ratio clamps and resets to default 21%
    h.prefs.set_sidebar_ratio(mirui::prelude::Fixed::from_f32(0.32));
    assert!(
        (310..=330).contains(&h.prefs.sidebar_ratio_permille()),
        "sidebar ratio should reflect updated split proportion"
    );
    h.prefs.reset_sidebar_ratio();
    assert_eq!(h.prefs.sidebar_ratio_permille(), 210);

    // Sidebar collapse/expand and section visibility toggles work cleanly
    assert!(h.prefs.sidebar_open());
    h.prefs.toggle_sidebar();
    h.app.try_step().expect("collapse sidebar");
    h.app.render().expect("render collapsed sidebar state");
    assert!(!h.prefs.sidebar_open());
    h.prefs.toggle_sidebar();
    h.app.try_step().expect("expand sidebar");
    assert!(h.prefs.sidebar_open());

    assert!(h.prefs.show_pinned_in_sidebar());
    assert!(h.prefs.show_recent_in_sidebar());
    h.prefs.toggle_show_pinned_in_sidebar();
    h.prefs.toggle_show_recent_in_sidebar();
    h.app.try_step().expect("hide all optional sidebar sections");
    h.app.render().expect("render minimal sidebar");
    assert!(!h.prefs.show_pinned_in_sidebar());
    assert!(!h.prefs.show_recent_in_sidebar());

    // Journal stream days preset persists and triggers clean reload
    h.prefs.set_journal_days_preset(0);
    assert_eq!(h.prefs.journal_days_limit(), 7);
    h.prefs.set_journal_days_preset(2);
    assert_eq!(h.prefs.journal_days_limit(), 30);
    navigate_home(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
    assert!(h.wait_until(Duration::from_secs(3), |h| !h.state.journal_days().is_empty()));

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn logseq_sidebar_tracks_favorites_recent_visits_and_export() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.has_journal_content() && h.state.all_pages_len() > 0
    }));

    // Favorites and initial Recent trail populate from workspace data
    assert!(
        !h.state.pinned_pages().is_empty(),
        "sidebar favorites should populate from pinned pages"
    );
    assert!(
        !h.state.recent_pages().is_empty(),
        "sidebar recent trail should populate on startup"
    );

    // Visiting a page referenced via `#项目/产品发布` promotes its canonical page name without `#`
    open_page(&h.bus, &h.nav, &h.editor, &h.suggest, "项目/产品发布".to_string());
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state
            .active_page()
            .is_some_and(|p| p.page.name == "项目/产品发布")
    }));
    assert_eq!(
        h.state.recent_pages().first().map(|e| e.page_name.as_str()),
        Some("项目/产品发布"),
        "opening a page referenced by hashtag records its canonical page name"
    );

    // Collapsing and expanding sidebar sections renders cleanly
    h.prefs.toggle_sidebar_pinned_expanded();
    h.prefs.toggle_sidebar_recent_expanded();
    h.app.try_step().expect("collapse sidebar sections");
    h.app.render().expect("render collapsed sections");
    h.prefs.toggle_sidebar_pinned_expanded();
    h.prefs.toggle_sidebar_recent_expanded();
    h.app.try_step().expect("expand sidebar sections");
    h.app.render().expect("render expanded sections");

    // Export Markdown using workspace export directory from CoreBus
    let export_dir = h.bus.export_dir();
    h.bus.send(CoreCmd::ExportMarkdown {
        output_dir: export_dir.clone(),
    });
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.toast_visible() && h.state.toast_tone() == ToastTone::Success
        }),
        "Markdown export should emit a success toast"
    );
    assert!(export_dir.exists(), "export directory should be created");

    // Reloading sidebar data preserves recent & pinned synchronization
    h.bus.send(CoreCmd::LoadSidebarData {
        focus_day: today_journal_day(),
    });
    h.app.try_step().expect("step after sidebar reload");

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn scroll_uses_localized_blit_and_page_switch_settles_immediately() {
    use mirui::app::StepOutcome;
    use mirui::prelude::*;
    use mirui::surface::InputEvent;
    use mirui::ui::render_system::LastDirtyRegions;
    use su_core::model::Page;

    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content()));

    let many_pages: Vec<Page> = (0..120)
        .map(|i| Page {
            id: i as i64 + 100,
            name: format!("测试页面-{i:03}"),
            journal_day: None,
            is_explicit: true,
            pinned: i < 5,
            created_at: i as i64,
            updated_at: i as i64,
            aliases: Vec::new(),
            has_content: true,
            backlink_count: i % 5,
        })
        .collect();
    h.state.apply_sidebar_data(
        today_journal_day(),
        Vec::new(),
        many_pages,
        Vec::new(),
        Vec::new(),
    );
    h.state.dismiss_toast();
    h.app.try_step().expect("settle initial layout");
    h.app.render().expect("initial full render");

    use super::{TEST_H, TEST_W};
    let window_logical_px = (TEST_W / 2) * (TEST_H / 2);

    // 1. Fractional trackpad scroll on Journal activates scroll self-blit with localized dirty area
    for _ in 0..8 {
        h.app.send_input(InputEvent::Wheel {
            dx: Fixed::ZERO,
            dy: Fixed::from_f32(-11.33),
            x: Fixed::from_int(500),
            y: Fixed::from_int(300),
        });
        h.app.try_step().expect("journal fractional scroll");
    }
    let journal_dirty = h
        .app
        .world
        .resource::<LastDirtyRegions>()
        .expect("journal dirty plan recorded");
    let journal_dirty_px: usize = journal_dirty
        .0
        .rects
        .as_slice()
        .iter()
        .map(|r| (r.w.to_int().max(0) * r.h.to_int().max(0)) as usize)
        .sum();
    assert!(
        !journal_dirty.0.shifts.as_slice().is_empty(),
        "fractional trackpad scroll on Journal must hit scroll self-blit"
    );
    assert!(
        journal_dirty_px < window_logical_px / 6,
        "Journal scroll dirty area ({journal_dirty_px} px) must stay localized"
    );

    // 2. Switching routes completes without ongoing multi-frame transition animations
    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::AllPages);
    h.app.try_step().expect("route switch mount frame");
    h.app.try_step().expect("lazy list cell hydration frame");
    h.app.advance_clock_ns(16_000_000);
    let follow_up = h.app.try_step().expect("post-switch settled frame");
    assert_eq!(
        follow_up,
        StepOutcome::Idle,
        "page switch must settle immediately without multi-frame CPU transitions"
    );

    // 3. Scrolling AllPages LazyList across pinned/unpinned cell recycles preserves scroll blit
    //    and keeps dirty damage strictly localized instead of repainting the full window.
    for i in 0..12 {
        let dy = if i % 2 == 0 {
            Fixed::from_int(-30)
        } else {
            Fixed::from_f32(-13.7)
        };
        h.app.send_input(InputEvent::Wheel {
            dx: Fixed::ZERO,
            dy,
            x: Fixed::from_int(500),
            y: Fixed::from_int(350),
        });
        h.app.try_step().expect("all pages lazy list scroll");
        let dirty = h
            .app
            .world
            .resource::<LastDirtyRegions>()
            .expect("list dirty plan recorded");
        let dirty_px: usize = dirty
            .0
            .rects
            .as_slice()
            .iter()
            .map(|r| (r.w.to_int().max(0) * r.h.to_int().max(0)) as usize)
            .sum();
        assert!(
            !dirty.0.shifts.as_slice().is_empty(),
            "AllPages LazyList scroll frame {i} must hit scroll self-blit"
        );
        assert!(
            dirty_px < window_logical_px / 6,
            "AllPages LazyList scroll frame {i} dirtied {dirty_px} px (full window = {window_logical_px} px)"
        );
    }

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn sidebar_right_click_context_menu_deletes_page_and_settings_clears_all_data() {
    use mirui::input::event::input::{PointerButton, PointerKind};
    use mirui::prelude::*;
    use mirui::surface::InputEvent;

    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.all_pages_len() >= 5 && !h.state.pinned_pages().is_empty()
    }));
    h.state.dismiss_toast();
    h.app.try_step().expect("settle initial layout");
    h.app.render().expect("render initial sidebar");

    // Locate the pinned "TODO" row inside the left sidebar (x < 210)
    let pinned_rect = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).as_ref() == "TODO")
        .filter_map(|(ent, _)| h.app.rect_of(ent))
        .find(|r| r.x < Fixed::from_int(210))
        .expect("pinned TODO row visible in sidebar");

    let cx = pinned_rect.x + pinned_rect.w / 2;
    let cy = pinned_rect.y + pinned_rect.h / 2;

    // 1. Primary left-click still opens the page normally (PointerDown returns false on Primary)
    super::mouse_click(&mut h.app, cx, cy);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.nav.top() == Some(Route::Page("TODO".to_string()))
                && h.state
                    .active_page()
                    .is_some_and(|p| p.page.name == "TODO")
        }),
        "left-clicking sidebar page row must open page"
    );
    h.app.try_step().expect("layout opened page");

    // 2. Secondary right-click opens the anchored context menu popover without stealing route
    h.app.send_input(InputEvent::PointerDown {
        x: cx,
        y: cy,
        button: PointerButton::Secondary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    h.app.try_step().expect("right-click pointer down");
    h.app.send_input(InputEvent::PointerUp {
        x: cx,
        y: cy,
        button: PointerButton::Secondary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    h.app.try_step().expect("right-click pointer up");

    let ctx_menu = h
        .state
        .page_context_menu()
        .expect("right-click must open sidebar page context menu");
    assert_eq!(ctx_menu.page_name, "TODO");
    assert_eq!(ctx_menu.source, crate::models::PageContextSource::SidebarPinned);

    // Context menu omits redundant "打开页面" action
    let has_open_page_item = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .any(|(_, t)| t.resolve(None).as_ref() == "打开页面");
    assert!(
        !has_open_page_item,
        "page context menu must omit redundant 打开页面 action"
    );

    // Exactly the right-clicked sidebar row receives context-menu highlight styling
    let highlighted_sidebar_rows = h
        .app
        .world
        .query::<mirui::ui::widgets::Button>()
        .iter()
        .filter(|(ent, btn)| {
            h.app
                .rect_of(*ent)
                .is_some_and(|r| r.x < Fixed::from_int(210))
                && btn.normal_color == ThemedColor::Token(crate::theme::tokens::LINK_BG)
        })
        .count();
    assert_eq!(
        highlighted_sidebar_rows, 1,
        "only the exact right-clicked sidebar row should be highlighted while context menu is open"
    );

    // 3. Click "删除页面" inside context menu -> opens confirmation dialog
    let delete_menu_rect = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).as_ref() == "删除页面")
        .filter_map(|(ent, _)| h.app.rect_of(ent))
        .next()
        .expect("删除页面 menu item rendered");
    super::mouse_click(
        &mut h.app,
        delete_menu_rect.x + delete_menu_rect.w / 2,
        delete_menu_rect.y + delete_menu_rect.h / 2,
    );
    h.app.try_step().expect("open delete page confirm dialog");
    super::snapshot(&mut h, "confirm-delete");
    assert_eq!(super::text_rects(&h, "将删除此页面").len(), 1);
    assert!(super::text_rects(&h, "删除页面「TODO」").is_empty());

    // 4. Confirm deletion -> deletes page, pops deleted Route::Page("TODO"), clears sidebar entry
    let confirm_delete_rect = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).as_ref() == "确认删除")
        .filter_map(|(ent, _)| h.app.rect_of(ent))
        .next()
        .expect("确认删除 button rendered");
    super::mouse_click(
        &mut h.app,
        confirm_delete_rect.x + confirm_delete_rect.w / 2,
        confirm_delete_rect.y + confirm_delete_rect.h / 2,
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.nav.top() != Some(Route::Page("TODO".to_string()))
                && !h
                    .state
                    .pinned_pages()
                    .iter()
                    .any(|p| p.page_name == "TODO")
                && !h
                    .state
                    .recent_pages()
                    .iter()
                    .any(|p| p.page_name == "TODO")
        }),
        "confirming DeletePage must remove page and leave deleted route"
    );

    // 5. Open Settings -> Data & Export -> scroll to 清空全部数据 -> 确认清空 wipes all mock data
    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::Settings);
    h.state.set_settings_tab(2);
    h.app.try_step().expect("layout data settings tab");
    h.app.send_input(InputEvent::Wheel {
        dx: Fixed::ZERO,
        dy: Fixed::from_int(-240),
        x: Fixed::from_int(500),
        y: Fixed::from_int(300),
    });
    h.app.try_step().expect("scroll data settings tab to bottom");

    // Pick the right-hand danger button (largest x) and map its layout rect into screen coords
    let scroll_y = h
        .app
        .world
        .query::<mirui::input::event::scroll::ScrollOffset>()
        .iter()
        .filter_map(|(ent, offset)| {
            h.app
                .rect_of(ent)
                .filter(|r| r.x >= Fixed::from_int(210))
                .map(|_| offset.y)
        })
        .find(|y| *y > Fixed::ZERO)
        .unwrap_or(Fixed::ZERO);
    let clear_btn_rect = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).as_ref() == "清空全部数据")
        .filter_map(|(ent, _)| h.app.rect_of(ent))
        .max_by_key(|r| r.x.to_bits())
        .expect("清空全部数据 button rendered in Settings");
    super::mouse_click(
        &mut h.app,
        clear_btn_rect.x + clear_btn_rect.w / 2,
        clear_btn_rect.y - scroll_y + clear_btn_rect.h / 2,
    );
    h.app.try_step().expect("open clear all confirm dialog");
    assert!(matches!(
        h.state.pending_danger(),
        Some(crate::models::PendingDangerAction::ClearAllData { .. })
    ));

    let confirm_clear_rect = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).as_ref() == "确认清空")
        .filter_map(|(ent, _)| h.app.rect_of(ent))
        .next()
        .expect("确认清空 button rendered");
    super::mouse_click(
        &mut h.app,
        confirm_clear_rect.x + confirm_clear_rect.w / 2,
        confirm_clear_rect.y + confirm_clear_rect.h / 2,
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            !h.state.has_journal_content()
                && h.state.pinned_pages().is_empty()
                && h.state.recent_pages().is_empty()
        }),
        "confirming ClearAllData must reset workspace to clean empty state"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn subpage_breadcrumbs_inline_creator_and_context_menu_work_end_to_end() {
    use mirui::input::event::input::{PointerButton, PointerKind};
    use mirui::prelude::*;
    use mirui::surface::InputEvent;

    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.all_pages_len() >= 5 && !h.state.pinned_pages().is_empty()
    }));
    h.state.dismiss_toast();

    // 1. Opening a hierarchical page renders clickable parent breadcrumb ("项目") + leaf heading ("产品发布")
    open_page(&h.bus, &h.nav, &h.editor, &h.suggest, "项目/产品发布".to_string());
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state
            .active_page()
            .is_some_and(|p| p.page.name == "项目/产品发布")
    }));
    h.app.try_step().expect("layout child page with breadcrumb");
    h.app.render().expect("render child page with breadcrumb");

    let has_leaf_heading = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .any(|(ent, t)| {
            t.resolve(None).as_ref() == "产品发布"
                && h.app
                    .rect_of(ent)
                    .is_some_and(|r| r.x >= Fixed::from_int(210) && r.w > Fixed::ZERO)
        });
    assert!(has_leaf_heading, "child page heading should show leaf segment 产品发布");

    let crumb_rect = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).as_ref() == "项目")
        .filter_map(|(ent, _)| {
            h.app
                .rect_of(ent)
                .filter(|r| r.x >= Fixed::from_int(210) && r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        })
        .min_by_key(|r| r.y.to_bits())
        .expect("clickable 项目 parent breadcrumb rendered");

    // 2. Clicking the breadcrumb opens 项目 and its direct child.
    super::mouse_click(
        &mut h.app,
        crumb_rect.x + crumb_rect.w / 2,
        crumb_rect.y + crumb_rect.h / 2,
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.nav.top() == Some(Route::Page("项目".to_string()))
                && h.state
                    .active_page()
                    .is_some_and(|p| p.page.name == "项目" && p.child_pages.len() == 1)
        }),
        "clicking parent breadcrumb must open parent page 项目"
    );
    h.app.try_step().expect("layout parent page");
    let page = h.state.active_page().unwrap();
    let child = &page.child_pages[0];
    super::text_rect(&h, &format!("{} 条反向链接", child.backlink_count));
    super::text_rect(&h, "子页面 · 1");
    super::snapshot(&mut h, "child-pages");

    // 3. Create a child page through the page menu.
    super::click_tool(&mut h, "更多");
    h.app.try_step().expect("open page menu");
    let add_subpage_btn = super::text_rect(&h, "新建子页面");
    super::mouse_click(
        &mut h.app,
        add_subpage_btn.x + add_subpage_btn.w / 2,
        add_subpage_btn.y + add_subpage_btn.h / 2,
    );
    h.app.try_step().expect("open inline sub-page creator");
    assert!(h.state.subpage_creator_open());

    let _ = h.state.subpage_input_doc().set_text("用户调研");
    h.app.try_step().expect("update subpage input text");

    let create_btn = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).as_ref() == "创建并打开")
        .filter_map(|(ent, _)| {
            h.app
                .rect_of(ent)
                .filter(|r| r.x >= Fixed::from_int(210) && r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        })
        .next()
        .expect("创建并打开 button rendered");
    super::mouse_click(
        &mut h.app,
        create_btn.x + create_btn.w / 2,
        create_btn.y + create_btn.h / 2,
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.nav.top() == Some(Route::Page("项目/用户调研".to_string()))
                && h.state
                    .active_page()
                    .is_some_and(|p| p.page.name == "项目/用户调研" && p.page.id > 0)
        }),
        "submitting sub-page creator must create and open 项目/用户调研"
    );
    assert!(!h.state.subpage_creator_open());

    // 4. Right-clicking `TODO` in sidebar -> `新建子页面` navigates to `TODO` with creator open
    let todo_sidebar = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).as_ref() == "TODO")
        .filter_map(|(ent, _)| h.app.rect_of(ent))
        .find(|r| r.x < Fixed::from_int(210))
        .expect("TODO pinned row visible in sidebar");
    let sx = todo_sidebar.x + todo_sidebar.w / 2;
    let sy = todo_sidebar.y + todo_sidebar.h / 2;
    h.app.send_input(InputEvent::PointerDown {
        x: sx,
        y: sy,
        button: PointerButton::Secondary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    h.app.try_step().expect("open sidebar context menu");
    h.app.send_input(InputEvent::PointerUp {
        x: sx,
        y: sy,
        button: PointerButton::Secondary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    h.app.try_step().expect("release right click");

    let ctx_new_sub = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).as_ref() == "新建子页面")
        .filter_map(|(ent, _)| {
            h.app
                .rect_of(ent)
                .filter(|r| r.x < Fixed::from_int(320) && r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        })
        .last()
        .expect("新建子页面 context menu item rendered");
    super::mouse_click(
        &mut h.app,
        ctx_new_sub.x + ctx_new_sub.w / 2,
        ctx_new_sub.y + ctx_new_sub.h / 2,
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.nav.top() == Some(Route::Page("TODO".to_string()))
                && h.state
                    .active_page()
                    .is_some_and(|p| p.page.name == "TODO")
                && h.state.subpage_creator_open()
        }),
        "clicking 新建子页面 in context menu must open target page with inline creator expanded"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn sidebar_and_journal_distinguish_blank_pages_from_backlinks_and_saved_content() {
    use su_core::model::today_page_name;
    use su_core::storage::SuStorage;

    let h = HeadlessHarness::new(false);
    let mut db = SuStorage::open_in_memory().unwrap();
    let today = today_page_name();
    db.save_document(&today, None, "", " \n\t").unwrap();
    let (days, more) = db.load_journal_stream(14).unwrap();
    h.state.apply_journal_stream(days, more, true, None);
    assert!(!h.state.has_journal_content());

    db.save_document("计划", None, "", &format!("[[{today}]] [[提醒]]"))
        .unwrap();
    db.ensure_page("待写", true).unwrap();
    db.save_document("空白", None, "", " \n").unwrap();
    let (days, more) = db.load_journal_stream(14).unwrap();
    h.state.apply_journal_stream(days, more, true, None);
    assert!(h.state.has_journal_content());

    let refresh = |db: &SuStorage| {
        h.state.apply_sidebar_data(
            today_journal_day(),
            Vec::new(),
            db.list_all_pages().unwrap(),
            Vec::new(),
            Vec::new(),
        );
    };
    refresh(&db);
    let recent: Vec<_> = h
        .state
        .recent_pages()
        .into_iter()
        .map(|p| p.page_name)
        .collect();
    assert_eq!(recent, ["提醒", "计划"]);
    assert_eq!(h.state.active_journal_page_count(), 1);

    let start = chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    for offset in 0..61 {
        let date = start + chrono::Duration::days(offset);
        db.save_document(&date.to_string(), None, "", "记录").unwrap();
    }
    db.ensure_page("2021-01-01", true).unwrap();
    refresh(&db);
    assert_eq!(h.state.active_journal_page_count(), 62);
}
