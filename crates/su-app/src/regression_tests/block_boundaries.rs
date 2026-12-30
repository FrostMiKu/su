use std::time::Duration;

use mirui::input::event::input::{
    KEY_BACKSPACE, KEY_DELETE, KEY_LEFT, KEY_RETURN, KEY_RIGHT, KEY_UNKNOWN, KeyModifiers,
};
use mirui::prelude::*;
use mirui::surface::InputEvent;
use mirui::ui::widgets::TextEditing;
use su_core::model::{Block, today_page_name};
use su_core::storage::SuStorage;

use super::HeadlessHarness;
use crate::bridge::flush_and_exit_editor;

fn with_blocks(page: bool, contents: &[&str], check: impl FnOnce(&mut HeadlessHarness, &[Block])) {
    let mut h = HeadlessHarness::new(false);
    let name = today_page_name();
    for content in contents {
        h.create_block(&name, content);
    }
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.total_journal_blocks() == contents.len()
    }));
    if page {
        h.open_detail(&name);
    }
    let blocks = h.state.journal_days()[0].blocks.clone();
    check(&mut h, &blocks);
    let dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(dir);
}

fn focus(h: &mut HeadlessHarness, block: &Block, pos: usize) {
    h.editor
        .begin_edit_block_at(block.id, &block.page_name, &block.content, pos);
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    assert_caret(h, block, pos);
}

fn assert_caret(h: &HeadlessHarness, block: &Block, pos: usize) {
    assert_eq!(h.editor.editing_block_id(), Some(block.id));
    let node = h.app.focused().expect("focused block");
    let input = h.app.world.get::<TextEditing>(node).expect("text input");
    assert_eq!(input.selection().range(), pos..pos);
    assert_eq!(h.editor.cursor_byte(), pos);
}

fn key_event(key: PhysicalKey, modifiers: Option<KeyModifiers>) -> InputEvent {
    let code = match key {
        PhysicalKey::ArrowLeft => KEY_LEFT,
        PhysicalKey::ArrowRight => KEY_RIGHT,
        PhysicalKey::Backspace => KEY_BACKSPACE,
        PhysicalKey::Delete => KEY_DELETE,
        PhysicalKey::Enter => KEY_RETURN,
        _ => KEY_UNKNOWN,
    };
    InputEvent::Key {
        code,
        physical: Some(key),
        pressed: true,
        modifiers,
        repeat: Some(false),
    }
}

fn press(h: &mut HeadlessHarness, key: PhysicalKey) {
    h.app.send_input(key_event(key, None));
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
}

#[test]
fn arrows_cross_each_boundary_once_in_journal_and_page() {
    for page in [false, true] {
        with_blocks(page, &["甲🙂", "乙丙"], |h, b| {
            focus(h, &b[1], 0);
            press(h, PhysicalKey::ArrowLeft);
            assert_caret(h, &b[0], "甲🙂".len());
            press(h, PhysicalKey::ArrowRight);
            assert_caret(h, &b[1], 0);
            press(h, PhysicalKey::ArrowRight);
            assert_caret(h, &b[1], "乙".len());
            press(h, PhysicalKey::ArrowLeft);
            assert_caret(h, &b[1], 0);
            press(h, PhysicalKey::ArrowUp);
            assert_caret(h, &b[0], "甲🙂".len());
            press(h, PhysicalKey::ArrowDown);
            assert_caret(h, &b[1], 0);
            h.app.send_input(TextCommitted::new("插入").into());
            h.app.try_step().unwrap();
            assert_eq!(h.editor.edit_draft_text(), "插入乙丙");
        });
    }
}

