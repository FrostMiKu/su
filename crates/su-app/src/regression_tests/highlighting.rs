use super::{
    HeadlessHarness, PageEditor, block_boundaries::editing_with_input_method, code_blocks::snapshot,
};
use crate::views::rich_text::layout::RichLayout;
use PhysicalKey::*;
use mirui::prelude::*;
use mirui::ui::widgets::EditorCursor;

fn line(h: &HeadlessHarness, i: usize) -> RichLayout {
    let node = h.app.focused().unwrap();
    let page = h.app.world.get::<PageEditor>(node).unwrap();
    page.layout.borrow().rows[i].cells[0].layout.clone()
}

/// Inspect the rendered colour of a substring, independent of font fallback and run splitting.
fn color(row: &RichLayout, part: &str) -> ThemedColor {
    let byte = row
        .visible_text
        .find(part)
        .unwrap_or_else(|| panic!("{part:?} in {:?}", row.visible_text));
    let char_index = row.visible_text[..byte].chars().count();
    let index = row
        .caret_slots
        .iter()
        .position(|slot| slot.visible_chars.contains(&char_index))
        .unwrap();
    row.runs
        .iter()
        .flat_map(|run| std::iter::repeat_n(run.color, run.glyphs.len()))
        .nth(index)
        .unwrap()
}

fn select(h: &mut HeadlessHarness, at: usize) {
    h.editor
        .active()
        .unwrap()
        .borrow_mut()
        .select(EditorCursor::caret(at));
    h.app.try_step().unwrap();
}

#[test]
fn code_and_active_markdown_keep_their_source_and_colors_as_focus_moves() {
    let source = "整理 **笔记** 👩‍💻，用 `cargo test` 检查 [[项目]] #开发\n\n~~~rust\nfn main() {\n    let count = 42; // 数量\n    println!(\"你好，Su!\");\n}\n~~~";
    let mut h = HeadlessHarness::editing(source, "整理 **笔记".len());
    let plain = ColorToken::OnSurface.into();
    let active = line(&h, 0);
    assert_eq!(active.visible_text, source.lines().next().unwrap());
    for s in ["**笔记**", "cargo", "[[项目]]", "#开发"] {
        assert_ne!(color(&active, s), plain);
    }
    assert_eq!(color(&active, "整理"), plain);
    let preview = line(&h, 4);
    assert_ne!(color(&preview, "let"), plain);
    assert_ne!(color(&preview, "42"), color(&preview, "let"));
    assert_ne!(color(&preview, "//"), color(&preview, "42"));
    assert_eq!(color(&preview, "数量"), color(&preview, "//"));
    snapshot(&mut h, "highlight-light");
    h.prefs.toggle_theme();
    snapshot(&mut h, "highlight-dark");
    select(&mut h, source.find("42").unwrap());
    assert_eq!(
        line(&h, 0).visible_text,
        "整理 笔记 👩‍💻，用 cargo test 检查 项目 #开发"
    );
    assert_eq!(color(&line(&h, 4), "let"), color(&preview, "let"));
    h.type_text("1");
    assert_eq!(color(&line(&h, 4), "142"), color(&preview, "42"));
    assert_eq!(h.editor.edit_draft_text(), source.replace("42", "142"));
}

#[test]
fn changing_a_multiline_comment_updates_cached_rows_and_stops_at_the_fence() {
    let source = "~~~rs\n/*\n\nlet a = 2;\n~~~\n\n~~~rust\nlet b = 1;\n~~~";
    let mut h = HeadlessHarness::editing(source, "~~~rs\n/*".len());
    let keyword = color(&line(&h, 7), "let");
    let comment = color(&line(&h, 1), "/*");
    assert_ne!(comment, keyword);
    assert_eq!(color(&line(&h, 3), "let"), comment);
    h.type_text("*/");
    assert_eq!(color(&line(&h, 3), "let"), keyword);
    h.key(Backspace, Default::default());
    assert_eq!(color(&line(&h, 3), "let"), comment);
    assert_eq!(color(&line(&h, 7), "let"), keyword);
}

