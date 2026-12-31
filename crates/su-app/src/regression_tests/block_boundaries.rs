use super::{HeadlessHarness, PageEditor, mouse_click};
use PhysicalKey::*;
use mirui::input::event::input::KeyModifiers;
use mirui::prelude::*;
use mirui::surface::InputEvent;
use mirui::ui::clipboard::{ClipboardData, ClipboardInput};
use mirui::ui::widgets::EditorCursor;

fn primary() -> KeyModifiers {
    KeyModifiers {
        meta: true,
        ..Default::default()
    }
}
fn shift() -> KeyModifiers {
    KeyModifiers {
        shift: true,
        ..Default::default()
    }
}

fn visible(h: &HeadlessHarness) -> Vec<String> {
    let node = h.app.focused().unwrap();
    let page = h.app.world.get::<PageEditor>(node).unwrap();
    page.layout
        .borrow()
        .rows
        .iter()
        .filter(|row| !row.placeholder)
        .map(|row| {
            row.cells
                .iter()
                .map(|c| c.layout.visible_text.clone())
                .collect::<Vec<_>>()
                .join("|")
        })
        .collect()
}

#[test]
fn only_current_logical_line_shows_markup_even_within_a_paragraph() {
    let mut h = HeadlessHarness::editing("**第一行**\n*第二行*\n\n> 引用", 0);
    assert_eq!(visible(&h), ["**第一行**", "第二行", "", "引用"]);
    h.key(ArrowDown, Default::default());
    assert_eq!(visible(&h), ["第一行", "*第二行*", "", "引用"]);
    h.key(ArrowDown, primary());
    assert_eq!(visible(&h), ["第一行", "第二行", "", "> 引用"]);
    h.key(ArrowUp, primary());
    assert_eq!(h.editor.cursor_byte(), 0);
}

fn click_line(h: &mut HeadlessHarness, node: Entity, index: usize) {
    h.app.render().unwrap();
    let point = {
        let layout = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        let row = &layout.rows[index];
        Point::new(
            layout.origin.x + Fixed::from_int(60),
            layout.origin.y + row.y + row.height / 2,
        )
    };
    mouse_click(&mut h.app, point.x, point.y);
}

#[test]
fn clicking_the_separator_between_paragraphs_preserves_focus_and_selection() {
    let mut h = HeadlessHarness::editing("甲乙\n\n丙", 0);
    let node = h.app.focused().unwrap();
    let doc = h.editor.active().unwrap();
    h.key(ArrowRight, shift());
    click_line(&mut h, node, 1);
    assert_eq!(doc.borrow().selected(), "甲");
    assert_eq!(h.app.focused(), Some(node));
    assert!(!doc.borrow().dirty());
    h.key(Escape, Default::default());
    click_line(&mut h, node, 1);
    assert_eq!(h.app.focused(), None);
    assert_eq!(doc.borrow().text(), "甲乙\n\n丙");
    click_line(&mut h, node, 2);
    h.type_text("丁");
    assert_eq!(doc.borrow().text(), "甲乙\n\n丙丁");
}

#[test]
fn blank_lines_inside_code_and_explicitly_inserted_paragraphs_remain_clickable() {
    let mut h = HeadlessHarness::editing("~~~\n甲\n\n乙\n~~~\n\n\n\n丙", 0);
    let node = h.app.focused().unwrap();
    click_line(&mut h, node, 2);
    h.type_text("中");
    click_line(&mut h, node, 6);
    h.type_text("新段");
    assert_eq!(
        h.editor.edit_draft_text(),
        "~~~\n甲\n中\n乙\n~~~\n\n新段\n\n丙"
    );
}

