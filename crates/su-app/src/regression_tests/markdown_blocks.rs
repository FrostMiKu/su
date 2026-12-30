use std::time::Duration;

use mirui::input::event::input::{
    KEY_RETURN, KEY_TAB, KeyModifiers, PointerButton, PointerKind, TextCommitted,
};
use mirui::prelude::*;
use mirui::surface::InputEvent;
use mirui::ui::widgets::{TextEditing, TextInput};
use su_core::model::{MarkdownBlock, today_page_name};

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
        h.state.total_journal_blocks() == 1
    }));

    let orig = h.state.journal_days()[0].blocks[0].clone();
    h.editor.begin_edit_block(orig.id, &page, &orig.content);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    send_enter(&mut h);
    assert_eq!(h.editor.editing_block_id(), Some(orig.id));
    assert!(!h.editor.has_pending_edit());
    assert_eq!(h.editor.edit_draft_text(), "- 第一项\n- ");

    send_tab(&mut h, false);
    send_text(&mut h, "子项");
    assert_eq!(h.editor.edit_draft_text(), "- 第一项\n  - 子项");

    send_enter(&mut h);
    assert_eq!(h.editor.edit_draft_text(), "- 第一项\n  - 子项\n  - ");

    send_enter(&mut h);
    assert_eq!(h.editor.editing_block_id(), Some(orig.id));
    assert_eq!(h.editor.edit_draft_text(), "- 第一项\n  - 子项\n- ");

    send_enter(&mut h);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.total_journal_blocks() == 2
                && h.editor
                    .editing_block_id()
                    .is_some_and(|id| id != orig.id)
                && h.editor.pending_focus_block().is_none()
        }),
        "exiting empty top-level list item must split into a new block"
    );

    let saved = h.state.journal_days()[0]
        .blocks
        .iter()
        .find(|b| b.id == orig.id)
        .cloned()
        .expect("original list block exists");
    assert_eq!(saved.content, "- 第一项\n  - 子项");
    assert_eq!(h.editor.edit_draft_text(), "");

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
        h.state.total_journal_blocks() == 1
    }));

    let orig = h.state.journal_days()[0].blocks[0].clone();
    h.editor.begin_edit_block(orig.id, &page, &orig.content);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    send_enter(&mut h);
    assert_eq!(h.editor.editing_block_id(), Some(orig.id));
    assert_eq!(h.editor.edit_draft_text(), "> 第一句引言\n> ");

    send_text(&mut h, "第二句引言");
    send_enter(&mut h);
    assert_eq!(h.editor.edit_draft_text(), "> 第一句引言\n> 第二句引言\n> ");

    send_enter(&mut h);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.total_journal_blocks() == 2
                && h.editor
                    .editing_block_id()
                    .is_some_and(|id| id != orig.id)
                && h.editor.pending_focus_block().is_none()
        }),
        "exiting empty blockquote line must create a new block below"
    );

    let saved = h.state.journal_days()[0]
        .blocks
        .iter()
        .find(|b| b.id == orig.id)
        .cloned()
        .expect("original blockquote block exists");
    assert_eq!(saved.content, "> 第一句引言\n> 第二句引言");
    assert!(matches!(
        saved.markdown.as_slice(),
        [MarkdownBlock::BlockQuote { .. }]
    ));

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
        h.state.total_journal_blocks() == 1
    }));

    let orig = h.state.journal_days()[0].blocks[0].clone();
    h.editor.begin_edit_block(orig.id, &page, &orig.content);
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

    assert_eq!(h.editor.editing_block_id(), Some(orig.id));
    assert_eq!(
        h.editor.edit_draft_text(),
        "```rust\nfn main() {\n  let x = 1;\n}\n```"
    );

    send_enter(&mut h);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.total_journal_blocks() == 2
                && h.editor
                    .editing_block_id()
                    .is_some_and(|id| id != orig.id)
                && h.editor.pending_focus_block().is_none()
        }),
        "Enter after closing fence must exit code block into next block"
    );

    let saved = h.state.journal_days()[0]
        .blocks
        .iter()
        .find(|b| b.id == orig.id)
        .cloned()
        .expect("saved code block exists");
    assert_eq!(saved.content, "```rust\nfn main() {\n  let x = 1;\n}\n```");
    assert!(matches!(
        saved.markdown.as_slice(),
        [MarkdownBlock::CodeBlock { lang: Some(l), .. }] if l == "rust"
    ));

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn mouse_drag_selects_text_visibly_without_focus_border() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.total_journal_blocks() > 0
    }));

    let page = today_page_name();
    let multiline = "第一行测试内容\n第二行中间文字\n第三行末尾文字";
    let orig = h.state.journal_days()[0].blocks[0].clone();
    h.editor.begin_edit_block(orig.id, &page, multiline);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");
    h.app.render().expect("render editor before drag");

    let input = h.app.focused().expect("editor focused");
    let ti = h
        .app
        .world
        .get::<TextInput>(input)
        .expect("TextInput mounted");
    assert_eq!(
        ti.focus_border_color,
        ThemedColor::from(Color::rgba(0, 0, 0, 0)),
        "inline block editor must remain borderless when focused"
    );
    let rect = h.app.rect_of(input).expect("editor rect laid out");

    // 1. Horizontal mouse drag across line 1 selects a range and paints visible highlight pixels.
    let before_fb = h.fb.borrow().clone();
    let start_x = rect.x + Fixed::from_int(14);
    let y1 = rect.y + Fixed::from_int(10);
    let end_x = rect.x + Fixed::from_int(96);

    h.app.send_input(InputEvent::PointerDown {
        kind: PointerKind::Mouse,
        id: 0,
        button: PointerButton::Primary,
        x: start_x,
        y: y1,
    });
    h.app.try_step().expect("drag pointer down");
    h.app.send_input(InputEvent::PointerMove {
        kind: PointerKind::Mouse,
        id: 0,
        x: rect.x + Fixed::from_int(40),
        y: y1,
    });
    h.app.try_step().expect("drag pointer move 1");
    h.app.send_input(InputEvent::PointerMove {
        kind: PointerKind::Mouse,
        id: 0,
        x: end_x,
        y: y1,
    });
    h.app.try_step().expect("drag pointer move 2");
    h.app.send_input(InputEvent::PointerUp {
        kind: PointerKind::Mouse,
        id: 0,
        button: PointerButton::Primary,
        x: end_x,
        y: y1,
    });
    h.app.try_step().expect("drag pointer up");
    h.app.render().expect("render horizontal selection");

    let sel = h
        .app
        .world
        .get::<TextEditing>(input)
        .expect("TextEditing mounted")
        .selection();
    assert!(
        sel.range().len() >= 3,
        "horizontal mouse drag must create a non-empty text selection, got {sel:?}"
    );

    let after_fb = h.fb.borrow();
    let changed_pixels = before_fb
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after_fb.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        changed_pixels > 200,
        "selection highlight must paint visibly even with transparent focus border, only {changed_pixels} pixels changed"
    );
    drop(after_fb);

    // 2. Vertical mouse drag from line 1 down to line 3 selects across lines instead of scrolling.
    let y3 = rect.y + Fixed::from_int(52);
    let drag_x = rect.x + Fixed::from_int(30);
    h.app.send_input(InputEvent::PointerDown {
        kind: PointerKind::Mouse,
        id: 0,
        button: PointerButton::Primary,
        x: drag_x,
        y: y1,
    });
    h.app.try_step().expect("vertical drag down");
    h.app.send_input(InputEvent::PointerMove {
        kind: PointerKind::Mouse,
        id: 0,
        x: drag_x,
        y: rect.y + Fixed::from_int(30),
    });
    h.app.try_step().expect("vertical drag move mid");
    h.app.send_input(InputEvent::PointerMove {
        kind: PointerKind::Mouse,
        id: 0,
        x: drag_x,
        y: y3,
    });
    h.app.try_step().expect("vertical drag move end");
    h.app.send_input(InputEvent::PointerUp {
        kind: PointerKind::Mouse,
        id: 0,
        button: PointerButton::Primary,
        x: drag_x,
        y: y3,
    });
    h.app.try_step().expect("vertical drag up");

    let vsel = h
        .app
        .world
        .get::<TextEditing>(input)
        .expect("TextEditing mounted")
        .selection();
    let selected_slice = &multiline[vsel.range()];
    assert!(
        selected_slice.contains('\n'),
        "vertical mouse drag must select across multiple lines, got {selected_slice:?} ({vsel:?})"
    );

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
            h.state.total_journal_blocks() == 1
        }));
        if open_detail {
            h.open_detail(&page);
        }
        h.app.try_step().expect("layout view");
        h.app.render().expect("render view");

        let blk = h.state.journal_days()[0].blocks[0].clone();
        // When open_detail == true, NavigationStack keeps the Journal page mounted underneath;
        // take the last mounted (topmost visible) matching node.
        let para_x = h
            .app
            .world
            .query::<crate::views::rich_text::RichParagraph>()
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
            .filter(|(_, d)| d.payload == blk.id as u64)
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
            Some(blk.id),
            "clicking overhanging grip handle must open block menu (open_detail={open_detail}, grip={grip_rect:?})"
        );

        let tmp_dir = h.tmp_dir.clone();
        drop(h);
        let _ = std::fs::remove_dir_all(tmp_dir);
    }
}

