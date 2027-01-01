#[cfg(target_os = "macos")]
mod bold;

use mirui::core::persistence::{FieldCodec, ModelCodec};
use mirui::input::event::scroll::ScrollOffset;
use mirui::prelude::*;
use mirui::render::font::{FontFaceId, FontManager};
use mirui::surface::InputEvent;
use mirui::ui::widgets::popover::Popover;

use super::{HeadlessHarness, TEST_H, TEST_W, mouse_click, text_rect, text_rects};
use crate::bridge::open_workspace_route;
use crate::fonts::{FontChoice, FontRole, system_font_families};
use crate::models::{MAX_BODY_FONT_SIZE, Route, UiPrefs};
use crate::views::rich_text::RichParagraph;

fn render(h: &mut HeadlessHarness) {
    // Rich paragraphs feed their measured height back to layout after painting.
    for _ in 0..2 {
        h.app.try_step().unwrap();
        h.app.render().unwrap();
        assert!(h.app.last_text_layout_failure().is_none());
    }
}

fn snapshot(h: &HeadlessHarness, name: &str) {
    if let Ok(dir) = std::env::var("SU_SNAPSHOT_SETTINGS_TABS_DIR") {
        let path = std::path::Path::new(&dir).join(format!("{name}.rgba"));
        std::fs::write(path, &*h.fb.borrow()).unwrap();
    }
}

fn appearance() -> HeadlessHarness {
    let mut h = HeadlessHarness::new(false);
    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::Settings);
    render(&mut h);
    h.app.advance_ms(1000);
    h.app.send_input(InputEvent::Wheel {
        dx: Fixed::ZERO,
        dy: Fixed::from_int(-244),
        x: Fixed::from_int(500),
        y: Fixed::from_int(300),
    });
    render(&mut h);
    h
}

fn scroll_y(h: &HeadlessHarness) -> Fixed {
    h.app.world.query::<ScrollOffset>().iter().map(|(_, offset)| offset.y)
        .max().unwrap_or_default()
}

fn click(h: &mut HeadlessHarness, rect: Rect, offset: Fixed) {
    mouse_click(&mut h.app, rect.x + rect.w / 2, rect.y - offset + rect.h / 2);
    render(h);
}

