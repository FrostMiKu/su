use super::{HeadlessHarness, mouse_click};
use crate::widgets::lucide::{Lucide, LucideIcon};
use PhysicalKey::*;
use mirui::input::event::input::KeyModifiers;
use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;

fn primary() -> KeyModifiers {
    KeyModifiers {
        meta: true,
        ..Default::default()
    }
}

fn caret(h: &HeadlessHarness) -> Rect {
    h.app
        .world
        .get::<TextInputCaret>(h.app.focused().unwrap())
        .unwrap()
        .rect
        .unwrap()
}

pub(super) fn snapshot(h: &mut HeadlessHarness, name: &str) {
    if let Ok(path) = std::env::var("SU_SNAPSHOT_CODE") {
        for _ in 0..2 {
            h.app.try_step().unwrap();
        }
        h.app.render().unwrap();
        std::fs::write(format!("{path}-{name}.rgba"), &*h.fb.borrow()).unwrap();
    }
}

#[test]
fn code_creation_keeps_the_first_empty_line_visible_and_the_next_paragraph_outside() {
    let mut h = HeadlessHarness::editing("示例", "示例".len());
    h.key(Enter, Default::default());
    for _ in 0..3 {
        h.type_text("`");
    }
    h.key(Enter, Default::default());
    let doc = h.editor.active().unwrap();
    assert_eq!(doc.borrow().text(), "示例\n\n```\n\n```");
    assert_eq!(h.editor.cursor_byte(), "示例\n\n```\n".len());
    assert!(doc.borrow().syntax.lines[doc.borrow().line()].code);
    let first = caret(&h);
    snapshot(&mut h, "empty");
    h.type_text("fn main() {");
    h.key(Enter, Default::default());
    let second = caret(&h);
    assert_eq!(first.x, second.x);
    assert!(second.y >= first.y + first.h);
    h.key(Tab, Default::default());
    h.type_text("println!(\"你好，世界\");");
    h.key(Enter, Default::default());
    assert!(doc.borrow().text().ends_with(";\n  \n```"));
    h.key(
        Tab,
        KeyModifiers {
            shift: true,
            ..Default::default()
        },
    );
    h.type_text("}");
    snapshot(&mut h, "body");
    h.prefs.toggle_theme();
    snapshot(&mut h, "dark");
    let code = doc.borrow().text();
    h.key(ArrowDown, Default::default());
    assert_eq!(doc.borrow().text(), code);
    assert!(caret(&h).y > second.y);
    h.key(ArrowUp, Default::default());
    assert_eq!(h.editor.cursor_byte(), code.rfind('}').unwrap() + 1);
    h.key(ArrowDown, Default::default());
    h.type_text("正文");
    assert_eq!(doc.borrow().text(), format!("{code}\n\n正文"));
    assert!(!doc.borrow().syntax.lines[doc.borrow().line()].code);
}

#[test]
fn pairing_is_one_undoable_change_and_reuses_an_existing_close() {
    let mut h = HeadlessHarness::editing("~~~~rust", 8);
    h.key(Enter, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "~~~~rust\n\n~~~~");
    h.key(KeyZ, primary());
    assert_eq!(h.editor.edit_draft_text(), "~~~~rust");
    assert_eq!(h.editor.cursor_byte(), 8);
    h.key(
        KeyZ,
        KeyModifiers {
            shift: true,
            ..primary()
        },
    );
    assert_eq!(h.editor.cursor_byte(), 9);
    h.type_text("~~~");
    h.key(Enter, Default::default());
    h.type_text("~");
    h.type_text("~");
    h.type_text("~");
    h.type_text("~");
    assert_eq!(h.editor.edit_draft_text(), "~~~~rust\n~~~\n~~~~");
    h.key(Enter, Default::default());
    h.type_text("正文");
    assert_eq!(h.editor.edit_draft_text(), "~~~~rust\n~~~\n~~~~\n\n正文");
}