#[test]
fn changing_language_preserves_wrapping_glyph_origins_and_caret_positions() {
    let body = "let x = foo(123); println!(\"中文\"); ".repeat(5);
    let source = format!("~~~\n{body}\n~~~");
    let mut h = HeadlessHarness::editing(&source, 3);
    let plain = line(&h, 1);
    assert!(plain.line_start_chars.len() > 1);
    assert_eq!(color(&plain, "let"), ColorToken::OnSurface.into());
    h.type_text("RUST");
    let highlighted = line(&h, 1);
    assert_ne!(color(&highlighted, "let"), color(&plain, "let"));
    assert_eq!(plain.line_start_chars, highlighted.line_start_chars);
    let geometry = |row: &RichLayout| {
        let glyphs: Vec<_> = row
            .runs
            .iter()
            .flat_map(|run| {
                run.glyphs.iter().map(|g| {
                    (
                        run.x.to_bits() + (g.origin.x - run.glyphs[0].origin.x),
                        run.y.to_bits() + (g.origin.y - run.glyphs[0].origin.y),
                    )
                })
            })
            .collect();
        let slots: Vec<_> = row
            .caret_slots
            .iter()
            .map(|slot| (slot.line_idx, slot.x_start, slot.x_end))
            .collect();
        (glyphs, slots)
    };
    assert_eq!(geometry(&plain), geometry(&highlighted));
    h.type_text("unknown");
    assert_eq!(color(&line(&h, 1), "let"), ColorToken::OnSurface.into());
}

#[test]
fn a_quoted_python_string_uses_code_offsets_during_composition_and_commit() {
    let source = "> ~~~py\n> value = \"\"\"世界\n> hello\"\"\" # 备注\n> ~~~";
    let mut h = editing_with_input_method(source, source.find("hello").unwrap());
    let string = color(&line(&h, 1), "世界");
    assert_ne!(string, ColorToken::OnSurface.into());
    h.key(KeyN, Default::default());
    let preview = line(&h, 2);
    assert_eq!(preview.visible_text, "> nihello\"\"\" # 备注");
    assert_eq!(color(&preview, "ni"), string);
    assert_ne!(color(&preview, ">"), string);
    assert_ne!(color(&preview, "备注"), string);
    assert_eq!(h.editor.edit_draft_text(), source);
    h.key(Enter, Default::default());
    assert_eq!(color(&line(&h, 2), "你"), string);
    assert_eq!(
        h.editor.edit_draft_text(),
        source.replace("hello", "你hello")
    );
}

#[test]
fn markdown_source_distinguishes_markers_links_and_literal_brackets() {
    let source =
        "## 标题\n\n> - [ ] 整理 [[ wow ]] 与 [[Project Notes|项目]]\n\n#标签 后文 **重点**";
    let mut h = HeadlessHarness::editing(source, 0);
    let plain = ColorToken::OnSurface.into();
    assert_ne!(color(&line(&h, 0), "##"), plain);
    select(&mut h, source.find("整理").unwrap());
    let row = line(&h, 2);
    for marker in [">", "-", "[ ]", "[[Project", "项目"] {
        assert_ne!(color(&row, marker), plain);
    }
    assert_eq!(color(&row, "wow"), plain);
    select(&mut h, source.len());
    let tag = line(&h, 4);
    assert_ne!(color(&tag, "#标签"), plain);
    assert_eq!(color(&tag, "后文"), plain);
    assert_ne!(color(&tag, "重点"), plain);
}

#[test]
fn fenced_languages_use_their_own_syntax_and_keep_unknown_code_plain() {
    let cases = [
        ("ts", "const n = 7", "const"),
        ("JSON", r#"{"answer": 42}"#, "answer"),
        ("toml", "[package]", "package"),
        ("md", "**重点**", "重点"),
        ("diff", "+ new line", "new"),
        ("py", "def run():", "def"),
        ("rs", "fn run() {}", "fn"),
    ];
    let mut source = String::new();
    for (name, body, _) in cases {
        source.push_str(&format!("~~~{name} extra\n{body}\n~~~\n\n"));
    }
    source.push_str("~~~unknown\n**普通代码** #tag\n~~~");
    let h = HeadlessHarness::editing(&source, 0);
    let plain = ColorToken::OnSurface.into();
    for (index, (name, _, token)) in cases.iter().enumerate() {
        assert_ne!(color(&line(&h, index * 4 + 1), token), plain, "{name}");
    }
    let unknown = line(&h, cases.len() * 4 + 1);
    assert_eq!(color(&unknown, "普通代码"), plain);
    assert_eq!(color(&unknown, "#tag"), plain);
}
