use super::super::{click_label, text_rect};
use super::{
    HeadlessHarness, click_tool, mouse_click, point, popup, primary, render, select, selected,
    snapshot, wheel,
};
use crate::bridge::LinkOpener;
use mirui::prelude::{Fixed, PhysicalKey::*};
use std::{cell::RefCell, rc::Rc};

fn select_text(h: &mut HeadlessHarness, text: &str) {
    let start = h.editor.edit_draft_text().find(text).unwrap();
    select(h, start, start + text.len());
}

fn edit(h: &mut HeadlessHarness) {
    let node = h.app.focused();
    click_tool(h, "超链接");
    render(h);
    assert_ne!(h.app.focused(), node);
    assert!(h.app.focused().is_some());
}

#[test]
fn toolbar_creates_edits_and_removes_a_hyperlink_without_losing_selection() {
    let mut h = HeadlessHarness::editing("参考 官方文档。", 0);
    let node = h.app.focused();
    select_text(&mut h, "官方文档");
    snapshot(&mut h, "hyperlink-toolbar");
    edit(&mut h);
    h.type_text("https://example.org/docs#intro");
    render(&mut h);
    snapshot(&mut h, "hyperlink-new");
    h.key(Enter, Default::default());
    render(&mut h);
    let saved = "参考 [官方文档](https://example.org/docs#intro)。";
    assert_eq!(h.editor.edit_draft_text(), saved);
    assert_eq!(h.app.focused(), node);
    assert_eq!(selected(&h), "官方文档");
    edit(&mut h);
    assert_eq!(
        h.editor.hyperlink_input().read(|s| s.to_string()),
        "https://example.org/docs#intro"
    );
    snapshot(&mut h, "hyperlink-edit");
    h.type_text("https://example.net/");
    click_label(&mut h, "保存");
    render(&mut h);
    assert_eq!(
        h.editor.edit_draft_text(),
        "参考 [官方文档](https://example.net/)。"
    );
    edit(&mut h);
    click_label(&mut h, "移除链接");
    render(&mut h);
    assert_eq!(h.editor.edit_draft_text(), "参考 官方文档。");
    h.key(KeyZ, primary());
    assert_eq!(
        h.editor.edit_draft_text(),
        "参考 [官方文档](https://example.net/)。"
    );
    h.key(KeyZ, primary());
    assert_eq!(h.editor.edit_draft_text(), saved);
    h.key(KeyZ, primary());
    assert_eq!(h.editor.edit_draft_text(), "参考 官方文档。");
}

#[test]
fn empty_address_and_escape_leave_the_original_text_selected() {
    let mut h = HeadlessHarness::editing("读书笔记", 0);
    let node = h.app.focused();
    select_text(&mut h, "读书笔记");
    edit(&mut h);
    h.type_text("   ");
    h.key(Enter, Default::default());
    render(&mut h);
    text_rect(&h, "请输入链接地址");
    snapshot(&mut h, "hyperlink-error");
    h.key(Escape, Default::default());
    render(&mut h);
    assert_eq!(h.app.focused(), node);
    assert_eq!(h.editor.edit_draft_text(), "读书笔记");
    assert_eq!(selected(&h), "读书笔记");
}

#[test]
fn clicks_pass_original_targets_to_the_system_and_keep_page_links_local() {
    let source = "读 [文档](HTTPS://Example.ORG) 或 Note+X://Open/笔记#标题。发给 [同事](mailto:hi@example.org) 及 [自定义](app:private%2Fid) 看 [附件](<./报告 1.pdf>) 和 [[页面]]\n\n下一行";
    let mut h = HeadlessHarness::editing(source, source.len());
    let requests = Rc::new(RefCell::new(Vec::new()));
    let log = requests.clone();
    h.app.add_resource(LinkOpener(Box::new(move |url| {
        log.borrow_mut().push(url.to_string());
        Ok(())
    })));
    render(&mut h);
    snapshot(&mut h, "hyperlink-preview");
    for text in ["文档", "Note+X", "同事", "自定义", "附件", "页面"] {
        let p = point(&h, 0, source.find(text).unwrap());
        mouse_click(&mut h.app, p.x + Fixed::from_int(2), p.y);
        render(&mut h);
    }
    assert_eq!(
        requests.borrow().as_slice(),
        [
            "HTTPS://Example.ORG",
            "Note+X://Open/笔记#标题",
            "mailto:hi@example.org",
            "app:private%2Fid",
            "./报告 1.pdf"
        ]
    );
    assert!(h.wait_until(std::time::Duration::from_secs(3), |h| {
        h.state.active_page().is_some_and(|p| p.page.name == "页面")
    }));
}

#[test]
fn editing_a_partial_label_preserves_its_style_and_title() {
    let source = r#"[**阅读原文**](https://example.org "文章标题")"#;
    let mut h = HeadlessHarness::editing(source, 0);
    select_text(&mut h, "原文");
    edit(&mut h);
    h.type_text("https://example.net/a(b)");
    h.key(Enter, Default::default());
    render(&mut h);
    assert_eq!(
        h.editor.edit_draft_text(),
        r#"[**阅读原文**](<https://example.net/a(b)> "文章标题")"#
    );
    edit(&mut h);
    click_label(&mut h, "移除链接");
    render(&mut h);
    assert_eq!(h.editor.edit_draft_text(), "**阅读原文**");
}