#[test]
fn trailing_node_creates_single_block_hides_while_empty_and_cleans_up_on_blur() {
    let mut h = HeadlessHarness::new(false);
    let page = today_page_name();
    h.create_block(&page, "已有段落");
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.total_journal_blocks() == 1
    }));
    h.open_detail(&page);
    h.app.try_step().expect("layout detail page");
    h.app.render().expect("render detail page");

    let first = h.state.active_page().unwrap().blocks[0].clone();
    assert_eq!(
        crate::widgets::block_editor::trailing_node_slot(
            &h.state.active_page().unwrap().blocks,
            &h.editor,
        )
        .map(|s| s.after_block_id),
        Some(Some(first.id)),
        "non-empty page must expose virtual TrailingNode after its last block"
    );

    // Rapid double-click on TrailingNode must create only ONE empty trailing block.
    crate::bridge::activate_trailing_node(
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        page.clone(),
        Some(first.id),
    );
    crate::bridge::activate_trailing_node(
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        page.clone(),
        Some(first.id),
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state
                .active_page()
                .is_some_and(|p| p.blocks.len() == 2)
                && h.editor.editing_block_id().is_some()
                && h.editor.pending_focus_block().is_none()
        }),
        "activating TrailingNode must create and focus a single empty trailing block"
    );
    let trailing_id = h.editor.editing_block_id().unwrap();
    assert_ne!(trailing_id, first.id);

    // While the trailing block is empty, no second virtual TrailingNode is shown.
    assert!(
        crate::widgets::block_editor::trailing_node_slot(
            &h.state.active_page().unwrap().blocks,
            &h.editor,
        )
        .is_none(),
        "virtual TrailingNode must hide while the last block is already an empty active block"
    );

    // Calling activate_trailing_node again while editing the empty trailing block is a no-op.
    crate::bridge::activate_trailing_node(
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        page.clone(),
        Some(trailing_id),
    );
    h.app.try_step().expect("noop on empty trailing block");
    assert_eq!(h.state.active_page().unwrap().blocks.len(), 2);
    assert_eq!(h.editor.editing_block_id(), Some(trailing_id));

    // Blurring (clicking outside / exiting) the empty trailing block deletes it automatically
    // and restores the virtual TrailingNode.
    crate::bridge::flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state
                .active_page()
                .is_some_and(|p| p.blocks.len() == 1)
                && h.editor.editing_block_id().is_none()
        }),
        "leaving an empty trailing block must delete it automatically"
    );
    assert_eq!(
        crate::widgets::block_editor::trailing_node_slot(
            &h.state.active_page().unwrap().blocks,
            &h.editor,
        )
        .map(|s| s.after_block_id),
        Some(Some(first.id)),
        "virtual TrailingNode must return after empty trailing block cleanup"
    );

    // Typing into a newly activated trailing block makes it non-empty and re-exposes TrailingNode.
    crate::bridge::activate_trailing_node(
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        page.clone(),
        Some(first.id),
    );
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state
            .active_page()
            .is_some_and(|p| p.blocks.len() == 2)
            && h.editor.editing_block_id().is_some()
            && h.editor.pending_focus_block().is_none()
    }));
    let second_id = h.editor.editing_block_id().unwrap();
    send_text(&mut h, "正式正文");
    assert_eq!(
        crate::widgets::block_editor::trailing_node_slot(
            &h.state.active_page().unwrap().blocks,
            &h.editor,
        )
        .map(|s| s.after_block_id),
        Some(Some(second_id)),
        "typing non-empty text into the trailing block must re-expose TrailingNode below it"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn unedited_empty_block_keeps_clickable_height_and_focuses_on_click() {
    let mut h = HeadlessHarness::new(false);
    let page = today_page_name();
    h.create_block(&page, "前块");
    h.create_block(&page, "");
    h.create_block(&page, "后块");
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.total_journal_blocks() == 3
    }));
    h.app.try_step().expect("layout blocks");
    h.app.render().expect("render blocks");

    let blocks = h.state.journal_days()[0].blocks.clone();
    let p0 = h
        .app
        .world
        .query::<crate::views::rich_text::RichParagraph>()
        .iter()
        .filter_map(|(ent, _)| h.app.rect_of(ent))
        .min_by_key(|r| r.y.to_bits())
        .expect("first paragraph rect");
    let p2 = h
        .app
        .world
        .query::<crate::views::rich_text::RichParagraph>()
        .iter()
        .filter_map(|(ent, _)| h.app.rect_of(ent))
        .max_by_key(|r| r.y.to_bits())
        .expect("third paragraph rect");

    // Empty middle block keeps visible height between first and third blocks.
    assert!(
        p2.y - (p0.y + p0.h) >= Fixed::from_int(22),
        "empty block in reading view must retain clickable height: p0={p0:?}, p2={p2:?}"
    );

    // Clicking the empty middle block enters inline edit mode on it.
    let mid_y = (p0.y + p0.h + p2.y) / 2;
    super::mouse_click(&mut h.app, p0.x + Fixed::from_int(20), mid_y);
    h.app.try_step().expect("focus clicked empty block");
    assert_eq!(h.editor.editing_block_id(), Some(blocks[1].id));

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

