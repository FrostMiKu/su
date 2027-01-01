use std::path::Path;
use std::time::Duration;

use mirui::input::event::input::{
    KEY_A, KEY_C, KEY_V, KEY_X, KeyModifiers, PointerButton, PointerKind, TextCommitted,
};
use mirui::input::event::scroll::ScrollOffset;
use mirui::prelude::*;
use mirui::surface::{InputEvent, MaximizeRequest};
use mirui::ui::widgets::{DEFAULT_TOOLTIP_DELAY_MS, TextInput, TooltipState};

use super::{HeadlessHarness, click_tool, toolbar_rect};
use crate::models::Route;
use crate::theme::{DARK_THEME_ID, LIGHT_THEME_ID};
use crate::views::toolbar::DocumentScroll;
use crate::window::TOOLBAR_HEIGHT;

#[test]
fn native_scroll_quantizes_fractional_retina_deltas_onto_physical_pixels() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content()));
    h.state.dismiss_toast();
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();

    // Send several fractional Retina 2x wheel deltas and verify each published offset
    // stays aligned to exact physical pixels (multiples of 0.5 logical px at 2x scale)
    // while preserving the accumulated distance.
    for _ in 0..6 {
        h.app.send_input(InputEvent::Wheel {
            x: Fixed::from_int(520),
            y: Fixed::from_int(300),
            dx: Fixed::ZERO,
            dy: Fixed::from_f32(-11.33),
        });
        h.app.try_step().unwrap();
        let (scroll_entity, _) = h
            .app
            .world
            .query::<DocumentScroll>()
            .iter()
            .next()
            .expect("journal scroll container");
        let y = h
            .app
            .world
            .get::<ScrollOffset>(scroll_entity)
            .expect("ScrollOffset")
            .y;
        let phys = y * Fixed::from_int(2);
        assert_eq!(
            phys,
            Fixed::from_int(phys.trunc_to_int()),
            "2x scroll offset {y:?} must map to an exact physical pixel"
        );
    }

    let (scroll_entity, _) = h.app.world.query::<DocumentScroll>().iter().next().unwrap();
    let final_y = h.app.world.get::<ScrollOffset>(scroll_entity).unwrap().y;
    assert!(
        (final_y.to_f32() - 68.0).abs() <= 1.0,
        "subpixel remainders should accumulate near 67.98, got {}",
        final_y.to_f32()
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn primary_keymap_chords_drive_search_sidebar_and_settings() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() > 0));
    h.app.try_step().unwrap();

    // Primary + K -> Search
    h.key(PhysicalKey::KeyK, KeyModifiers::PRIMARY);
    assert_eq!(h.nav.top(), Some(Route::Search));

    // Primary + \ -> toggle sidebar
    assert!(h.prefs.sidebar_open());
    h.key(PhysicalKey::Backslash, KeyModifiers::PRIMARY);
    assert!(!h.prefs.sidebar_open());
    h.key(PhysicalKey::Backslash, KeyModifiers::PRIMARY);
    assert!(h.prefs.sidebar_open());

    // Primary + , -> Settings
    h.key(PhysicalKey::Comma, KeyModifiers::PRIMARY);
    assert_eq!(h.nav.top(), Some(Route::Settings));

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn integrated_chrome_insets_and_window_drag_region_behave_natively() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() > 0));
    h.state.dismiss_toast();
    h.app.try_step().unwrap();

    // 1. Clicking an interactive toolbar button must NOT trigger window drag.
    click_tool(&mut h, "收起侧边栏");
    assert!(!h.prefs.sidebar_open());
    assert!(!h.app.backend.window_host.as_ref().unwrap().take_drag());

    // 2. Windowed leading chrome inset shifts the collapsed toggle past macOS traffic lights.
    h.app.backend.chrome_insets = WindowChromeInsets {
        titlebar_height: Fixed::from_int(TOOLBAR_HEIGHT),
        leading: Fixed::from_int(80),
        trailing: Fixed::ZERO,
    };
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    let windowed_x = toolbar_rect(&h, "展开侧边栏").x;
    assert!(
        windowed_x >= Fixed::from_int(76),
        "windowed toggle should clear traffic lights, got x={windowed_x:?}"
    );

    // 3. Fullscreen drops leading inset to 0 and slides the toggle flush left.
    h.app.backend.chrome_insets = WindowChromeInsets {
        titlebar_height: Fixed::from_int(TOOLBAR_HEIGHT),
        leading: Fixed::ZERO,
        trailing: Fixed::ZERO,
    };
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    let fullscreen_x = toolbar_rect(&h, "展开侧边栏").x;
    assert!(
        fullscreen_x < Fixed::from_int(24),
        "fullscreen toggle should slide flush left, got x={fullscreen_x:?}"
    );

    // 4. Single press on empty toolbar drag region starts a window drag; double-click triggers native titlebar action.
    let drag_x = Fixed::from_int(420);
    let drag_y = Fixed::from_int(TOOLBAR_HEIGHT / 2);
    h.app.send_input(InputEvent::PointerDown {
        x: drag_x,
        y: drag_y,
        button: PointerButton::Primary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    h.app.try_step().unwrap();
    assert!(
        h.app.backend.window_host.as_ref().unwrap().take_drag(),
        "empty toolbar space should start native window drag"
    );

    h.app.advance_ms(120);
    h.app.send_input(InputEvent::PointerDown {
        x: drag_x,
        y: drag_y,
        button: PointerButton::Primary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    h.app.try_step().unwrap();
    assert_eq!(
        h.app.backend.window_host.as_ref().unwrap().take_maximize(),
        Some(MaximizeRequest::TitlebarDoubleClick),
        "double-clicking empty toolbar space should dispatch native titlebar double-click"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn search_text_input_hides_inner_focus_border_while_preserving_selection_and_preedit_colors() {
    let mut h = HeadlessHarness::new(false);
    h.key(PhysicalKey::KeyK, KeyModifiers::PRIMARY);
    h.app.try_step().unwrap();

    let mut count = 0usize;
    for (_, ti) in h.app.world.query::<TextInput>().iter() {
        count += 1;
        assert_eq!(ti.focus_border_color, None);
        assert_eq!(ti.selection_color, ThemedColor::Token(ColorToken::Primary));
        assert_eq!(
            ti.preedit_underline_color,
            ThemedColor::Token(ColorToken::Primary)
        );
    }
    assert!(count > 0, "Search route should mount a TextInput");

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[cfg(all(unix, target_has_atomic = "ptr"))]
#[test]
fn system_font_loader_uses_zero_heap_copy_mmap_and_caches_handles() {
    let candidates = [
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/System/Library/Fonts/HelveticaNeue.ttc",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    let Some(path) = candidates.iter().map(Path::new).find(|p| p.is_file()) else {
        return;
    };
    let first = crate::fonts::load_shared_font_bytes(path).expect("load system font via mmap");
    let second = crate::fonts::load_shared_font_bytes(path).expect("reuse cached font mapping");
    assert_eq!(
        first.buffer_bytes(),
        0,
        "read-only system font should be mmap-backed with zero heap copy"
    );
    assert_eq!(second.buffer_bytes(), 0);
    assert_eq!(first.as_slice().len(), second.as_slice().len());
    assert!(!first.as_slice().is_empty());
}

#[test]
fn native_cjk_tooltip_wakes_idle_loop_and_paints_fallback_glyphs() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() > 0));
    h.state.dismiss_toast();
    h.app.backend.chrome_insets = WindowChromeInsets {
        titlebar_height: Fixed::from_int(TOOLBAR_HEIGHT),
        leading: Fixed::from_int(78),
        trailing: Fixed::ZERO,
    };
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();

    let btn_rect = toolbar_rect(&h, "收起侧边栏");
    h.app.send_input(InputEvent::PointerMove {
        x: btn_rect.x + btn_rect.w / 2,
        y: btn_rect.y + btn_rect.h / 2,
        kind: PointerKind::Mouse,
        id: 0,
    });
    h.app.try_step().unwrap();

    // Pending tooltip hover must track the target and wait until the delay elapses.
    let pending = h
        .app
        .world
        .resource::<TooltipState>()
        .expect("TooltipState exists");
    assert!(
        pending.hovered_target().is_some(),
        "hovering a Tooltip button should record hovered_target"
    );
    assert!(!pending.is_visible());

    // Advance past the hover delay so the shared tooltip overlay appears.
    h.app.advance_ms(DEFAULT_TOOLTIP_DELAY_MS + 50);
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
    assert!(h.app.last_text_layout_failure().is_none());

    let state = h
        .app
        .world
        .resource::<TooltipState>()
        .expect("TooltipState exists");
    assert!(state.is_visible(), "tooltip should be visible after delay");
    let overlay_entity = state
        .overlay_entity()
        .expect("shared tooltip overlay entity exists");
    let overlay_rect = h
        .app
        .rect_of(overlay_entity)
        .expect("TooltipOverlay has computed rect");
    assert!(
        overlay_rect.w > Fixed::from_int(60) && overlay_rect.h > Fixed::from_int(14),
        "CJK tooltip overlay rect unexpectedly small: {overlay_rect:?}"
    );

    // Verify both Light and Dark themes render crisp text ink inside the tooltip overlay.
    let count_ink = |h: &HeadlessHarness, rect: Rect, bg: Color| -> usize {
        let fb = h.fb.borrow();
        let x0 = ((rect.x.to_f32() + 4.0) * 2.0).max(0.0) as usize;
        let y0 = ((rect.y.to_f32() + 2.0) * 2.0).max(0.0) as usize;
        let x1 = (((rect.x + rect.w).to_f32() - 4.0) * 2.0).max(0.0) as usize;
        let y1 = (((rect.y + rect.h).to_f32() - 2.0) * 2.0).max(0.0) as usize;
        let mut ink = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let off = (y * super::TEST_W + x) * 4;
                if off + 4 <= fb.len()
                    && (fb[off].abs_diff(bg.r) > 20
                        || fb[off + 1].abs_diff(bg.g) > 20
                        || fb[off + 2].abs_diff(bg.b) > 20)
                {
                    ink += 1;
                }
            }
        }
        ink
    };

    let light_bg = h.app.theme().resolve(ColorToken::SurfaceVariant);
    let light_ink = count_ink(&h, overlay_rect, light_bg);
    assert!(
        light_ink >= 120,
        "light CJK tooltip should paint glyph pixels inside {overlay_rect:?}, got {light_ink}"
    );
    if let Ok(dir) = std::env::var("SU_QA_SNAPSHOT_DIR") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(
            Path::new(&dir).join("tooltip_cjk_light.rgba"),
            &*h.fb.borrow(),
        );
    }

    h.prefs.set_dark_mode(true);
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
    let dark_bg = h.app.theme().resolve(ColorToken::SurfaceVariant);
    let dark_ink = count_ink(&h, overlay_rect, dark_bg);
    assert!(
        dark_ink >= 120,
        "dark CJK tooltip should paint glyph pixels inside {overlay_rect:?}, got {dark_ink}"
    );
    if let Ok(dir) = std::env::var("SU_QA_SNAPSHOT_DIR") {
        let _ = std::fs::write(
            Path::new(&dir).join("tooltip_cjk_dark.rgba"),
            &*h.fb.borrow(),
        );
    }

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn page_editor_uses_suppress_focus_ring_without_mutating_theme_focus_token() {
    let h = HeadlessHarness::editing("测试聚焦环抑制", 0);
    let editor_node = h.app.focused().expect("PageEditor should hold focus");
    assert!(
        h.app.world.has::<SuppressFocusRing>(editor_node),
        "PageEditor must carry native SuppressFocusRing"
    );
    let focus_color = h.app.theme().resolve(ColorToken::Focus);
    assert!(
        focus_color.a > 0,
        "global Theme ColorToken::Focus must stay opaque while editing, got {focus_color:?}"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn theme_catalog_switching_updates_theme_id_and_syncs_window_color_scheme() {
    let mut h = HeadlessHarness::new(false);
    h.app.try_step().unwrap();
    assert_eq!(h.app.theme().id().as_str(), LIGHT_THEME_ID);
    assert_eq!(h.app.theme().color_scheme(), ColorScheme::Light);

    h.prefs.set_dark_mode(true);
    h.app.try_step().unwrap();
    assert_eq!(h.app.theme().id().as_str(), DARK_THEME_ID);
    assert_eq!(h.app.theme().color_scheme(), ColorScheme::Dark);
    assert_eq!(
        h.app.backend.window_theme,
        Some(Some(ColorScheme::Dark)),
        "switching to dark theme should sync native window chrome to Dark"
    );

    h.prefs.set_dark_mode(false);
    h.app.try_step().unwrap();
    assert_eq!(h.app.theme().id().as_str(), LIGHT_THEME_ID);
    assert_eq!(h.app.theme().color_scheme(), ColorScheme::Light);
    assert_eq!(
        h.app.backend.window_theme,
        Some(Some(ColorScheme::Light)),
        "switching to light theme should sync native window chrome to Light"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn single_line_text_input_uses_native_editing_and_clipboard_shortcuts() {
    let mut h = HeadlessHarness::new(false);
    h.key(PhysicalKey::KeyK, KeyModifiers::PRIMARY);
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();

    let (input_node, rect) = h
        .app
        .world
        .query::<TextInput>()
        .iter()
        .filter(|(e, _)| !mirui::ui::branch::is_hidden_in_tree(&h.app.world, *e))
        .filter_map(|(e, _)| {
            h.app
                .rect_of(e)
                .filter(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO)
                .map(|r| (e, r))
        })
        .next()
        .expect("Search TextInput laid out");
    super::mouse_click(&mut h.app, rect.x + rect.w / 2, rect.y + rect.h / 2);
    assert_eq!(h.app.focused(), Some(input_node));

    let query = |h: &HeadlessHarness| h.state.search_query().read(|s| s.to_string());
    let send_shortcut = |h: &mut HeadlessHarness, code: u32, physical: PhysicalKey| {
        h.app.send_input(InputEvent::Key {
            code,
            physical: Some(physical),
            pressed: true,
            modifiers: Some(KeyModifiers::PRIMARY),
            repeat: Some(false),
        });
        h.app.try_step().unwrap();
    };

    h.app.send_input(TextCommitted::new("笔记").into());
    h.app.try_step().unwrap();
    assert_eq!(query(&h), "笔记");

    // Native Undo / Redo via TextEditing.
    h.key_with_text(PhysicalKey::KeyZ, KeyModifiers::PRIMARY, "z");
    assert_eq!(query(&h), "");
    h.key_with_text(
        PhysicalKey::KeyZ,
        KeyModifiers {
            shift: true,
            ..KeyModifiers::PRIMARY
        },
        "Z",
    );
    assert_eq!(query(&h), "笔记");

    // Native Select All / Copy / Cut / Paste via KeyboardDelivery + selection::Shortcut.
    send_shortcut(&mut h, KEY_A, PhysicalKey::KeyA);
    send_shortcut(&mut h, KEY_C, PhysicalKey::KeyC);
    assert_eq!(
        h.app
            .backend
            .clipboard
            .as_ref()
            .and_then(|d| d.plain_text().ok()),
        Some("笔记")
    );
    send_shortcut(&mut h, KEY_X, PhysicalKey::KeyX);
    assert_eq!(query(&h), "");
    send_shortcut(&mut h, KEY_V, PhysicalKey::KeyV);
    assert_eq!(query(&h), "笔记");

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}
