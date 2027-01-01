mod hyperlinks;
mod shortcuts;

use super::{HeadlessHarness, PageEditor, click_tool, mouse_click, snapshot};
use PhysicalKey::*;
use mirui::input::event::input::{KeyModifiers, PointerButton, PointerKind};
use mirui::prelude::*;
use mirui::surface::InputEvent;
use mirui::ui::widgets::{EditorCursor, popover::Popover};

fn render(h: &mut HeadlessHarness) {
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
    assert!(h.app.last_text_layout_failure().is_none());
}

fn primary() -> KeyModifiers {
    KeyModifiers {
        meta: true,
        ..Default::default()
    }
}

fn popup(h: &HeadlessHarness) -> Option<Rect> {
    h.app
        .world
        .query::<Popover>()
        .iter()
        .find_map(|(node, _)| h.app.rect_of(node))
}

fn select(h: &mut HeadlessHarness, anchor: usize, cursor: usize) {
    h.editor
        .active()
        .unwrap()
        .borrow_mut()
        .select(EditorCursor::new(anchor, cursor));
    render(h);
}

fn selected(h: &HeadlessHarness) -> String {
    h.editor.active().unwrap().borrow().selected()
}

fn point(h: &HeadlessHarness, line: usize, pos: usize) -> Point {
    let layout = h
        .app
        .world
        .get::<PageEditor>(h.editor.focused_editor_entity().unwrap())
        .unwrap()
        .layout
        .borrow();
    let caret = layout.position(line, pos);
    Point::new(
        layout.origin.x + caret.x,
        layout.origin.y + caret.y + caret.h / 2,
    )
}