#[test]
fn trailing_node_keeps_below_sections_stationary_and_transparent_on_hover() {
    let mut h = HeadlessHarness::new(false);
    let page = today_page_name();
    h.bus
        .send(su_core::model::CoreCmd::LoadJournalStream { limit_days: 7 });
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        !h.state.journal_days().is_empty()
    }));
    h.app.try_step().expect("layout empty journal page");
    let empty_page_has_continue_hint = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .any(|(_, t)| t.resolve(None).as_ref() == "继续写作…");
    let empty_page_has_old_hint = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .any(|(_, t)| t.resolve(None).contains("点击此处开始写作"));
    assert!(
        empty_page_has_continue_hint && !empty_page_has_old_hint,
        "empty page must use unified 继续写作… placeholder"
    );

    h.create_block(&page, "正文第一段");
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.total_journal_blocks() == 1
    }));
    h.open_detail(&page);
    h.app.try_step().expect("layout detail page without backlinks");
    h.app.render().expect("render detail page without backlinks");

    // Backlinks section is hidden when the page has zero backlinks.
    let has_visible_backlinks_heading = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .filter(|(_, t)| t.resolve(None).starts_with("反向链接"))
        .any(|(ent, _)| {
            h.app
                .rect_of(ent)
                .is_some_and(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        });
    assert!(
        !has_visible_backlinks_heading,
        "backlinks section must stay hidden when a page has no backlinks"
    );

    // Add a backlink from another page so the Backlinks section renders below TrailingNode.
    h.create_block("引用来源页", &format!("关联到 [[{page}]]"));
    h.bus.send(su_core::model::CoreCmd::LoadPage {
        page_name: page.clone(),
    });
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state
            .active_page()
            .is_some_and(|d| d.page.name == page && !d.backlinks.is_empty())
    }));
    h.app.advance_ms(1000);
    h.app.try_step().expect("layout detail page with backlinks");
    h.app.render().expect("render detail page with backlinks");

    let find_backlinks_y = |h: &HeadlessHarness| -> Fixed {
        h.app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .filter(|(_, t)| t.resolve(None).starts_with("反向链接"))
            .filter_map(|(ent, _)| {
                h.app
                    .rect_of(ent)
                    .filter(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO)
                    .map(|r| r.y)
            })
            .last()
            .expect("backlinks heading rendered")
    };

    let backlinks_y_before = find_backlinks_y(&h);
    let para_rect = h
        .app
        .world
        .query::<crate::views::rich_text::RichParagraph>()
        .iter()
        .filter_map(|(ent, _)| {
            h.app
                .rect_of(ent)
                .filter(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO && r.y < backlinks_y_before)
        })
        .last()
        .expect("own block paragraph rendered above trailing node");
    let trailing_line_x = para_rect.x + Fixed::from_int(40);
    let trailing_line_y = para_rect.y + para_rect.h + Fixed::from_int(14);

    // 1. Non-empty page renders a compact single-line virtual trailing row (no oversized blank region).
    let trailing_gap = backlinks_y_before - (para_rect.y + para_rect.h);
    assert!(
        trailing_gap < Fixed::from_int(96),
        "trailing node must stay a single virtual line instead of adding a large blank area (gap={trailing_gap:?})"
    );
    let has_continue_hint = h
        .app
        .world
        .query::<mirui::ui::widgets::Text>()
        .iter()
        .any(|(_, t)| t.resolve(None).as_ref() == "继续写作…");
    assert!(
        has_continue_hint,
        "non-empty page must show muted continuation hint on the trailing line"
    );

    // 2. Hovering the trailing line stays visually transparent.
    let fb_before_hover = h.fb.borrow().clone();
    h.app.send_input(InputEvent::PointerMove {
        kind: PointerKind::Mouse,
        id: 0,
        x: trailing_line_x,
        y: trailing_line_y,
    });
    h.app.try_step().expect("hover trailing line");
    h.app.render().expect("render hovered trailing line");
    assert_eq!(
        *h.fb.borrow(),
        fb_before_hover,
        "hovering trailing line must remain visually transparent"
    );

    // 3. Clicking the virtual trailing line focuses the trailing block without jumping Backlinks.
    super::mouse_click(&mut h.app, trailing_line_x, trailing_line_y);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.active_page().is_some_and(|p| p.blocks.len() == 2)
                && h.editor.editing_block_id().is_some()
                && h.editor.pending_focus_block().is_none()
        }),
        "clicking trailing line must create and focus the trailing block"
    );
    h.app.try_step().expect("layout active trailing block");
    let focused_input = h.app.focused().expect("active trailing editor focused");
    let placeholder = h
        .app
        .world
        .get::<mirui::ui::widgets::Placeholder>(focused_input)
        .expect("focused trailing editor has placeholder");
    assert_eq!(
        placeholder.0.as_ref(),
        "继续写作…",
        "clicking 继续写作… must keep the exact same placeholder while editing"
    );
    let backlinks_y_editing = find_backlinks_y(&h);
    let delta = (backlinks_y_editing - backlinks_y_before).abs();
    assert!(
        delta <= Fixed::from_int(4),
        "activating TrailingNode must keep Backlinks stationary (before={backlinks_y_before:?}, editing={backlinks_y_editing:?})"
    );

    // 4. Blurring the empty trailing block deletes it and restores exact original layout.
    crate::bridge::flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.active_page().is_some_and(|p| p.blocks.len() == 1)
            && h.editor.editing_block_id().is_none()
    }));
    h.app.try_step().expect("layout after empty cleanup");
    let backlinks_y_after = find_backlinks_y(&h);
    assert_eq!(
        backlinks_y_after, backlinks_y_before,
        "leaving an empty trailing block must restore the exact original Backlinks position"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}