#[test]
fn selection_replacement_and_history_cross_empty_lines_and_keep_focus() {
    let mut h = HeadlessHarness::editing("甲乙\n\n丙丁", "甲".len());
    let node = h.app.focused();
    let doc = h.editor.active().unwrap();
    for _ in 0..4 {
        h.key(ArrowRight, shift());
    }
    assert_eq!(doc.borrow().selected(), "乙\n\n丙");
    h.type_text("中");
    assert_eq!(doc.borrow().text(), "甲中丁");
    h.key(KeyZ, primary());
    assert_eq!(doc.borrow().selected(), "乙\n\n丙");
    h.key(
        KeyZ,
        KeyModifiers {
            shift: true,
            ..primary()
        },
    );
    assert_eq!(doc.borrow().text(), "甲中丁");
    assert_eq!(h.editor.cursor_byte(), "甲中".len());
    assert_eq!(h.app.focused(), node);
}

#[test]
fn select_all_and_multiline_paste_are_one_undoable_change() {
    let source = "旧段\n\n旧段";
    let mut h = HeadlessHarness::editing(source, 3);
    let doc = h.editor.active().unwrap();
    h.key(KeyA, primary());
    assert_eq!(doc.borrow().selected(), source);
    h.app
        .send_input(InputEvent::ClipboardInput(ClipboardInput::paste(
            ClipboardData::text("第一段\r\n\r\n- 新项\r\n- 次项"),
        )));
    h.app.try_step().unwrap();
    assert_eq!(doc.borrow().text(), "第一段\n\n- 新项\n- 次项");
    h.key(KeyZ, primary());
    assert_eq!(doc.borrow().selected(), source);
}

#[test]
fn delete_and_backspace_merge_paragraphs_at_either_boundary() {
    let mut h = HeadlessHarness::editing("甲\n\n乙", 3);
    h.key(Delete, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "甲乙");
    h.key(KeyZ, primary());
    h.key(ArrowRight, Default::default());
    h.key(ArrowRight, Default::default());
    h.key(Backspace, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "甲乙");
    assert_eq!(h.editor.cursor_byte(), 3);
}

#[test]
fn grapheme_navigation_and_deletion_keep_combining_sequences_together() {
    let mut h = HeadlessHarness::editing("人👩‍💻e\u{301}文", 3);
    h.key(ArrowRight, Default::default());
    assert_eq!(h.editor.cursor_byte(), "人👩‍💻".len());
    h.key(Delete, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "人👩‍💻文");
    h.key(Backspace, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "人文");
}

#[test]
fn vertical_arrows_skip_block_separators_and_keep_the_preferred_column() {
    let mut h = HeadlessHarness::editing("甲乙丙\n\n短\n\n丁戊己", "甲乙".len());
    let doc = h.editor.active().unwrap();
    h.key(ArrowDown, Default::default());
    assert_eq!(h.editor.cursor_byte(), "甲乙丙\n\n短".len());
    h.key(ArrowDown, Default::default());
    assert_eq!(h.editor.cursor_byte(), "甲乙丙\n\n短\n\n丁戊".len());
    h.key(ArrowUp, shift());
    assert_eq!(doc.borrow().selected(), "\n\n丁戊");
    h.key(ArrowUp, shift());
    assert_eq!(doc.borrow().selected(), "丙\n\n短\n\n丁戊");
    assert!(!doc.borrow().dirty());
}

#[test]
fn vertical_arrows_reach_empty_paragraphs_created_by_return_and_the_grip() {
    let mut h = HeadlessHarness::editing("甲", "甲".len());
    h.key(Enter, Default::default());
    h.key(ArrowUp, Default::default());
    assert_eq!(h.editor.cursor_byte(), 0);
    h.key(ArrowDown, Default::default());
    assert_eq!(h.editor.cursor_byte(), "甲\n\n".len());
    h.type_text("乙");
    let doc = h.editor.active().unwrap();
    doc.borrow_mut()
        .block_action(0, crate::models::BlockAction::Insert);
    h.app.try_step().unwrap();
    assert_eq!(doc.borrow().text(), "甲\n\n\n\n乙");
    h.key(ArrowDown, Default::default());
    assert_eq!(h.editor.cursor_byte(), "甲\n\n\n\n".len());
    h.key(ArrowUp, Default::default());
    assert_eq!(h.editor.cursor_byte(), "甲\n\n".len());
    h.key(ArrowUp, Default::default());
    assert_eq!(h.editor.cursor_byte(), 0);
}