#[test]
fn drag_shows_toolbar_on_release_and_toggles_bold_with_focus_and_selection_intact() {
    let before = "我想再读一遍";
    let text = "山中来信";
    let source = format!("{before}{text}。");
    let mut h = HeadlessHarness::editing(&source, 0);
    let focus = h.app.focused();
    render(&mut h);
    let a = point(&h, 0, before.len());
    let b = point(&h, 0, before.len() + text.len());
    h.begin_drag(b, a);
    render(&mut h);
    assert_eq!(selected(&h), text);
    assert!(popup(&h).is_none());
    h.app.send_input(InputEvent::PointerUp {
        x: a.x,
        y: a.y,
        button: PointerButton::Primary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    render(&mut h);
    snapshot(&mut h, "selection");
    let bar = popup(&h).unwrap();
    assert!(bar.y + bar.h < a.y, "{bar:?} covers {a:?}");
    assert!((bar.x + bar.w / 2 - (a.x + b.x) / 2).abs() <= Fixed::ONE);
    click_tool(&mut h, "加粗");
    render(&mut h);
    snapshot(&mut h, "selection-active");
    assert_eq!(h.editor.edit_draft_text(), format!("{before}**{text}**。"));
    assert_eq!(h.app.focused(), focus);
    assert_eq!(selected(&h), text);
    assert_eq!(h.editor.cursor_byte(), before.len() + 2);
    click_tool(&mut h, "加粗");
    render(&mut h);
    assert_eq!(h.editor.edit_draft_text(), source);
    h.key(KeyZ, primary());
    assert_eq!(h.editor.edit_draft_text(), format!("{before}**{text}**。"));
    assert_eq!(selected(&h), text);
    h.key(
        KeyZ,
        KeyModifiers {
            shift: true,
            ..primary()
        },
    );
    assert_eq!(h.editor.edit_draft_text(), source);
}

#[test]
fn keyboard_selection_escape_and_click_away_preserve_typing() {
    let mut h = HeadlessHarness::editing("日程安排", 0);
    let focus = h.app.focused();
    let shift = KeyModifiers {
        shift: true,
        ..Default::default()
    };
    h.key(ArrowRight, shift);
    render(&mut h);
    assert!(popup(&h).is_some());
    h.key(Escape, Default::default());
    render(&mut h);
    assert!(popup(&h).is_none());
    assert_eq!(h.app.focused(), focus);
    assert_eq!(selected(&h), "日");
    h.key(ArrowRight, shift);
    render(&mut h);
    assert!(popup(&h).is_some());
    let end = point(&h, 0, "日程安排".len());
    mouse_click(&mut h.app, end.x, end.y);
    render(&mut h);
    assert!(popup(&h).is_none());
    h.type_text("好");
    assert_eq!(h.editor.edit_draft_text(), "日程安排好");
}

#[test]
fn formats_compose_and_can_be_removed_independently_with_shortcuts() {
    let mut h = HeadlessHarness::editing("计划", 0);
    h.key(KeyA, primary());
    render(&mut h);
    h.key(KeyB, primary());
    h.key(KeyI, primary());
    assert_eq!(h.editor.edit_draft_text(), "***计划***");
    h.prefs.set_dark_mode(true);
    render(&mut h);
    snapshot(&mut h, "selection-dark");
    click_tool(&mut h, "加粗");
    assert_eq!(h.editor.edit_draft_text(), "*计划*");
    h.key(
        KeyX,
        KeyModifiers {
            shift: true,
            control: true,
            ..Default::default()
        },
    );
    assert_eq!(h.editor.edit_draft_text(), "~~*计划*~~");
    h.key(KeyI, primary());
    assert_eq!(h.editor.edit_draft_text(), "~~计划~~");
    assert_eq!(selected(&h), "计划");
}

#[test]
fn multi_block_formatting_keeps_containers_and_undoes_as_one_edit() {
    let source = "## 标题\n\n- [ ] 计划\n- 出发\n\n> 引用\n\n```\n代码\n```";
    let mut h = HeadlessHarness::editing(source, 0);
    h.key(KeyA, primary());
    render(&mut h);
    click_tool(&mut h, "加粗");
    assert_eq!(
        h.editor.edit_draft_text(),
        "## **标题**\n\n- [ ] **计划**\n- **出发**\n\n> **引用**\n\n```\n代码\n```"
    );
    h.key(KeyZ, primary());
    assert_eq!(h.editor.edit_draft_text(), source);
    assert_eq!(selected(&h), source);
}

#[test]
fn links_tags_and_inline_code_toggle_without_triggering_completion() {
    for (action, result) in [
        ("页面双链", " [[阅读]] "),
        ("标签", " #阅读 "),
        ("行内代码", " `阅读` "),
        ("斜体", " *阅读* "),
        ("删除线", " ~~阅读~~ "),
    ] {
        let mut h = HeadlessHarness::editing(" 阅读 ", 0);
        h.key(KeyA, primary());
        render(&mut h);
        click_tool(&mut h, action);
        render(&mut h);
        assert!(!h.suggest.open());
        assert_eq!(h.editor.edit_draft_text(), result);
        assert_eq!(selected(&h), "阅读");
        click_tool(&mut h, action);
        assert_eq!(h.editor.edit_draft_text(), " 阅读 ");
    }
}

#[test]
fn selection_inside_code_copies_only_the_selected_text() {
    let source = "```rust\nlet value = 1;\n```";
    let mut h = HeadlessHarness::editing(source, 0);
    let start = source.find("value").unwrap();
    select(&mut h, start, start + 5);
    h.key_with_text(KeyB, primary(), "b");
    assert_eq!(h.editor.edit_draft_text(), source);
    click_tool(&mut h, "复制");
    render(&mut h);
    assert_eq!(
        h.app
            .backend
            .clipboard
            .as_ref()
            .unwrap()
            .plain_text()
            .unwrap(),
        "value"
    );
    assert_eq!(selected(&h), "value");
    assert!(popup(&h).is_none());
}

#[test]
fn formatted_reference_retains_the_page_name_and_unlinking_keeps_the_label() {
    let mut h = HeadlessHarness::editing("周末计划", 0);
    h.key(KeyA, primary());
    h.key(KeyB, primary());
    render(&mut h);
    click_tool(&mut h, "页面双链");
    assert_eq!(h.editor.edit_draft_text(), "**[[周末计划]]**");
    assert_eq!(selected(&h), "周末计划");
    render(&mut h);
    click_tool(&mut h, "加粗");
    assert_eq!(h.editor.edit_draft_text(), "[[周末计划]]");
    render(&mut h);
    click_tool(&mut h, "页面双链");
    assert_eq!(h.editor.edit_draft_text(), "周末计划");

    let mut h = HeadlessHarness::editing("看 [[项目/产品发布|发布计划]]", 0);
    let at = "看 [[项目/产品发布|".len();
    select(&mut h, at, at + "发布计划".len());
    click_tool(&mut h, "页面双链");
    assert_eq!(h.editor.edit_draft_text(), "看 发布计划");
    assert_eq!(selected(&h), "发布计划");
}

#[test]
fn inline_code_uses_matching_fences_and_preserves_embedded_backticks() {
    let mut h = HeadlessHarness::editing("a`b", 0);
    h.key(KeyA, primary());
    h.key(KeyE, primary());
    assert_eq!(h.editor.edit_draft_text(), "``a`b``");
    assert_eq!(selected(&h), "a`b");
    h.key(KeyE, primary());
    assert_eq!(h.editor.edit_draft_text(), "a`b");
}

#[test]
fn formatting_a_table_handles_each_cell_and_preserves_the_header_separator() {
    let source = "| 名称 | 日期 |\n| --- | --- |\n| 阅读 | 周末 |";
    let mut h = HeadlessHarness::editing(source, 0);
    h.key(KeyA, primary());
    h.key(KeyI, primary());
    assert_eq!(
        h.editor.edit_draft_text(),
        "| *名称* | *日期* |\n| --- | --- |\n| *阅读* | *周末* |"
    );
    h.key(KeyI, primary());
    assert_eq!(h.editor.edit_draft_text(), source);
}

#[test]
fn selecting_part_of_a_reference_preserves_the_target_and_offers_copy() {
    let source = "去 [[图书馆]] 还书";
    let mut h = HeadlessHarness::editing(source, 0);
    let at = source.find('书').unwrap();
    select(&mut h, at, at + '书'.len_utf8());
    h.key(KeyB, primary());
    assert_eq!(h.editor.edit_draft_text(), source);
    click_tool(&mut h, "复制");
    render(&mut h);
    assert_eq!(
        h.app
            .backend
            .clipboard
            .as_ref()
            .unwrap()
            .plain_text()
            .unwrap(),
        "书"
    );
}

fn wheel(h: &mut HeadlessHarness, dy: i32) {
    h.app.send_input(InputEvent::Wheel {
        x: Fixed::from_int(680),
        y: Fixed::from_int(275),
        dx: Fixed::ZERO,
        dy: Fixed::from_int(dy),
    });
    render(h);
}

#[test]
fn selection_toolbar_tracks_scrolling_flips_and_hides_outside_the_document_viewport() {
    let mut h = HeadlessHarness::editing(&"一段可供划选的文字\n\n".repeat(42), 0);
    select(&mut h, 0, "一段可供划选的文字".len());
    let top = point(&h, 0, 0);
    let before = popup(&h).unwrap();
    assert!(before.y + before.h < top.y);
    wheel(&mut h, -65);
    snapshot(&mut h, "selection-flipped");
    let after = point(&h, 0, 0);
    let bar = popup(&h).unwrap();
    assert!(
        after.y < top.y && bar.y > after.y,
        "{top:?} {after:?} {bar:?}"
    );
    wheel(&mut h, -220);
    assert!(popup(&h).is_none());
    wheel(&mut h, 400);
    assert_eq!(popup(&h), Some(before));
    click_tool(&mut h, "加粗");
    assert!(
        h.editor
            .edit_draft_text()
            .starts_with("**一段可供划选的文字**")
    );
}

#[test]
fn chinese_preedit_replaces_the_selection_without_leaving_a_toolbar() {
    let mut h = super::block_boundaries::editing_with_input_method("甲乙", 0);
    select(&mut h, 0, "甲".len());
    assert!(popup(&h).is_some());
    h.key(KeyN, Default::default());
    render(&mut h);
    assert!(popup(&h).is_none());
    h.key(Enter, Default::default());
    render(&mut h);
    assert_eq!(h.editor.edit_draft_text(), "你乙");
    assert!(popup(&h).is_none());
}

#[test]
fn removing_a_style_from_one_word_keeps_both_neighbours_styled() {
    let source = "看 **山川 河流 湖泊**";
    let mut h = HeadlessHarness::editing(source, 0);
    let start = source.find("河流").unwrap();
    select(&mut h, start, start + "河流".len());
    click_tool(&mut h, "加粗");
    assert_eq!(h.editor.edit_draft_text(), "看 **山川** 河流 **湖泊**");
    assert_eq!(selected(&h), "河流");
    h.key(KeyZ, primary());
    assert_eq!(h.editor.edit_draft_text(), source);
    assert_eq!(selected(&h), "河流");
}

#[test]
fn formatting_in_a_backlink_persists_on_the_source_page() {
    let mut h = HeadlessHarness::new(false);
    let source = "阅读记录";
    let target = "书单";
    h.create_block(source, "推荐 [[书单]]");
    h.open_detail(target);
    h.focus_page(source, 0);
    select(&mut h, 0, "推荐".len());
    click_tool(&mut h, "斜体");
    h.open_detail(source);
    let page = h.state.active_page().unwrap();
    assert_eq!(
        su_core::parser::page_source(&page.blocks),
        "*推荐* [[书单]]"
    );
    render(&mut h);
    assert!(popup(&h).is_none());
}
