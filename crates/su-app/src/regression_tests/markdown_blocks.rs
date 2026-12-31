use std::time::Duration;

use mirui::input::event::input::{KEY_RETURN, KEY_TAB, KeyModifiers, TextCommitted};
use mirui::prelude::*;
use mirui::surface::InputEvent;
use su_core::model::today_page_name;
use su_core::parser::MarkdownDocument;

use super::HeadlessHarness;

fn send_enter(h: &mut HeadlessHarness) {
    h.app.send_input(InputEvent::Key {
        code: KEY_RETURN,
        physical: Some(PhysicalKey::Enter),
        pressed: true,
        modifiers: None,
        repeat: Some(false),
    });
    h.app.try_step().expect("step enter");
}

fn send_tab(h: &mut HeadlessHarness, shift: bool) {
    h.app.send_input(InputEvent::Key {
        code: KEY_TAB,
        physical: Some(PhysicalKey::Tab),
        pressed: true,
        modifiers: shift.then_some(KeyModifiers {
            shift: true,
            ..Default::default()
        }),
        repeat: Some(false),
    });
    h.app.try_step().expect("step tab");
}

fn send_text(h: &mut HeadlessHarness, text: &'static str) {
    h.app.send_input(TextCommitted::new(text).into());
    h.app.try_step().expect("step text");
}

