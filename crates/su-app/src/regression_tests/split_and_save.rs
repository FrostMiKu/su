use super::{HeadlessHarness, PageEditor, mouse_click};
use crate::bridge::apply_core_event;
use crate::models::{AUTOSAVE_DEBOUNCE_MS, BlockAction, Document, DocumentKey};
use mirui::input::event::input::{KeyModifiers, PointerKind, TextCommitted};
use mirui::prelude::*;
use mirui::surface::InputEvent;
use mirui::ui::widgets::{EditorCursor, TextEditKind};
use std::time::Duration;
use su_core::model::{CoreCmd, CoreEvent, today_page_name};
use su_core::parser::page_source;
use su_core::storage::SuStorage;

fn journal(h: &HeadlessHarness) -> String {
    page_source(&h.state.journal_days()[0].blocks)
}

fn document(source: &str) -> Document {
    Document::new(
        DocumentKey {
            page: "笔记".into(),
            excerpt: None,
        },
        source.into(),
    )
}

#[test]
fn consecutive_input_after_return_stays_in_one_editor_and_saves_both_paragraphs() {
    let mut h = HeadlessHarness::editing("开始结尾", 6);
    let node = h.app.focused();
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("第一句");
    h.type_text("第二句");
    let next = "开始\n\n第一句第二句结尾";
    assert_eq!(h.editor.edit_draft_text(), next);
    assert_eq!(h.app.focused(), node);
    h.app.advance_ms(500);
    assert!(h.wait_until(Duration::from_secs(4), |h| journal(h) == next));
    assert_eq!(h.state.total_journal_blocks(), 2);
    assert_eq!(h.app.focused(), node);
    h.key(PhysicalKey::Backspace, Default::default());
    h.key(PhysicalKey::Escape, Default::default());
    assert!(h.wait_until(Duration::from_secs(4), |h| journal(h)
        == "开始\n\n第一句第二结尾"));
}