#[test]
fn vertical_arrows_visit_blank_lines_within_fenced_code() {
    let mut h = HeadlessHarness::editing("~~~\na\n\nb\n~~~", "~~~\na".len());
    h.key(ArrowDown, Default::default());
    assert_eq!(h.editor.cursor_byte(), "~~~\na\n".len());
    h.key(ArrowDown, Default::default());
    assert_eq!(h.editor.cursor_byte(), "~~~\na\n\nb".len());
    h.key(ArrowUp, Default::default());
    assert_eq!(h.editor.cursor_byte(), "~~~\na\n".len());
}

#[test]
fn arrow_keys_follow_visual_wraps_and_preserve_the_preferred_column() {
    let first = "全".repeat(98);
    let source = format!("{first}\n短\n这是较长的一行");
    let mut h = HeadlessHarness::editing(&source, 9);
    h.key(ArrowDown, Default::default());
    let next = h.editor.cursor_byte();
    assert!(next > 9 && next < first.len());
    h.key(ArrowUp, Default::default());
    assert_eq!(h.editor.cursor_byte(), 9);
    h.key(End, primary());
    h.key(ArrowUp, Default::default());
    assert_eq!(h.editor.cursor_byte(), first.len() + 1 + "短".len());
    h.key(ArrowDown, Default::default());
    assert_eq!(h.editor.cursor_byte(), source.len());
}

#[test]
fn soft_return_stays_in_the_paragraph_and_return_starts_the_next_one() {
    let mut h = HeadlessHarness::editing("甲丙", 3);
    h.key(Enter, shift());
    h.type_text("乙");
    assert_eq!(h.editor.edit_draft_text(), "甲\n乙丙");
    h.key(Enter, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "甲\n乙\n\n丙");
    assert_eq!(h.editor.active().unwrap().borrow().syntax.blocks.len(), 2);
}

#[test]
fn dragging_across_rendered_blocks_selects_the_underlying_markdown() {
    let mut h = HeadlessHarness::editing("第一段\n\n第二段\n\n第三段", 0);
    h.app.render().unwrap();
    let node = h.app.focused().unwrap();
    let (a, b) = {
        let layout = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        let point = |i: usize| {
            Point::new(
                layout.origin.x + Fixed::from_int(i32::from(h.prefs.body_font_size())),
                layout.origin.y + layout.rows[i].y + Fixed::from_int(10),
            )
        };
        (point(0), point(4))
    };
    h.drag(a, b);
    assert_eq!(
        h.editor.active().unwrap().borrow().selected(),
        "一段\n\n第二段\n\n第"
    );
    h.type_text("合并");
    assert_eq!(h.editor.edit_draft_text(), "第合并三段");
}

#[test]
fn task_click_is_undoable_and_keeps_the_active_line_and_selection() {
    let mut h = HeadlessHarness::editing("文字\n\n- [ ] 任务", 3);
    h.app.render().unwrap();
    let node = h.app.focused().unwrap();
    let (x, y) = {
        let layout = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        (
            layout.origin.x + Fixed::from_int(8),
            layout.origin.y + layout.rows[2].y + Fixed::from_int(10),
        )
    };
    mouse_click(&mut h.app, x, y);
    assert_eq!(h.editor.edit_draft_text(), "文字\n\n- [x] 任务");
    assert_eq!(h.editor.cursor_byte(), 3);
    h.key(KeyZ, primary());
    assert_eq!(h.editor.edit_draft_text(), "文字\n\n- [ ] 任务");
}