#[test]
fn deleting_either_side_of_the_boundary_joins_and_types_at_the_seam() {
    for (page, key) in [
        (false, PhysicalKey::Backspace),
        (true, PhysicalKey::Backspace),
        (false, PhysicalKey::Delete),
        (true, PhysicalKey::Delete),
    ] {
        with_blocks(page, &["甲🙂", "乙丙", "丁"], |h, b| {
            let expected = if key == PhysicalKey::Backspace {
                focus(h, &b[1], 0);
                h.app.send_input(TextCommitted::new("新").into());
                press(h, PhysicalKey::ArrowLeft);
                "甲🙂|新乙丙"
            } else {
                focus(h, &b[0], b[0].content.len());
                h.app.send_input(TextCommitted::new("新").into());
                "甲🙂新|乙丙"
            };
            h.app.send_input(key_event(key, None));
            h.app.send_input(TextCommitted::new("|").into());
            assert!(
                h.wait_until(Duration::from_secs(3), |h| {
                    h.state.total_journal_blocks() == 2
                        && h.app.focused().is_some()
                        && h.editor.edit_draft_text() == expected
                        && h.editor.pending_focus_block().is_none()
                }),
                "draft after {key:?}: {:?}",
                h.editor.edit_draft_text()
            );
            assert_caret(h, &b[0], expected.find('|').unwrap() + 1);
            h.app.send_input(TextCommitted::new("继续").into());
            h.app.try_step().unwrap();
            flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
            assert!(h.wait_until(Duration::from_secs(3), |h| {
                h.editor.editing_block_id().is_none()
            }));
            let db = SuStorage::open(&h.db_path).unwrap();
            let stored = db.load_page_view(&b[0].page_name).unwrap().blocks;
            assert_eq!(stored.len(), 2);
            assert_eq!(stored[0].content, expected.replace('|', "|继续"));
            assert_eq!(stored[1], b[2]);
        });
    }
}

#[test]
fn backspace_after_enter_rejoins_the_text_and_allows_normal_deletion() {
    with_blocks(true, &["前半后半"], |h, b| {
        focus(h, &b[0], "前半".len());
        press(h, PhysicalKey::Enter);
        assert!(h.wait_until(Duration::from_secs(3), |h| {
            h.state.active_page().is_some_and(|p| {
                p.blocks.len() == 2 && h.editor.editing_block_id() == Some(p.blocks[1].id)
            }) && h.editor.pending_focus_block().is_none()
        }));
        let right = h.state.active_page().unwrap().blocks[1].clone();
        assert_caret(h, &right, 0);
        press(h, PhysicalKey::Backspace);
        assert!(h.wait_until(Duration::from_secs(3), |h| {
            h.state.active_page().is_some_and(|p| p.blocks.len() == 1)
                && h.editor.pending_focus_block().is_none()
        }));
        assert_eq!(h.editor.edit_draft_text(), "前半后半");
        assert_caret(h, &b[0], "前半".len());
        press(h, PhysicalKey::Backspace);
        assert_eq!(h.editor.edit_draft_text(), "前后半");
        press(h, PhysicalKey::Delete);
        assert_eq!(h.editor.edit_draft_text(), "前半");
        assert_caret(h, &b[0], "前".len());
    });
}

#[test]
fn selections_and_document_edges_stay_in_the_current_block() {
    with_blocks(true, &["首块", "甲乙", "末块"], |h, b| {
        focus(h, &b[0], 0);
        press(h, PhysicalKey::ArrowLeft);
        press(h, PhysicalKey::Backspace);
        assert_caret(h, &b[0], 0);
        focus(h, &b[2], b[2].content.len());
        press(h, PhysicalKey::ArrowRight);
        press(h, PhysicalKey::Delete);
        assert_caret(h, &b[2], b[2].content.len());
        focus(h, &b[1], "甲".len());
        h.app.send_input(key_event(
            PhysicalKey::ArrowLeft,
            Some(KeyModifiers {
                shift: true,
                ..Default::default()
            }),
        ));
        press(h, PhysicalKey::Backspace);
        assert_eq!(h.editor.edit_draft_text(), "乙");
        assert_caret(h, &b[1], 0);
        press(h, PhysicalKey::Delete);
        assert_eq!(h.editor.edit_draft_text(), "");
        assert_caret(h, &b[1], 0);
        assert_eq!(h.state.total_journal_blocks(), 3);
    });
}

#[test]
fn moving_through_an_empty_block_preserves_it_until_backspace() {
    with_blocks(false, &["前", "", "后"], |h, b| {
        focus(h, &b[0], "前".len());
        press(h, PhysicalKey::ArrowRight);
        assert_caret(h, &b[1], 0);
        press(h, PhysicalKey::ArrowRight);
        assert_caret(h, &b[2], 0);
        press(h, PhysicalKey::ArrowLeft);
        assert_caret(h, &b[1], 0);
        press(h, PhysicalKey::Backspace);
        assert!(h.wait_until(Duration::from_secs(3), |h| {
            h.state.total_journal_blocks() == 2 && h.editor.pending_focus_block().is_none()
        }));
        assert_caret(h, &b[0], "前".len());
        assert_eq!(h.editor.edit_draft_text(), "前");
    });
}

