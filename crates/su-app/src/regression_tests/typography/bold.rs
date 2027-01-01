use super::{FontChoice, FontManager, FontRole, HeadlessHarness, TEST_W, render, snapshot};
use crate::fonts::{FONT_BODY_CJK, FONT_BOLD_CJK, system_font_families};
use crate::models::{DEFAULT_BODY_FONT_SIZE, MAX_BODY_FONT_SIZE, MIN_BODY_FONT_SIZE};
use crate::regression_tests::PageEditor;

// The test surface renders at 2x. Read the brightness of a single CJK character
// between its caret positions, independent of the page's location on screen.
fn glyph(h: &HeadlessHarness, byte: usize, ch: char) -> Vec<Vec<u8>> {
    let page = h
        .app
        .world
        .get::<PageEditor>(h.app.focused().unwrap())
        .unwrap();
    let layout = page.layout.borrow();
    let start = layout.position(0, byte);
    let end = layout.position(0, byte + ch.len_utf8());
    let left = ((layout.origin.x + start.x) * 2).to_int() as usize;
    let right = ((layout.origin.x + end.x) * 2).to_int() as usize;
    let top = ((layout.origin.y + start.y) * 2).to_int() as usize;
    let bottom = top + (start.h * 2).to_int() as usize;
    let pixels = h.fb.borrow();
    (top..bottom)
        .map(|row| {
            (left..right)
                .map(|x| pixels[(row * TEST_W + x) * 4])
                .collect()
        })
        .collect()
}

#[test]
fn bold_chinese_strokes_are_solid_in_single_weight_fonts() {
    let families = system_font_families();
    let source = "为了**降低**内存 十 **十**\n下一行";
    let mut h = HeadlessHarness::editing(source, source.len());
    h.prefs.set_dark_mode(true);
    let families: Vec<_> = families
        .iter()
        .filter(|f| {
            f.bold.is_none()
                && matches!(f.name.as_str(), "FangSong" | "STSong" | "Arial Unicode MS")
        })
        .collect();
    assert!(
        !families.is_empty(),
        "expected a single-weight Chinese font"
    );
    for family in families {
        h.prefs
            .set_font_for(FontRole::Body, FontChoice::System(family));
        for size in [
            MIN_BODY_FONT_SIZE,
            DEFAULT_BODY_FONT_SIZE,
            MAX_BODY_FONT_SIZE,
        ] {
            h.prefs.set_body_font_size(size);
            render(&mut h);
            snapshot(&h, &format!("bold-{}-{size}", family.name));
            let plain = glyph(&h, source.find('十').unwrap(), '十');
            let bold = glyph(&h, source.rfind('十').unwrap(), '十');
            // Above the crossbar, 十 has one solid vertical stroke. A displaced
            // duplicate of a thin stroke leaves two pale or disconnected lines.
            let row = plain.len() / 3;
            let ink = |line: &[u8]| line.iter().map(|&p| u32::from(p)).sum::<u32>();
            assert!(
                ink(&bold[row]) > ink(&plain[row]),
                "weight in {} at size {size}",
                family.name
            );
            let strokes = bold[row]
                .split(|&p| p < 180)
                .filter(|s| !s.is_empty())
                .count();
            assert_eq!(
                strokes, 1,
                "vertical stroke in {} at size {size}: {:?}",
                family.name, bold[row]
            );
        }
    }
    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn markdown_bold_matches_the_native_bold_face() {
    let source = "降**降**\n下一行";
    let mut h = HeadlessHarness::editing(source, source.len());
    // Use the native bold face as the plain glyph for a pixel reference.
    let fonts = h.app.world.resource::<FontManager>().unwrap();
    let bold = fonts.resolve(FONT_BOLD_CJK.cache_key());
    fonts.add_static(FONT_BODY_CJK, bold.as_ref().clone());
    render(&mut h);
    let reference = glyph(&h, 0, '降');
    let actual = glyph(&h, source.rfind('降').unwrap(), '降');
    assert!(reference.iter().flatten().any(|&p| p < 128));
    assert!(
        actual == reference,
        "Markdown changed the native bold glyph"
    );
    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}