#[test]
fn tables_switch_one_row_at_a_time_and_share_one_grip() {
    let mut h = HeadlessHarness::editing("| 甲 | 乙 |\n| --- | --- |\n| **丙** | 丁 |", 0);
    assert_eq!(visible(&h), ["| 甲 | 乙 |", "", "丙|丁"]);
    let doc = h.editor.active().unwrap();
    assert_eq!(doc.borrow().syntax.blocks.len(), 1);
    let end = doc.borrow().buffer.len();
    doc.borrow_mut().select(EditorCursor::caret(end));
    h.app.try_step().unwrap();
    assert_eq!(visible(&h), ["甲|乙", "", "| **丙** | 丁 |"]);
}

#[derive(Default)]
struct TestInputMethod(Option<TextInputSession>);

#[event]
fn input_session(ev: event!(TextInputChanged), state: res!(mut TestInputMethod)) {
    state.0 = ev.state.map(|s| s.session);
}

#[event]
fn composing_key(ev: event!(Key), state: res!(TestInputMethod), commands: commands!()) -> bool {
    let Some(session) = state.0 else {
        return false;
    };
    match ev.physical {
        Some(KeyN) => commands.text_input().preedit(session, "ni", Some(2..2)),
        Some(Slash) => commands.text_input().commit(session, "/"),
        Some(KeyD) => commands.text_input().preedit(session, "daiban", Some(6..6)),
        Some(KeyB) => commands.text_input().commit(session, "待办"),
        Some(Enter) => commands.text_input().commit(session, "你"),
        Some(Escape) => commands.text_input().cancel(session),
        _ => return false,
    }
    true
}

pub(super) fn editing_with_input_method(source: &str, at: usize) -> HeadlessHarness {
    let mut h = HeadlessHarness::new(false);
    h.app.add_resource(TestInputMethod::default());
    h.app.with_input_method(InputMethod::software((
        input_session::callback(),
        composing_key::callback(),
    )));
    let page = su_core::model::today_page_name();
    h.create_block(&page, source);
    assert!(h.wait_until(
        std::time::Duration::from_secs(3),
        |h| h.state.has_journal_content()
    ));
    h.focus_page(&page, at);
    h
}

#[test]
fn composing_chinese_previews_at_the_caret_and_commits_once() {
    let mut h = editing_with_input_method("甲\n\n乙", "甲\n\n".len());
    h.key(KeyN, Default::default());
    assert_eq!(visible(&h), ["甲", "", "ni乙"]);
    assert_eq!(h.editor.edit_draft_text(), "甲\n\n乙");
    h.key(Escape, Default::default());
    assert_eq!(visible(&h), ["甲", "", "乙"]);
    h.key(KeyN, Default::default());
    h.key(Enter, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "甲\n\n你乙");
    h.key(KeyZ, primary());
    assert_eq!(h.editor.edit_draft_text(), "甲\n\n乙");
}

#[test]
fn hovering_the_continuation_clears_the_previous_block_grip() {
    let mut h = HeadlessHarness::editing("小技巧：点击今天的日期标题，\n查看反向链接。", 0);
    let node = h.app.focused().unwrap();
    let point = h.continuation_point(node);
    let body = h.app.rect_of(node).unwrap().y + Fixed::from_int(12);
    let mut hover = |y| {
        h.app.send_input(InputEvent::PointerMove {
            kind: mirui::input::event::input::PointerKind::Mouse,
            id: 0,
            x: point.x,
            y,
        });
        h.app.try_step().unwrap();
        h.editor.hovered().map(|(_, i)| i)
    };
    assert_eq!(hover(body), Some(0));
    assert_eq!(hover(point.y), None);
}