#[test]
fn shortcut_exits_from_the_middle_and_preserves_later_code_and_prose() {
    for gap in ["\n", "\n\n", "\n\n\n\n"] {
        let block = "```rust\nlet a = 1;\n\nlet b = 2;\n```";
        let source = format!("{block}{gap}后文");
        let mut h = HeadlessHarness::editing(&source, "```rust\nlet".len());
        h.key(Enter, primary());
        h.type_text("新段");
        assert_eq!(
            h.editor.edit_draft_text(),
            format!("{block}\n\n新段\n\n后文")
        );
    }
}

#[test]
fn arrows_cross_the_closing_fence_and_the_paragraph_separator_together() {
    let source = "~~~rust\na\n\nb\n~~~\n\n后文";
    let mut h = HeadlessHarness::editing(source, "~~~rust\na\n\nb".len());
    h.key(ArrowDown, Default::default());
    assert!(h.editor.cursor_byte() >= source.find("后文").unwrap());
    h.key(ArrowUp, Default::default());
    assert_eq!(h.editor.cursor_byte(), "~~~rust\na\n\nb".len());
    assert_eq!(h.editor.edit_draft_text(), source);
}

fn icon_positions(h: &HeadlessHarness, icon: Lucide) -> Vec<Point> {
    let mut icons: Vec<_> = h
        .app
        .world
        .query::<LucideIcon>()
        .iter()
        .filter(|(_, c)| c.icon == icon)
        .filter_map(|(node, _)| h.app.rect_of(node))
        .map(|r| Point::new(r.x + r.w / 2, r.y + r.h / 2))
        .collect();
    icons.sort_by_key(|p| p.y);
    icons
}

#[test]
fn copy_button_sends_only_the_chosen_code_to_mirui_and_preserves_the_selection() {
    let source = "~~~js\nfirst\n~~~\n\n```rust\n  let a = 1;\n\n\t// 中文 [[字面量]]\n```\n\n正文";
    let mut h = HeadlessHarness::editing(source, source.len());
    h.app.render().unwrap();
    let icons = icon_positions(&h, Lucide::Copy);
    assert_eq!(icons.len(), 2);
    let second = icons[1];
    h.key(
        ArrowLeft,
        KeyModifiers {
            shift: true,
            ..Default::default()
        },
    );
    let node = h.app.focused();
    let doc = h.editor.active().unwrap();
    h.app.render().unwrap();
    snapshot(&mut h, "languages");
    mouse_click(&mut h.app, second.x, second.y);
    h.app.try_step().unwrap();
    let data = h
        .app
        .backend
        .clipboard
        .as_ref()
        .expect("MIRUI clipboard write");
    assert_eq!(
        data.plain_text().unwrap(),
        "  let a = 1;\n\n\t// 中文 [[字面量]]"
    );
    assert_eq!(h.app.focused(), node);
    assert_eq!(doc.borrow().selected(), "文");
    assert_eq!(doc.borrow().text(), source);
    assert!(icon_positions(&h, Lucide::Check).contains(&second));
    h.key(KeyC, primary());
    assert_eq!(
        h.app
            .backend
            .clipboard
            .as_ref()
            .unwrap()
            .plain_text()
            .unwrap(),
        "文"
    );
}

#[test]
fn unsupported_clipboard_keeps_the_copy_icon_and_preserves_the_document() {
    let mut h = HeadlessHarness::editing("~~~js\nfirst\n~~~", 7);
    h.app.backend.clipboard_available = false;
    h.app.render().unwrap();
    let icon = icon_positions(&h, Lucide::Copy)[0];
    mouse_click(&mut h.app, icon.x, icon.y);
    h.app.try_step().unwrap();
    assert!(h.app.backend.clipboard.is_none());
    assert_eq!(icon_positions(&h, Lucide::Copy), [icon]);
    assert_eq!(h.editor.cursor_byte(), 7);
    assert_eq!(h.editor.edit_draft_text(), "~~~js\nfirst\n~~~");
}

#[test]
fn opening_in_front_of_a_paragraph_preserves_it_and_enter_keeps_internal_blank_lines() {
    let mut h = HeadlessHarness::editing("```js\n\n后文", 5);
    h.key(Enter, Default::default());
    h.type_text("  a");
    h.key(Enter, Default::default());
    h.key(Enter, Default::default());
    h.type_text("b");
    assert_eq!(
        h.editor.edit_draft_text(),
        "```js\n  a\n  \n  b\n```\n\n后文"
    );
    h.key(ArrowDown, Default::default());
    assert!(h.editor.cursor_byte() >= h.editor.edit_draft_text().find("后文").unwrap());
}