#[test]
fn quit_while_sqlite_is_busy_flushes_both_outstanding_revisions() {
    let mut h = HeadlessHarness::editing("开头", 6);
    let lock = rusqlite::Connection::open(&h.db_path).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("第一句");
    for _ in 0..6 {
        h.app.advance_ms(100);
        h.app.try_step().unwrap();
    }
    assert_eq!(journal(&h), "开头");
    h.app.send_input(TextCommitted::new("第二句").into());
    h.app.send_input(InputEvent::Quit);
    let _ = h.app.try_step();
    lock.execute_batch("ROLLBACK").unwrap();
    let path = h.db_path.clone();
    let dir = h.tmp_dir.clone();
    drop(h);
    let db = SuStorage::open(&path).unwrap();
    assert_eq!(
        page_source(&db.load_page_view(&today_page_name()).unwrap().blocks),
        "开头\n\n第一句第二句"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn stale_save_receipts_and_reload_keep_the_latest_selection_and_draft() {
    let mut doc = document("");
    doc.insert("中文", TextEditKind::Insert);
    assert!(doc.save(1, AUTOSAVE_DEBOUNCE_MS - 1).is_none());
    assert!(
        matches!(doc.save(1,1),Some(CoreCmd::SaveDocument{expected,source,..}) if expected.is_empty() && source=="中文")
    );
    doc.insert("内容", TextEditKind::Insert);
    assert!(
        matches!(doc.save(2,u32::MAX),Some(CoreCmd::SaveDocument{expected,source,..}) if expected=="中文" && source=="中文内容")
    );
    doc.select(EditorCursor::new(3, 9));
    assert!(!doc.acknowledge(0, true));
    assert!(doc.acknowledge(1, true));
    doc.reconcile("中文".into());
    assert_eq!(doc.selected(), "文内");
    assert!(doc.dirty());
    assert!(doc.acknowledge(2, true));
    doc.reconcile("中文内容".into());
    assert_eq!(doc.selected(), "文内");
    assert!(!doc.dirty());
}

#[test]
fn failed_save_preserves_text_and_retries_on_blur_without_spinning() {
    let (mut h, commands, worker) = HeadlessHarness::new_with_cmd_proxy(true);
    assert!(
        h.wait_until(Duration::from_secs(4), |h| h.state.total_journal_blocks()
            > 0)
    );
    let page = h.state.journal_days()[0].page.name.clone();
    let before = journal(&h);
    h.focus_page(&page, 0);
    h.type_text("补充");
    for _ in 0..6 {
        h.app.advance_ms(100);
        h.app.try_step().unwrap();
    }
    let first = commands
        .try_iter()
        .find_map(|cmd| match cmd {
            CoreCmd::SaveDocument { sequence, .. } => Some(sequence),
            _ => None,
        })
        .unwrap();
    apply_core_event(
        CoreEvent::DocumentSaveFailed {
            sequence: first,
            message: "写入失败".into(),
        },
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert!(h.state.toast_visible());
    assert_eq!(h.editor.edit_draft_text(), format!("补充{before}"));
    assert!(!h.editor.needs_debounce_tick());
    assert!(h.editor.poll_saves(100).is_empty());
    h.key(PhysicalKey::Escape, Default::default());
    let retry = commands
        .try_iter()
        .find(|cmd| matches!(cmd,CoreCmd::SaveDocument{sequence,..} if *sequence!=first))
        .unwrap();
    worker.send(retry).unwrap();
    assert!(h.wait_until(Duration::from_secs(4), |h| journal(h)
        == format!("补充{before}")));
}

#[test]
fn undo_after_an_acknowledged_save_restores_the_prior_page_in_sqlite() {
    let mut h = HeadlessHarness::editing("甲", 3);
    h.type_text("乙");
    h.app.advance_ms(500);
    assert!(h.wait_until(Duration::from_secs(4), |h| journal(h) == "甲乙"));
    h.key(
        PhysicalKey::KeyZ,
        KeyModifiers {
            meta: true,
            ..Default::default()
        },
    );
    assert_eq!(h.editor.edit_draft_text(), "甲");
    h.app.advance_ms(500);
    assert!(h.wait_until(Duration::from_secs(4), |h| journal(h) == "甲"));
}

#[test]
fn undo_before_autosave_keeps_the_original_clean_revision() {
    let mut doc = document("原文");
    doc.insert("临时", TextEditKind::Insert);
    doc.history(false);
    assert!(doc.save(1, u32::MAX).is_none());
    assert!(!doc.dirty());
    assert_eq!(doc.text(), "原文");
}

#[test]
fn insert_delete_and_move_preserve_markdown_containers_and_undo_boundaries() {
    let original = "开头\n\n- 甲\n- 乙\n\n> 引用";
    let mut doc = document(original);
    doc.block_action(0, BlockAction::Insert);
    doc.insert("新段", TextEditKind::Insert);
    assert_eq!(doc.text(), "开头\n\n新段\n\n- 甲\n- 乙\n\n> 引用");
    doc.block_action(1, BlockAction::Delete);
    assert_eq!(doc.text(), original);
    doc.block_action(1, BlockAction::Down);
    assert_eq!(doc.text(), "开头\n\n> 引用\n\n- 甲\n- 乙");
    doc.block_action(2, BlockAction::Up);
    assert_eq!(doc.text(), original);
    doc.history(false);
    assert_eq!(doc.text(), "开头\n\n> 引用\n\n- 甲\n- 乙");
    doc.history(false);
    assert_eq!(doc.text(), original);
}

#[test]
fn dragging_a_grip_moves_the_whole_list_and_saves_new_order() {
    let mut h = HeadlessHarness::editing("- 第一项\n- 第二项\n\n末段", 0);
    h.app.render().unwrap();
    let node = h.app.focused().unwrap();
    let grip = first_grip(&h);
    let rect = h.app.rect_of(node).unwrap();
    let dest = h
        .app
        .world
        .get::<PageEditor>(node)
        .unwrap()
        .layout
        .borrow()
        .rows[3]
        .y;
    h.drag(
        grip,
        Point::new(
            rect.x + Fixed::from_int(60),
            rect.y + dest + Fixed::from_int(19),
        ),
    );
    let moved = "末段\n\n- 第一项\n- 第二项";
    assert_eq!(h.editor.edit_draft_text(), moved);
    h.app.advance_ms(500);
    assert!(h.wait_until(Duration::from_secs(4), |h| journal(h) == moved));
}

#[test]
fn clicking_back_into_the_page_keeps_the_continuation_available() {
    let mut h = HeadlessHarness::editing("正文", 0);
    let node = h.app.focused().unwrap();
    let point = h.continuation_point(node);
    let rect = h.app.rect_of(node).unwrap();
    let start = Point::new(rect.x + Fixed::ONE, rect.y + Fixed::from_int(12));
    mouse_click(&mut h.app, start.x, start.y);
    mouse_click(&mut h.app, point.x, point.y);
    mouse_click(&mut h.app, start.x, start.y);
    assert_eq!(h.editor.cursor_byte(), 0);
    assert_eq!(h.editor.edit_draft_text(), "正文");
    assert_eq!(h.continuation_point(node), point);
    mouse_click(&mut h.app, point.x, point.y);
    h.type_text("末段");
    assert_eq!(h.editor.edit_draft_text(), "正文\n\n末段");
}

#[test]
fn dragging_across_journal_days_includes_recent_typing() {
    let mut h = HeadlessHarness::editing("待移动", 9);
    let earlier = chrono::Local::now()
        .date_naive()
        .pred_opt()
        .unwrap()
        .to_string();
    h.create_block(&earlier, "早先的笔记");
    assert!(
        h.wait_until(Duration::from_secs(4), |h| h.state.total_journal_blocks()
            == 2)
    );
    for _ in 0..4 {
        h.app.try_step().unwrap();
    }
    h.type_text("的内容");
    h.app.render().unwrap();
    let target = h
        .app
        .world
        .query::<PageEditor>()
        .iter()
        .find_map(|(ent, e)| {
            (e.session.borrow().key.page == earlier)
                .then(|| h.app.rect_of(ent))
                .flatten()
        })
        .unwrap();
    let grip = first_grip(&h);
    h.drag(
        grip,
        Point::new(
            target.x + Fixed::from_int(40),
            target.y + Fixed::from_int(17),
        ),
    );
    assert!(h.wait_until(Duration::from_secs(4), |h| {
        let days = h.state.journal_days();
        days[0].blocks.is_empty() && page_source(&days[1].blocks) == "早先的笔记\n\n待移动的内容"
    }));
}

#[test]
fn leaving_the_continuation_without_typing_preserves_text_and_history() {
    let mut h = HeadlessHarness::editing("原文", 0);
    let node = h.app.focused().unwrap();
    let doc = h.editor.active().unwrap();
    let point = h.continuation_point(node);
    mouse_click(&mut h.app, point.x, point.y);
    h.key(PhysicalKey::Escape, Default::default());
    assert_eq!(doc.borrow().text(), "原文");
    assert!(!doc.borrow().dirty());
    assert_eq!(h.continuation_point(node), point);
    mouse_click(&mut h.app, point.x, point.y);
    h.key(PhysicalKey::ArrowUp, Default::default());
    assert_eq!(h.continuation_point(node), point);
    mouse_click(&mut h.app, point.x, point.y);
    assert_eq!(h.continuation_point(node), point);
    mouse_click(&mut h.app, point.x, point.y);
    h.type_text("末段");
    assert_eq!(doc.borrow().text(), "原文\n\n末段");
    h.key(
        PhysicalKey::KeyZ,
        KeyModifiers {
            meta: true,
            ..Default::default()
        },
    );
    assert_eq!(doc.borrow().text(), "原文");
    assert_eq!(h.continuation_point(node), point);
}

#[test]
fn continuation_reuses_the_empty_last_line_after_erasing_the_last_paragraph() {
    let mut h = HeadlessHarness::editing("原文\n\n末", "原文\n\n末".len());
    let node = h.app.focused().unwrap();
    let doc = h.editor.active().unwrap();
    h.key(PhysicalKey::Backspace, Default::default());
    h.key(PhysicalKey::Escape, Default::default());
    assert_eq!(doc.borrow().text(), "原文\n\n");
    let point = h.continuation_point(node);
    mouse_click(&mut h.app, point.x, point.y);
    h.type_text("新段");
    assert_eq!(doc.borrow().text(), "原文\n\n新段");
}

fn first_grip(h: &HeadlessHarness) -> Point {
    let rect = h
        .app
        .world
        .query::<Draggable>()
        .iter()
        .filter_map(|(node, _)| h.app.rect_of(node))
        .min_by_key(|r| r.y)
        .unwrap();
    Point::new(rect.x + rect.w / 2, rect.y + rect.h / 2)
}

#[test]
fn dragging_the_grip_lifts_both_list_rows_and_cancel_restores_them() {
    let source = "- 晨间读书 [[阅读计划]]\n- 晚间复盘 **本周进度**\n\n下午安排工作会议\n\n最后一段";
    let mut h = HeadlessHarness::editing(source, 0);
    let node = h.app.focused().unwrap();
    let doc = h.editor.active().unwrap();
    doc.borrow_mut()
        .select(EditorCursor::new(source.len() - 6, source.len()));
    h.app.try_step().unwrap();
    h.app.render().unwrap();
    let start = first_grip(&h);
    let rect = h.app.rect_of(node).unwrap();
    let offset = Point::new(Fixed::from_int(48), rect.h + Fixed::from_int(28));
    let end = Point::new(start.x + offset.x, start.y + offset.y);
    let rows = {
        let l = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        [l.rows[0].y, l.rows[1].y, l.rows[2].y]
    };
    let ink = |h: &HeadlessHarness, delta: Point| {
        let fb = h.fb.borrow();
        let x = ((rect.x + delta.x).to_int() * 2) as usize;
        let y = |r: Fixed| ((rect.y + delta.y + r).to_int() * 2) as usize;
        [0, 1].map(|i| {
            (y(rows[i])..y(rows[i + 1]))
                .map(|y| {
                    let pixel = (y * super::TEST_W + x) * 4;
                    fb[pixel..pixel + 360 * 4]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|rgba| rgba[0] < 120)
                        .count()
                })
                .sum::<usize>()
        })
    };
    let before = ink(&h, Point::ZERO);
    assert!(before.iter().all(|&n| n > 100));
    h.app.send_input(InputEvent::PointerMove {
        kind: PointerKind::Mouse,
        id: 0,
        x: start.x,
        y: start.y,
    });
    h.app.try_step().unwrap();
    h.begin_drag(start, end);
    h.app.render().unwrap();
    if let Ok(path) = std::env::var("SU_SNAPSHOT_DRAG") {
        std::fs::write(&path, &*h.fb.borrow()).unwrap();
    }
    assert_eq!(doc.borrow().selected(), "一段");
    assert_eq!(doc.borrow().text(), source);
    assert_eq!(ink(&h, Point::ZERO), [0, 0]);
    // Text antialiasing blends against the floating paper's lighter background.
    for (shifted, original) in ink(&h, offset).into_iter().zip(before) {
        assert!(shifted.abs_diff(original) < original / 20);
    }
    let moved = Point::new(
        start.x + Fixed::from_int(202),
        start.y + rows[2] + Fixed::from_int(31),
    );
    h.app.send_input(InputEvent::PointerMove {
        kind: PointerKind::Mouse,
        id: 0,
        x: moved.x,
        y: moved.y,
    });
    h.app.try_step().unwrap();
    h.app.render().unwrap();
    if let Ok(path) = std::env::var("SU_SNAPSHOT_DRAG") {
        std::fs::write(format!("{path}.target"), &*h.fb.borrow()).unwrap();
    }
    assert_eq!(ink(&h, offset), [0, 0]);
    assert_eq!(doc.borrow().selected(), "一段");
    // The drop indicator spans the gap above the final paragraph.
    let gap = {
        let l = h.app.world.get::<PageEditor>(node).unwrap().layout.borrow();
        rect.y + l.rows[4].y + l.rows[4].height / 2
    };
    let marker = |h: &HeadlessHarness| {
        let x = ((rect.x + rect.w).to_int() - 20) * 2;
        let y = gap.to_int() * 2;
        let pixel = ((y as usize) * super::TEST_W + x as usize) * 4;
        let fb = h.fb.borrow();
        fb[pixel + 2].saturating_sub(fb[pixel]) > 40
    };
    assert!(marker(&h));
    h.app.send_input(InputEvent::PointerCancel {
        kind: PointerKind::Mouse,
        id: 0,
        x: moved.x,
        y: moved.y,
    });
    h.app.try_step().unwrap();
    h.app.render().unwrap();
    assert_eq!(doc.borrow().selected(), "一段");
    assert_eq!(doc.borrow().text(), source);
    assert_eq!(ink(&h, Point::ZERO), before);
    assert_eq!(ink(&h, offset), [0, 0]);
    assert!(!marker(&h));
    assert!(!doc.borrow().dirty());
}

#[test]
fn dragging_vertically_in_the_gutter_reorders_without_entering_the_text() {
    let mut h = HeadlessHarness::editing("第一段\n\n第二段\n\n第三段", 0);
    h.app.render().unwrap();
    let node = h.app.focused().unwrap();
    let start = first_grip(&h);
    let rect = h.app.rect_of(node).unwrap();
    let end = Point::new(start.x, rect.y + rect.h - Fixed::from_int(10));
    h.drag(start, end);
    assert_eq!(h.editor.edit_draft_text(), "第二段\n\n第三段\n\n第一段");
}