#[test]
fn reversing_direction_before_save_uses_the_latest_draft() {
    let (mut h, commands, worker) = HeadlessHarness::new_with_cmd_proxy(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks()
            >= 2)
    );
    let blocks = h.state.journal_days()[0].blocks.clone();
    let first = &blocks[0];
    focus(&mut h, first, first.content.len());
    h.app.send_input(TextCommitted::new("补充 ").into());
    press(&mut h, PhysicalKey::ArrowRight);
    assert_caret(&h, &blocks[1], 0);
    press(&mut h, PhysicalKey::ArrowLeft);
    let expected = format!("{}补充 ", first.content);
    assert_eq!(h.editor.edit_draft_text(), expected);
    assert_caret(&h, first, expected.len());
    for cmd in commands.try_iter() {
        worker.send(cmd).unwrap();
    }
    let dir = h.tmp_dir.clone();
    let db = h.db_path.clone();
    drop(worker);
    drop(h);
    let stored = SuStorage::open(&db).unwrap();
    assert_eq!(
        stored.get_block(first.id).unwrap().unwrap().content,
        expected
    );
    drop(stored);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_failed_join_keeps_the_draft_and_typing_in_the_original_block() {
    with_blocks(true, &["甲", "乙"], |h, b| {
        let db = rusqlite::Connection::open(&h.db_path).unwrap();
        db.execute_batch(
            "CREATE TRIGGER fail_merge BEFORE DELETE ON blocks BEGIN SELECT RAISE(ABORT, 'busy'); END;"
        ).unwrap();
        focus(h, &b[1], 0);
        h.app.send_input(key_event(PhysicalKey::Backspace, None));
        h.app.send_input(TextCommitted::new("补充").into());
        assert!(h.wait_until(Duration::from_secs(3), |h| {
            h.state.toast_visible() && h.editor.pending_focus_block().is_none()
        }));
        assert_eq!(h.editor.edit_draft_text(), "补充乙");
        assert_caret(h, &b[1], "补充".len());
        assert!(h.editor.has_unsaved_changes());
        db.execute_batch("DROP TRIGGER fail_merge;").unwrap();
        flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
        assert!(h.wait_until(Duration::from_secs(3), |h| {
            h.state.active_page().is_some_and(|p| {
                p.blocks.len() == 2
                    && p.blocks[0].content == "甲"
                    && p.blocks[1].content == "补充乙"
            })
        }));
    });
}

#[test]
fn quit_while_merging_preserves_typing_between_the_two_halves() {
    let (mut h, commands, worker) = HeadlessHarness::new_with_cmd_proxy(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks()
            >= 2)
    );
    let b = h.state.journal_days()[0].blocks.clone();
    focus(&mut h, &b[1], 0);
    press(&mut h, PhysicalKey::Backspace);
    h.app.send_input(TextCommitted::new("连接").into());
    h.app.send_input(InputEvent::Quit);
    for cmd in commands.try_iter() {
        worker.send(cmd).unwrap();
    }
    let dir = h.tmp_dir.clone();
    let path = h.db_path.clone();
    drop(worker);
    drop(h);
    let db = SuStorage::open(path).unwrap();
    let saved = db.load_page_view(&b[0].page_name).unwrap();
    assert_eq!(saved.blocks.len(), b.len() - 1);
    assert_eq!(
        saved.blocks[0].content,
        format!("{}连接{}", b[0].content, b[1].content)
    );
    drop(db);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn backlink_cannot_merge_or_move_to_a_hidden_journal_neighbor() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks()
            >= 2)
    );
    h.open_detail("快速上手");
    let linked = h.state.journal_days()[0]
        .blocks
        .iter()
        .find(|b| b.content.contains("快速上手"))
        .expect("today's tutorial journal links to 快速上手")
        .clone();
    assert!(h.state.active_page().unwrap().backlinks.contains(&linked));
    focus(&mut h, &linked, linked.content.len());
    press(&mut h, PhysicalKey::ArrowRight);
    press(&mut h, PhysicalKey::Delete);
    assert_caret(&h, &linked, linked.content.len());
    assert_eq!(h.editor.edit_draft_text(), linked.content);
    assert!(!h.editor.has_unsaved_changes());
    let dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(dir);
}