#[test]
fn incomplete_fence_supports_blank_lines_and_an_explicit_exit() {
    let mut h = HeadlessHarness::editing("~~~python\nprint(1)", "~~~python\nprint(1)".len());
    h.key(Enter, Default::default());
    h.key(Enter, Default::default());
    h.type_text("print(2)");
    h.key(
        Enter,
        KeyModifiers {
            control: true,
            ..Default::default()
        },
    );
    h.type_text("正文");
    assert_eq!(
        h.editor.edit_draft_text(),
        "~~~python\nprint(1)\n\nprint(2)\n~~~\n\n正文"
    );
}

#[test]
fn editing_the_language_of_a_paired_block_preserves_its_closing_fence() {
    let mut h = HeadlessHarness::editing("```\nx\n```", 3);
    h.type_text("rust");
    h.key(Enter, Default::default());
    h.type_text("y");
    assert_eq!(h.editor.edit_draft_text(), "```rust\ny\nx\n```");
}

#[test]
fn inline_backticks_still_split_like_a_paragraph() {
    let source = "```inline```";
    let mut h = HeadlessHarness::editing(source, source.len());
    h.key(Enter, Default::default());
    assert_eq!(h.editor.edit_draft_text(), format!("{source}\n\n"));
}

#[test]
fn copy_reads_live_code_and_empty_blocks_preserve_the_clipboard() {
    let source = "~~~rust\nfn main() {\n    \n}\n~~~\n\n~~~\n\n~~~";
    let mut h = HeadlessHarness::editing(source, source.find("    ").unwrap() + 4);
    h.type_text("println!(\"Hello, Su!\");");
    snapshot(&mut h, "rust");
    let icons = icon_positions(&h, Lucide::Copy);
    assert_eq!(icons.len(), 2);
    for p in icons {
        mouse_click(&mut h.app, p.x, p.y);
        h.app.try_step().unwrap();
        assert_eq!(
            h.app
                .backend
                .clipboard
                .as_ref()
                .unwrap()
                .plain_text()
                .unwrap(),
            "fn main() {\n    println!(\"Hello, Su!\");\n}"
        );
    }
}

#[test]
fn code_inside_a_quote_keeps_the_quote_prefix_out_of_the_clipboard() {
    let mut h = HeadlessHarness::editing("> ~~~js", 7);
    h.key(Enter, Default::default());
    h.type_text("const x = 1;");
    h.key(Enter, Default::default());
    h.type_text("log(x);");
    assert_eq!(
        h.editor.edit_draft_text(),
        "> ~~~js\n> const x = 1;\n> log(x);\n> ~~~"
    );
    let p = icon_positions(&h, Lucide::Copy)[0];
    mouse_click(&mut h.app, p.x, p.y);
    assert_eq!(
        h.app
            .backend
            .clipboard
            .as_ref()
            .unwrap()
            .plain_text()
            .unwrap(),
        "const x = 1;\nlog(x);"
    );
}

#[test]
fn tab_and_shift_tab_preserve_a_multiline_code_selection() {
    let source = "~~~\n甲\n乙\n~~~";
    let mut h = HeadlessHarness::editing(source, 4);
    let doc = h.editor.active().unwrap();
    let shift = KeyModifiers {
        shift: true,
        ..Default::default()
    };
    for _ in 0..3 {
        h.key(ArrowRight, shift);
    }
    assert_eq!(doc.borrow().selected(), "甲\n乙");
    h.key(Tab, Default::default());
    assert_eq!(doc.borrow().text(), "~~~\n  甲\n  乙\n~~~");
    assert_eq!(doc.borrow().selected(), "甲\n  乙");
    h.key(Tab, shift);
    assert_eq!(doc.borrow().text(), source);
    assert_eq!(doc.borrow().selected(), "甲\n乙");
}