#[test]
fn list_enter_and_tab_stay_in_block_and_double_enter_exits_to_new_block() {
    let mut h = HeadlessHarness::new(false);
    let page = today_page_name();
    h.create_block(&page, "- 第一项");
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.has_journal_content()
    }));

    let orig = h.state.journal_days()[0].blocks[0].clone();
    let node = h.focus_page(&page, orig.content.len());
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    send_enter(&mut h);
    assert_eq!(h.app.focused(), Some(node));

    assert_eq!(h.editor.edit_draft_text(), "- 第一项\n- ");

    send_tab(&mut h, false);
    send_text(&mut h, "子项");
    assert_eq!(h.editor.edit_draft_text(), "- 第一项\n  - 子项");

    send_enter(&mut h);
    assert_eq!(h.editor.edit_draft_text(), "- 第一项\n  - 子项\n  - ");

    send_enter(&mut h);
    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(h.editor.edit_draft_text(), "- 第一项\n  - 子项\n- ");

    send_enter(&mut h);
    assert!(h.editor.edit_draft_text().ends_with("\n\n"));
    assert_eq!(h.app.focused(), Some(node));
    send_text(&mut h, "下一段");
    h.app.advance_ms(500);
    let expected = h.editor.edit_draft_text();
    assert!(h.wait_until(Duration::from_secs(5), |h| h.today_source() == expected));

    let saved = h.state.journal_days()[0]
        .blocks
        .iter()
        .find(|b| b.id == orig.id)
        .cloned()
        .expect("original list block exists");
    assert_eq!(saved.content, "- 第一项\n  - 子项");
    assert!(h.editor.edit_draft_text().ends_with("下一段"));

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn blockquote_enter_continues_in_block_and_double_enter_exits() {
    let mut h = HeadlessHarness::new(false);
    let page = today_page_name();
    h.create_block(&page, "> 第一句引言");
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.has_journal_content()
    }));

    let orig = h.state.journal_days()[0].blocks[0].clone();
    let node = h.focus_page(&page, orig.content.len());
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    send_enter(&mut h);
    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(h.editor.edit_draft_text(), "> 第一句引言\n> ");

    send_text(&mut h, "第二句引言");
    send_enter(&mut h);
    assert_eq!(h.editor.edit_draft_text(), "> 第一句引言\n> 第二句引言\n> ");

    send_enter(&mut h);
    assert!(h.editor.edit_draft_text().ends_with("\n\n"));
    assert_eq!(h.app.focused(), Some(node));
    send_text(&mut h, "下一段");
    h.app.advance_ms(500);
    let expected = h.editor.edit_draft_text();
    assert!(h.wait_until(Duration::from_secs(5), |h| h.today_source() == expected));

    let saved = h.state.journal_days()[0]
        .blocks
        .iter()
        .find(|b| b.id == orig.id)
        .cloned()
        .expect("original blockquote block exists");
    assert_eq!(saved.content, "> 第一句引言\n> 第二句引言");
    assert_eq!(MarkdownDocument::parse(&saved.content).lines[1].quote, 1);

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn fenced_code_block_keeps_enter_inside_until_closing_fence() {
    let mut h = HeadlessHarness::new(false);
    let page = today_page_name();
    h.create_block(&page, "```rust");
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.has_journal_content()
    }));

    let orig = h.state.journal_days()[0].blocks[0].clone();
    let node = h.focus_page(&page, orig.content.len());
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    send_enter(&mut h);
    send_text(&mut h, "fn main() {");
    send_enter(&mut h);
    send_tab(&mut h, false);
    send_text(&mut h, "let x = 1;");
    send_enter(&mut h);
    send_tab(&mut h, true);
    send_text(&mut h, "}");
    send_enter(&mut h);
    send_text(&mut h, "```");

    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(
        h.editor.edit_draft_text(),
        "```rust\nfn main() {\n  let x = 1;\n}\n```"
    );

    send_enter(&mut h);
    assert!(h.editor.edit_draft_text().ends_with("\n\n"));
    assert_eq!(h.app.focused(), Some(node));
    send_text(&mut h, "下一段");
    h.app.advance_ms(500);
    let expected = h.editor.edit_draft_text();
    assert!(h.wait_until(Duration::from_secs(5), |h| h.today_source() == expected));

    let saved = h.state.journal_days()[0]
        .blocks
        .iter()
        .find(|b| b.id == orig.id)
        .cloned()
        .expect("saved code block exists");
    assert_eq!(saved.content, "```rust\nfn main() {\n  let x = 1;\n}\n```");
    assert!(MarkdownDocument::parse(&saved.content).lines[1].code);

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn grip_handle_overhangs_left_and_blocks_align_flush_with_page_header() {
    for open_detail in [false, true] {
        let mut h = HeadlessHarness::new(false);
        let page = today_page_name();
        h.create_block(&page, "左对齐验证正文");
        assert!(h.wait_until(Duration::from_secs(5), |h| {
            h.state.has_journal_content()
        }));
        if open_detail {
            h.open_detail(&page);
        }
        h.app.try_step().expect("layout view");
        h.app.render().expect("render view");

        for _ in 0..3 {
            h.app.try_step().unwrap();
        }
        // When open_detail == true, NavigationStack keeps the Journal page mounted underneath;
        // take the last mounted (topmost visible) matching node.
        let para_x = h
            .app
            .world
            .query::<crate::widgets::block_editor::PageEditor>()
            .iter()
            .filter_map(|(ent, _)| h.app.rect_of(ent).map(|r| r.x))
            .last()
            .expect("rendered block paragraph");

        let header_divider_x = h
            .app
            .world
            .query::<mirui::ui::widgets::Divider>()
            .iter()
            .filter_map(|(ent, _)| h.app.rect_of(ent))
            .filter(|r| r.w > Fixed::from_int(300))
            .map(|r| r.x)
            .last()
            .expect("header divider rect");

        assert_eq!(
            para_x, header_divider_x,
            "block prose must align flush with page header (open_detail={open_detail})"
        );

        let grip_rect = h
            .app
            .world
            .query::<Draggable>()
            .iter()
            .filter(|(_, d)| d.payload == 0)
            .filter_map(|(ent, _)| h.app.rect_of(ent))
            .last()
            .expect("block grip handle rect");
        assert!(
            grip_rect.x + grip_rect.w <= para_x,
            "grip handle must overhang completely to the left of prose (open_detail={open_detail}): grip={grip_rect:?}, para_x={para_x:?}"
        );

        let grip_cx = grip_rect.x + grip_rect.w / 2;
        let grip_cy = grip_rect.y + grip_rect.h / 2;
        super::mouse_click(&mut h.app, grip_cx, grip_cy);
        h.app.try_step().expect("open block menu");
        assert_eq!(
            h.editor.block_menu_target().map(|(id, _)| id),
            Some(0),
            "clicking overhanging grip handle must open block menu (open_detail={open_detail}, grip={grip_rect:?})"
        );

        h.app.render().unwrap();
        let action = h
            .app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .filter(|(_, text)| text.resolve(None).as_ref() == "在下方插入块")
            .filter_map(|(node, _)| h.app.rect_of(node))
            .last()
            .expect("insert action");
        super::mouse_click(&mut h.app, action.x + action.w / 2, action.y + action.h / 2);
        h.type_text("插入的段落");
        assert_eq!(h.editor.edit_draft_text(), "左对齐验证正文\n\n插入的段落");

        let tmp_dir = h.tmp_dir.clone();
        drop(h);
        let _ = std::fs::remove_dir_all(tmp_dir);
    }
}