#[test]
fn continuation_keeps_paragraph_spacing_when_return_creates_the_break() {
    let mut h = HeadlessHarness::editing("甲\n\n乙\n丙", 0);
    let node = h.app.focused().unwrap();
    let point = h.continuation_point(node);
    let gap_center = {
        let layout = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        let rows = &layout.rows;
        let gap = rows[2].y - (rows[0].y + rows[0].height);
        let bottom = rows[3].y + rows[3].height;
        assert!(gap > Fixed::ZERO);
        assert_eq!(rows.last().unwrap().y - bottom, gap);
        layout.origin.y + bottom + gap / 2
    };
    mouse_click(&mut h.app, point.x, gap_center);
    assert_eq!(h.editor.cursor_byte(), 0);
    mouse_click(&mut h.app, point.x, point.y);
    h.key(ArrowUp, Default::default());
    assert_eq!(h.editor.cursor_byte(), "甲\n\n乙\n".len());
    h.key(End, Default::default());
    h.key(Enter, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "甲\n\n乙\n丙\n\n");
    assert_eq!(h.continuation_point(node), point);
}

#[test]
fn continuation_returns_after_cancelling_chinese_input() {
    let mut h = editing_with_input_method("甲\n\n乙", "甲\n\n".len());
    let node = h.app.focused().unwrap();
    let point = h.continuation_point(node);
    mouse_click(&mut h.app, point.x, point.y);
    h.key(KeyN, Default::default());
    assert_eq!(visible(&h), ["甲", "", "乙", "ni"]);
    let caret_center = |h: &HeadlessHarness| {
        let layout = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        let caret = layout.caret.unwrap();
        layout.origin.y + caret.y + caret.h / 2
    };
    assert_eq!(caret_center(&h), point.y);
    h.key(Escape, Default::default());
    assert_eq!(h.continuation_point(node), point);
    assert_eq!(h.editor.edit_draft_text(), "甲\n\n乙");
    h.key(KeyN, Default::default());
    h.key(Enter, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "甲\n\n乙\n\n你");
    assert_eq!(caret_center(&h), point.y);
}

#[test]
fn tab_moves_across_table_cells_and_enter_exits_an_empty_row() {
    let mut h = HeadlessHarness::editing("| 甲 | 乙 |\n| --- | --- |\n| 丙 | 丁 |", 2);
    h.key(Tab, Default::default());
    assert_eq!(h.editor.cursor_byte(), "| 甲 | ".len());
    h.key(Tab, Default::default());
    assert_eq!(
        h.editor.cursor_byte(),
        "| 甲 | 乙 |\n| --- | --- |\n| ".len()
    );
    h.key(Tab, shift());
    assert_eq!(h.editor.cursor_byte(), "| 甲 | ".len());
    h.key(End, primary());
    h.key(Tab, Default::default());
    h.type_text("戊");
    assert!(h.editor.edit_draft_text().ends_with("\n| 戊 |  |"));
    h.key(End, primary());
    h.key(Enter, Default::default());
    h.key(Enter, Default::default());
    h.type_text("段落");
    assert!(h.editor.edit_draft_text().ends_with("| 戊 |  |\n\n段落"));
}

#[test]
fn backspace_in_code_preserves_one_newline_per_keystroke() {
    let mut h = HeadlessHarness::editing("~~~\na\n\nb\n~~~", "~~~\na\n\n".len());
    h.key(Backspace, Default::default());
    assert_eq!(h.editor.edit_draft_text(), "~~~\na\nb\n~~~");
}