fn open_picker(h: &mut HeadlessHarness, role: FontRole) -> Rect {
    let before = text_rect(h, "正文大小");
    let label = text_rect(h, role.label());
    let trigger = text_rects(h, h.prefs.font_for(role).label())
        .into_iter().find(|rect| rect.y >= label.y && rect.y < label.y + label.h)
        .expect("selected font aligned with its label");
    click(h, trigger, scroll_y(h));
    assert_eq!(h.state.font_picker_target().map(|t| t.0), Some(role));
    assert_eq!(text_rect(h, "正文大小"), before, "opening a picker moved the controls");
    let popup = h.app.world.query::<Popover>().iter()
        .filter_map(|(entity, _)| h.app.rect_of(entity))
        .find(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        .expect("visible font picker");
    assert!(popup.x >= Fixed::ZERO && popup.y >= Fixed::ZERO);
    assert!(popup.x + popup.w <= Fixed::from_int((TEST_W / 2) as i32));
    assert!(popup.y + popup.h <= Fixed::from_int((TEST_H / 2) as i32));
    popup
}

fn pick(h: &mut HeadlessHarness, popup: Rect, choice: FontChoice) {
    let row = text_rects(h, choice.label()).into_iter()
        .find(|r| r.x >= popup.x && r.y >= popup.y && r.y + r.h <= popup.y + popup.h)
        .expect("font listed in popover");
    click(h, row, Fixed::ZERO);
    assert!(h.state.font_picker_target().is_none());
}

fn face(h: &HeadlessHarness, token: FontToken) -> FontFaceId {
    h.app.world.resource::<FontManager>().unwrap()
        .resolve(token.cache_key()).provider().face_id()
}

#[test]
fn font_rows_and_preview_stay_separate() {
    let mut h = appearance();
    snapshot(&h, "typography");
    h.prefs.set_sidebar_ratio(Fixed::from_f32(0.36));
    h.prefs.set_body_font_size(MAX_BODY_FONT_SIZE);
    render(&mut h);
    snapshot(&h, "narrow");
    for (sidebar, size) in [(true, h.prefs.body_font_size()), (false, MAX_BODY_FONT_SIZE)] {
        if sidebar != h.prefs.sidebar_open() {
            h.prefs.toggle_sidebar();
        }
        h.prefs.set_body_font_size(size);
        render(&mut h);
        let mut previous = text_rect(&h, "字体与排版");
        for role in FontRole::ALL {
            let title = text_rect(&h, role.label());
            let description = text_rect(&h, role.description());
            assert!(previous.y + previous.h < title.y, "rows overlap at {role:?}");
            assert!(title.y + title.h <= description.y);
            previous = description;
        }
        let size = text_rect(&h, "正文大小");
        let preview = text_rect(&h, "排版实时预览");
        let width = text_rect(&h, "内容宽度");
        assert!(previous.y + previous.h < size.y && size.y + size.h < preview.y);
        assert!(preview.y + preview.h < width.y);
    }
    h.app.send_input(InputEvent::Wheel {
        dx: Fixed::ZERO,
        dy: Fixed::from_int(-500),
        x: Fixed::from_int(500),
        y: Fixed::from_int(300),
    });
    render(&mut h);
    snapshot(&h, "typography_large");
    h.prefs.toggle_sidebar();
    render(&mut h);
    snapshot(&h, "narrow_bottom");
    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn presets_and_installed_fonts_are_independent_for_each_role() {
    let mut h = appearance();
    let sans = face(&h, FontToken::Default);
    let sans_heading = face(&h, FontToken::Heading);
    let popup = open_picker(&mut h, FontRole::Body);
    snapshot(&h, "picker");
    pick(&mut h, popup, FontChoice::Serif);
    assert_eq!(h.prefs.font_for(FontRole::Body), FontChoice::Serif);
    let serif = face(&h, FontToken::Default);
    assert_ne!(serif, sans);
    assert_eq!(face(&h, FontToken::Heading), sans_heading);

    let popup = open_picker(&mut h, FontRole::Heading);
    pick(&mut h, popup, FontChoice::Mono);
    let mono_heading = face(&h, FontToken::Heading);
    assert_ne!(mono_heading, sans_heading);
    assert_eq!(face(&h, FontToken::Default), serif);
    assert_eq!(h.prefs.font_for(FontRole::Ui), FontChoice::Sans);
    snapshot(&h, "mixed");

    let system = FontChoice::System(system_font_families().first().expect("installed font"));
    let popup = open_picker(&mut h, FontRole::Body);
    h.state.font_search_doc().set_text("zzzzzzzzzzzzzzzzzzzzzzzz").unwrap();
    render(&mut h);
    assert_eq!(h.state.font_picker_items_len(), 0);
    h.state.font_search_doc().set_text(system.label()).unwrap();
    render(&mut h);
    pick(&mut h, popup, system);
    assert_eq!(h.prefs.font_for(FontRole::Body), system);
    let chosen = face(&h, FontToken::Default);
    assert_ne!(chosen, serif);
    assert_eq!(face(&h, FontToken::Heading), mono_heading);

    let popup = open_picker(&mut h, FontRole::Ui);
    pick(&mut h, popup, FontChoice::Serif);
    assert_eq!(h.prefs.font_for(FontRole::Ui), FontChoice::Serif);
    assert_eq!(face(&h, FontToken::Default), chosen);
    assert_eq!(h.prefs.font_for(FontRole::Heading), FontChoice::Mono);

    open_picker(&mut h, FontRole::Heading);
    mouse_click(&mut h.app, Fixed::from_int(30), Fixed::from_int(30));
    render(&mut h);
    assert!(h.state.font_picker_target().is_none());
    assert_eq!(face(&h, FontToken::Heading), mono_heading);

    let reset = text_rect(&h, "恢复默认");
    let offset = scroll_y(&h);
    click(&mut h, reset, offset);
    for role in FontRole::ALL {
        assert_eq!(h.prefs.font_for(role), FontChoice::default());
    }
    assert_eq!(face(&h, FontToken::Default), sans);
    assert_eq!(face(&h, FontToken::Heading), sans_heading);

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn typography_round_trips_with_other_preferences() {
    let system = FontChoice::System(system_font_families().first().expect("installed font"));
    let mut prefs = UiPrefs::default();
    prefs.set_font_for(FontRole::Ui, system);
    prefs.set_font_for(FontRole::Heading, FontChoice::Mono);
    prefs.set_font_for(FontRole::Body, FontChoice::Serif);
    prefs.set_dark_mode(true);

    let codec = FieldCodec::<UiPrefs>::default();
    let mut bytes = Vec::new();
    codec.encode(&prefs, &mut bytes).unwrap();
    let mut restored = UiPrefs::default();
    let prepared = codec.prepare(&restored, &bytes).unwrap();
    codec.apply(&mut restored, prepared);
    assert_eq!(restored.ui_font_family, system);
    assert_eq!(restored.heading_font_family, FontChoice::Mono);
    assert_eq!(restored.body_font_family, FontChoice::Serif);
    assert!(restored.dark_mode);
}

fn preview_pixels(h: &HeadlessHarness) -> [Vec<u8>; 2] {
    let caption = text_rect(h, "排版实时预览");
    let width = text_rect(h, "内容宽度");
    let mut areas = h.app.world.query::<RichParagraph>().iter()
        .filter_map(|(node, rich)| {
            let rect = h.app.rect_of(node)?;
            (rect.y > caption.y && rect.y < width.y).then_some((rect, rich.laid_out_height()?))
        }).collect::<Vec<_>>();
    areas.sort_by_key(|(r,_)| r.y);
    let areas: [(_, _); 2] = areas.try_into().expect("heading and body previews");
    let mut previous_bottom = caption.y + caption.h;
    let fb = h.fb.borrow();
    let pixels = areas.map(|(r, height)| {
        assert!(r.y > previous_bottom && r.h >= height, "preview overlaps or clips text");
        previous_bottom = r.y + r.h;
        let x = (r.x * 2).to_int() as usize;
        let w = (r.w * 2).to_int() as usize;
        let y = ((r.y - scroll_y(h)) * 2).to_int() as usize;
        let end = y + (height * 2).to_int() as usize;
        assert!(end <= TEST_H);
        (y..end).flat_map(|row| {
            let start = (row * TEST_W + x) * 4;
            fb[start..start + w * 4].iter().copied()
        }).collect()
    });
    assert!(previous_bottom < width.y);
    pixels
}

#[test]
fn live_preview_updates_only_the_selected_text() {
    let mut h = appearance();
    h.app.send_input(InputEvent::Wheel {
        dx: Fixed::ZERO, dy: Fixed::from_int(-90),
        x: Fixed::from_int(500), y: Fixed::from_int(300),
    });
    render(&mut h);
    snapshot(&h, "preview_default");
    let [title, body] = preview_pixels(&h);

    h.prefs.set_font_for(FontRole::Heading, FontChoice::Serif);
    render(&mut h);
    snapshot(&h, "preview_heading");
    let [new_title, same_body] = preview_pixels(&h);
    assert!(new_title != title, "heading preview should change");
    assert!(same_body == body, "body preview should stay stable");

    h.prefs.set_font_for(FontRole::Body, FontChoice::Serif);
    render(&mut h);
    snapshot(&h, "preview_serif");
    let [same_title, new_body] = preview_pixels(&h);
    assert!(new_title == same_title, "heading preview should stay stable");
    assert!(new_body != body, "body preview should change");
    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
#[cfg(target_os = "macos")]
fn emoji_render_in_color_and_keep_their_editing_boundaries() {
    use super::PageEditor;
    use mirui::prelude::PhysicalKey::{ArrowLeft, Backspace};

    let samples = ["😀", "🚀", "👍🏽", "👩‍💻", "❤️", "🇨🇳", "1️⃣", "👨‍👩‍👧‍👦"];
    let line = format!("中{}文", samples.concat());
    let source = format!("{line}\n# 标题 🚀\n**加粗 👍🏽** 和 `代码 👩‍💻` 与 [[项目❤️]]");
    let mut h = HeadlessHarness::editing(&source, line.len());
    render(&mut h);
    snapshot(&h, "emoji");
    {
        let page = h
            .app
            .world
            .get::<PageEditor>(h.app.focused().unwrap())
            .unwrap();
        let layout = page.layout.borrow();
        let pixels = h.fb.borrow();
        for emoji in samples {
            let byte = line.find(emoji).unwrap();
            let start = layout.position(0, byte);
            let end = layout.position(0, byte + emoji.len());
            let x = ((layout.origin.x + start.x) * 2).to_int() as usize;
            let y = ((layout.origin.y + start.y) * 2).to_int() as usize;
            let width = ((end.x - start.x) * 2).to_int() as usize;
            let height = (start.h * 2).to_int() as usize;
            let colorful = (y..y + height).any(|row| {
                let first = (row * TEST_W + x) * 4;
                pixels[first..first + width * 4]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) > 35)
            });
            assert!(colorful, "{emoji} should paint in color");
            assert_eq!(
                layout.offset(start.x + (end.x - start.x) * 3 / 4, start.y + start.h / 2),
                byte + emoji.len()
            );
        }
    }
    h.prefs.set_dark_mode(true);
    h.prefs.set_font_for(FontRole::Body, FontChoice::Serif);
    render(&mut h);
    snapshot(&h, "emoji-dark");
    h.key(ArrowLeft, Default::default());
    for emoji in samples.iter().rev() {
        h.key(Backspace, Default::default());
        assert_eq!(h.editor.cursor_byte(), line.find(emoji).unwrap());
    }
    assert_eq!(h.editor.edit_draft_text(), source.replace(&line, "中文"));
    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
#[cfg(target_os = "macos")]
fn emoji_in_page_names_render_in_the_sidebar_heading_and_search_field() {
    let mut h = HeadlessHarness::new(false);
    let name = "开发 👩‍💻👍🏽🏳️‍🌈🇯🇵";
    h.create_block(name, "🌟 发布计划");
    h.open_detail(name);
    render(&mut h);
    assert!(text_rects(&h, name).len() >= 2);
    snapshot(&h, "emoji-page");

    open_workspace_route(&h.bus, &h.nav, &h.editor, &h.suggest, Route::Search);
    h.state.search_query().set_text(name).unwrap();
    h.app.advance_ms(1000);
    render(&mut h);
    snapshot(&h, "emoji-search");
    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn wrapping_keeps_emoji_together_in_prose_and_inline_code() {
    use crate::fonts::build_font_manager;
    use crate::views::rich_text::layout::layout_rich_spans;
    use su_core::model::{InlineStyle, RichSpan};

    let fonts = build_font_manager();
    let family = "👨‍👩‍👧‍👦";
    let text = family.repeat(24);
    for code in [false, true] {
        let spans = [RichSpan::Text {
            text: text.clone(),
            style: InlineStyle {
                code,
                ..Default::default()
            },
        }];
        let layout =
            layout_rich_spans(&fonts, &spans, 16, false, false, false, Fixed::from_int(85));
        assert!(layout.line_start_chars.len() > 1);
        for start in layout.line_start_chars {
            assert_eq!(
                start % family.chars().count(),
                0,
                "line split a family emoji"
            );
        }
    }
}
