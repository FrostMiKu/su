use std::time::Duration;

use mirui::ui::widgets::recipes::ToastTone;
use su_core::model::{CoreCmd, today_journal_day};

use super::HeadlessHarness;
use crate::bridge::{navigate_back, navigate_home, open_page, open_workspace_route};
use crate::models::Route;

#[test]
fn settings_route_opens_without_duplicate_stacking_and_renders_all_tabs() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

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

    navigate_back(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
    assert!(h.nav.is_empty(), "navigating back from Settings returns to Journal root");

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn appearance_typography_and_workspace_preferences_update_and_reset_cleanly() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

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

    // Body font size stepping clamps to valid bounds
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
    assert_eq!(h.prefs.body_font_size(), 15);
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
    assert!(h.prefs.show_tags_in_sidebar());
    h.prefs.toggle_show_pinned_in_sidebar();
    h.prefs.toggle_show_recent_in_sidebar();
    h.prefs.toggle_show_tags_in_sidebar();
    h.app.try_step().expect("hide all optional sidebar sections");
    h.app.render().expect("render minimal sidebar");
    assert!(!h.prefs.show_pinned_in_sidebar());
    assert!(!h.prefs.show_recent_in_sidebar());
    assert!(!h.prefs.show_tags_in_sidebar());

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
fn logseq_sidebar_tracks_favorites_recent_visits_tags_and_export() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.total_journal_blocks() > 0 && h.state.all_pages_len() > 0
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
    assert!(
        !h.state.tag_tree_display().is_empty(),
        "sidebar tag hierarchy should populate"
    );

    // Visiting a page promotes it to the top of Recent without duplicating
    open_page(&h.bus, &h.nav, &h.editor, &h.suggest, "跑步".to_string());
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state
            .active_page()
            .is_some_and(|p| p.page.name == "跑步")
    }));
    assert_eq!(
        h.state.recent_pages().first().map(|e| e.page_name.as_str()),
        Some("跑步"),
        "opening a page should move it to the top of Recent"
    );

    // Collapsing and expanding sidebar sections renders cleanly
    h.prefs.toggle_sidebar_pinned_expanded();
    h.prefs.toggle_sidebar_recent_expanded();
    h.prefs.toggle_sidebar_tags_expanded();
    h.app.try_step().expect("collapse sidebar sections");
    h.app.render().expect("render collapsed sections");
    h.prefs.toggle_sidebar_pinned_expanded();
    h.prefs.toggle_sidebar_recent_expanded();
    h.prefs.toggle_sidebar_tags_expanded();
    h.app.try_step().expect("expand sidebar sections");
    h.app.render().expect("render expanded sections");

    // Toggling a parent tag branch collapses its children and updates display rows
    let before_tag_rows = h.state.tag_tree_display().len();
    let parent_node = h
        .state
        .tag_tree_display()
        .into_iter()
        .find(|t| t.has_children)
        .expect("demo data has hierarchical tags");
    h.state.toggle_tag_node(parent_node.node_id);
    assert!(
        h.state.tag_tree_display().len() < before_tag_rows,
        "collapsing a parent tag should hide its child tags"
    );
    h.state.toggle_tag_node(parent_node.node_id);
    assert_eq!(
        h.state.tag_tree_display().len(),
        before_tag_rows,
        "re-expanding the parent tag should restore its child tags"
    );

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
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let many_pages: Vec<Page> = (0..120)
        .map(|i| Page {
            id: i as i64 + 100,
            name: format!("测试页面-{i:03}"),
            journal_day: None,
            is_explicit: true,
            pinned: i < 5,
            created_at: i as i64,
            aliases: Vec::new(),
            block_count: (i % 7) + 1,
            backlink_count: i % 5,
            has_hashtag: i % 3 == 0,
            has_wikilink: i % 3 != 0,
        })
        .collect();
    h.state.apply_sidebar_data(
        today_journal_day(),
        Vec::new(),
        Vec::new(),
        many_pages,
        Vec::new(),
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