#[test]
fn navigating_past_the_viewport_reveals_the_caret_and_keeps_clicks_aligned() {
    let source = (1..=45)
        .map(|i| format!("第{i}行"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut h = HeadlessHarness::editing(&source, 0);
    h.key(End, primary());
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
    let node = h.app.focused().unwrap();
    let rect = h
        .app
        .world
        .get::<mirui::ui::text_input::TextInputCaret>(node)
        .unwrap()
        .rect
        .unwrap();
    assert!(
        rect.y >= Fixed::ZERO && rect.y + rect.h < Fixed::from_int(560),
        "{rect:?}"
    );
    let x = h
        .app
        .world
        .get::<PageEditor>(node)
        .unwrap()
        .layout
        .borrow()
        .origin
        .x;
    mouse_click(&mut h.app, x + Fixed::from_int(1), rect.y + rect.h / 2);
    h.type_text("尾");
    assert!(h.editor.edit_draft_text().ends_with("\n尾第45行"));
}

#[test]
fn entering_an_empty_page_works_before_the_first_save() {
    let mut h = HeadlessHarness::new(false);
    h.bus
        .send(su_core::model::CoreCmd::LoadJournalStream { limit_days: 7 });
    assert!(h.wait_until(std::time::Duration::from_secs(4), |h| {
        !h.state.journal_days().is_empty()
    }));
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
    let node = h.app.world.query::<PageEditor>().iter().next().unwrap().0;
    let point = h.continuation_point(node);
    mouse_click(&mut h.app, point.x, point.y);
    assert_eq!(h.continuation_point(node), point);
    h.key(Escape, Default::default());
    assert_eq!(h.continuation_point(node), point);
    mouse_click(&mut h.app, point.x, point.y);
    h.type_text("第一行");
    h.key(Enter, Default::default());
    h.type_text("第二段");
    assert_eq!(h.editor.edit_draft_text(), "第一行\n\n第二段");
    h.key(Escape, Default::default());
    assert!(h.wait_until(
        std::time::Duration::from_secs(4),
        |h| h.today_source() == "第一行\n\n第二段"
    ));
}

#[test]
fn mixed_markdown_preserves_inline_links_and_task_offsets_after_typing_above() {
    let source = "# 小记\n\n段落 **粗体** 和 *斜体*，看 [[计划|明天]]。\n\n- [ ] 待办\n- [x] 完成\n\n> 引用第一行\n> 引用第二行\n\n| 事项 | 进度 |\n| --- | --- |\n| 设计 | 完成 |\n| 开发 | **进行中** |\n\n~~~rust\nfn main() {}\n~~~";
    let mut h = HeadlessHarness::editing(source, "# 小记".len());
    h.type_text("与安排");
    h.app.render().unwrap();
    assert!(
        !h.app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .any(|(node, text)| text.resolve(None).as_ref() == "此刻便是起点"
                && h.app.rect_of(node).is_some())
    );
    let node = h.app.focused().unwrap();
    let (x, y) = {
        let layout = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        (
            layout.origin.x + Fixed::from_int(52),
            layout.origin.y + layout.rows[10].y + Fixed::from_int(12),
        )
    };
    h.app.send_input(InputEvent::PointerMove {
        kind: mirui::input::event::input::PointerKind::Mouse,
        id: 0,
        x,
        y,
    });
    for _ in 0..2 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
    assert_eq!(h.editor.hovered().map(|(_, idx)| idx), Some(4));
    if let Ok(path) = std::env::var("SU_SNAPSHOT_MARKDOWN") {
        std::fs::write(&path, &*h.fb.borrow()).unwrap();
        h.prefs.toggle_theme();
        for _ in 0..3 {
            h.app.try_step().unwrap();
        }
        h.app.render().unwrap();
        std::fs::write(format!("{path}.dark"), &*h.fb.borrow()).unwrap();
    }
    let node = h.app.focused().unwrap();
    let (x, y) = {
        let l = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        (
            l.origin.x + Fixed::from_int(8),
            l.origin.y + l.rows[4].y + Fixed::from_int(12),
        )
    };
    mouse_click(&mut h.app, x, y);
    assert!(h.editor.edit_draft_text().contains("- [x] 待办"));
    let point = {
        let l = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        let r = &l.rows[2];
        let hit = r.cells[0].layout.hits[0].rect;
        Point::new(
            l.origin.x + hit.x + hit.w / 2,
            l.origin.y + r.y + hit.y + hit.h / 2,
        )
    };
    mouse_click(&mut h.app, point.x, point.y);
    assert!(h.wait_until(std::time::Duration::from_secs(4), |h| {
        h.state.active_page().is_some_and(|p| p.page.name == "计划")
    }));
}