#[test]
fn typing_an_address_fragment_keeps_the_tag_menu_closed() {
    let source = "网址 https://example.org/";
    let mut h = HeadlessHarness::editing(source, source.len());
    h.type_text("#目录");
    assert!(!h.suggest.open());
    h.type_text(" #项目");
    assert!(h.suggest.open());
    assert_eq!(h.suggest.query(), "项目");
}

#[test]
fn editing_a_bare_address_preserves_its_surrounding_text() {
    let mut h = HeadlessHarness::editing("见 https://example.org/。", 0);
    select_text(&mut h, "example");
    edit(&mut h);
    h.type_text("https://example.net/hello");
    h.key(Enter, Default::default());
    render(&mut h);
    assert_eq!(h.editor.edit_draft_text(), "见 https://example.net/hello。");
    assert_eq!(selected(&h), "https://example.net/hello");
}

#[test]
fn scrolling_moves_flips_and_pins_the_form_without_interrupting_typing() {
    let intro = "上文\n\n".repeat(4);
    let source = format!("{intro}原文\n\n{}", "下文\n\n".repeat(42));
    let mut h = HeadlessHarness::editing(&source, 0);
    select_text(&mut h, "原文");
    let line_y = |h: &HeadlessHarness| point(h, intro.lines().count(), intro.len()).y;
    let line = line_y(&h);
    edit(&mut h);
    let field = h.app.focused();
    h.type_text("https://example.org/ab");
    h.key(ArrowLeft, Default::default());
    let initial = popup(&h).unwrap();
    assert!(initial.y + initial.h < line);
    wheel(&mut h, -32);
    let moved = popup(&h).unwrap();
    assert!(moved.y < initial.y, "{initial:?} -> {moved:?}");
    assert_eq!(initial.y - moved.y, line - line_y(&h));
    let to_top = 110 - line_y(&h).to_int();
    wheel(&mut h, to_top);
    let flipped = popup(&h).unwrap();
    assert!(flipped.y > line_y(&h), "{flipped:?}");
    snapshot(&mut h, "form-flipped");
    wheel(&mut h, -220);
    let pinned = popup(&h).unwrap();
    assert!(pinned.y < flipped.y && pinned.y > Fixed::ZERO);
    snapshot(&mut h, "form-top");
    wheel(&mut h, -140);
    assert_eq!(popup(&h), Some(pinned));
    assert_eq!(h.app.focused(), field);
    h.type_text("X");
    wheel(&mut h, 900);
    assert_eq!(popup(&h), Some(initial));
    assert_eq!(h.app.focused(), field);
    h.key(Enter, Default::default());
    render(&mut h);
    assert!(
        h.editor
            .edit_draft_text()
            .contains("[原文](https://example.org/aXb)")
    );
    assert_eq!(selected(&h), "原文");
}

#[test]
fn form_pins_to_the_bottom_and_keeps_validation_visible_while_scrolling() {
    let intro = "上文\n\n".repeat(28);
    let source = format!("{intro}原文\n\n{}", "下文\n\n".repeat(12));
    let mut h = HeadlessHarness::editing(&source, intro.len());
    select_text(&mut h, "原文");
    edit(&mut h);
    let before = popup(&h).unwrap();
    wheel(&mut h, 300);
    let pinned = popup(&h).unwrap();
    assert!(pinned.y > before.y, "{before:?} -> {pinned:?}");
    h.key(Enter, Default::default());
    render(&mut h);
    let expanded = popup(&h).unwrap();
    assert!(expanded.h > pinned.h);
    assert_eq!(expanded.y + expanded.h, pinned.y + pinned.h);
    wheel(&mut h, 200);
    assert_eq!(popup(&h), Some(expanded));
    snapshot(&mut h, "form-bottom");
    h.key(Escape, Default::default());
    render(&mut h);
    assert!(popup(&h).is_none());
    assert_eq!(selected(&h), "原文");
}

#[test]
fn toolbar_round_trips_private_protocols_and_paths_with_spaces() {
    let mut h = HeadlessHarness::editing("打开原文", 0);
    select_text(&mut h, "原文");
    for (target, expected) in [
        (
            "MyApp://Open/资料?key=abc%2F12&x=2#片段",
            "打开[原文](MyApp://Open/资料?key=abc%2F12&x=2#片段)",
        ),
        (
            "mailto:team@example.org",
            "打开[原文](mailto:team@example.org)",
        ),
        ("./资料/会议 记录.md", "打开[原文](<./资料/会议 记录.md>)"),
        ("other-app:123", "打开[原文](other-app:123)"),
        ("未指定协议", "打开[原文](未指定协议)"),
    ] {
        edit(&mut h);
        h.type_text(target);
        h.key(Enter, Default::default());
        render(&mut h);
        assert_eq!(h.editor.edit_draft_text(), expected);
        assert_eq!(selected(&h), "原文");
        edit(&mut h);
        assert_eq!(h.editor.hyperlink_input().read(|s| s.to_string()), target);
        h.key(Escape, Default::default());
        render(&mut h);
    }
}

#[test]
fn replacing_a_bare_url_with_an_opaque_uri_keeps_it_clickable() {
    let mut h = HeadlessHarness::editing("见 https://example.org/。", 0);
    select_text(&mut h, "example");
    edit(&mut h);
    h.type_text("app:record/42");
    h.key(Enter, Default::default());
    render(&mut h);
    assert_eq!(h.editor.edit_draft_text(), "见 <app:record/42>。");
    assert_eq!(selected(&h), "app:record/42");
    edit(&mut h);
    assert_eq!(
        h.editor.hyperlink_input().read(|s| s.to_string()),
        "app:record/42"
    );
}
