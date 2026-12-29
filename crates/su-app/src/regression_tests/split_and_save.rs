use std::time::Duration;

use mirui::input::event::focus::FocusState;
use mirui::input::event::input::{KEY_RETURN, TextCommitted};
use mirui::prelude::*;
use mirui::ui::widgets::recipes::ToastTone;
use su_core::model::{BlockWriteOp, CoreCmd, CoreEvent};
use su_core::storage::SuStorage;

use crate::bridge::{apply_core_event, flush_and_exit_editor};

use super::HeadlessHarness;

fn enter_key_event() -> mirui::surface::InputEvent {
    mirui::surface::InputEvent::Key {
        code: KEY_RETURN,
        physical: Some(PhysicalKey::Enter),
        pressed: true,
        modifiers: None,
        repeat: Some(false),
    }
}

/// P0-3 review repro:
/// Press Enter at the end of a block, type "第一句" while `SplitBlock` is still in flight
/// (before `BlockSplit` arrives), let `BlockSplit` arrive and focus the new editor, then
/// type "第二句". SQLite must persist the original block and the new block containing BOTH
/// "第一句" and "第二句".
#[test]
fn enter_split_at_end_preserves_inflight_and_post_focus_typing_in_db() {
    let (mut h, ui_cmd_rx, worker_tx) = HeadlessHarness::new_with_cmd_proxy(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let original = h.state.journal_days()[0].blocks[0].clone();
    let page_name = original.page_name.clone();
    let left_expected = "原块完整内容";

    h.editor
        .begin_edit_block(original.id, &page_name, left_expected);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");
    assert!(h.app.focused().is_some());

    // Drain any unrelated commands before Enter
    while ui_cmd_rx.try_recv().is_ok() {}

    // t = 0ms: press Enter at the end of the block
    h.app.send_input(enter_key_event());
    h.app.try_step().expect("handle Enter split");

    // Must dispatch ONE atomic CoreCmd::SplitBlock (no separate UpdateBlock + CreateBlock)
    let emitted: Vec<CoreCmd> = ui_cmd_rx.try_iter().collect();
    assert_eq!(
        emitted.len(),
        1,
        "Enter split must emit exactly one CoreCmd::SplitBlock, got: {emitted:?}"
    );
    match &emitted[0] {
        CoreCmd::SplitBlock {
            split_id,
            block_id,
            left_content,
            right_content,
            focus_after_create,
        } => {
            assert!(*split_id > 0);
            assert_eq!(*block_id, original.id);
            assert_eq!(left_content, left_expected);
            assert_eq!(right_content, "");
            assert!(*focus_after_create);
        }
        other => panic!("expected CoreCmd::SplitBlock, got {other:?}"),
    }

    // Editor stays consistent on the original block while SplitBlock is in flight
    assert_eq!(h.editor.editing_block_id(), Some(original.id));
    assert!(h.editor.has_pending_split());
    assert_eq!(h.editor.edit_draft_text(), left_expected);

    // t = 80ms: user types "第一句" before BlockSplit arrives
    h.app.send_input(TextCommitted::new("第一句").into());
    h.app.try_step().expect("buffer in-flight typing");

    // Original block's draft must stay uncorrupted while waiting for BlockSplit
    assert_eq!(h.editor.edit_draft_text(), left_expected);

    // t = 268ms: worker executes the atomic SplitBlock and emits BlockSplit
    worker_tx
        .send(emitted.into_iter().next().unwrap())
        .expect("forward SplitBlock to worker");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.editor
                .editing_block_id()
                .is_some_and(|id| id != original.id)
                && h.editor.pending_focus_block().is_none()
                && h.app.focused().is_some()
        }),
        "new split block must mount and receive focus"
    );

    let new_block_id = h.editor.editing_block_id().expect("editing new block");
    assert_ne!(new_block_id, original.id);
    assert_eq!(
        h.editor.edit_draft_text(),
        "第一句",
        "in-flight text must be seeded into the newly focused block"
    );
    assert_eq!(h.editor.cursor_byte(), "第一句".len());
    assert!(
        h.editor.is_dirty(),
        "new block with in-flight typed text must be marked dirty for persistence"
    );

    // User types "第二句" after the new editor has gained focus
    h.app.send_input(TextCommitted::new("第二句").into());
    h.app.try_step().expect("commit post-focus typing");
    assert_eq!(h.editor.edit_draft_text(), "第一句第二句");

    // Flush and forward the follow-up UpdateBlock to the real SQLite worker
    flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
    for cmd in ui_cmd_rx.try_iter() {
        worker_tx.send(cmd).expect("forward flush cmd");
    }

    let db_path = h.db_path.clone();
    let tmp_dir = h.tmp_dir.clone();
    drop(worker_tx);
    drop(h);

    let storage = SuStorage::open(&db_path).expect("reopen test db");
    let view = storage.load_page_view(&page_name).expect("load page view");
    let orig_saved = view
        .blocks
        .iter()
        .find(|b| b.id == original.id)
        .expect("original block exists");
    let new_saved = view
        .blocks
        .iter()
        .find(|b| b.id == new_block_id)
        .expect("new split block exists");
    assert_eq!(orig_saved.content, left_expected);
    assert_eq!(
        new_saved.content, "第一句第二句",
        "SQLite must persist both in-flight '第一句' and post-focus '第二句'"
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Mid-block Enter split:
/// - Splits at caret with cursor at start of right half.
/// - Even when focus is cleared (`FocusState.focused = None`) during the in-flight window
///   AND during the 1-frame mount handoff before the new block gains focus, all typed text
///   is preserved in order right before the right half.
#[test]
fn enter_split_mid_block_preserves_unfocused_inflight_typing_before_right_half() {
    let (mut h, ui_cmd_rx, worker_tx) = HeadlessHarness::new_with_cmd_proxy(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let original = h.state.journal_days()[0].blocks[0].clone();
    let page_name = original.page_name.clone();
    let split_pos = "前半".len();

    h.editor
        .begin_edit_block_at(original.id, &page_name, "前半后半", split_pos);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor at split_pos");
    assert_eq!(h.editor.cursor_byte(), split_pos);

    while ui_cmd_rx.try_recv().is_ok() {}

    // Press Enter in the middle of "前半|后半"
    h.app.send_input(enter_key_event());
    h.app.try_step().expect("handle mid-block Enter");

    let split_cmd = ui_cmd_rx
        .try_recv()
        .expect("mid-block Enter emits SplitBlock");
    assert!(ui_cmd_rx.try_recv().is_err(), "must emit only one command");
    match &split_cmd {
        CoreCmd::SplitBlock {
            split_id,
            block_id,
            left_content,
            right_content,
            focus_after_create,
        } => {
            assert!(*split_id > 0);
            assert_eq!(*block_id, original.id);
            assert_eq!(left_content, "前半");
            assert_eq!(right_content, "后半");
            assert!(*focus_after_create);
        }
        other => panic!("expected SplitBlock, got {other:?}"),
    }

    // Explicitly simulate the "no focus yet" window while typing "第一句"
    if let Some(focus) = h.app.world.resource_mut::<FocusState>() {
        focus.focused = None;
    }
    h.app.send_input(TextCommitted::new("第一句").into());
    h.app.try_step().expect("capture unfocused in-flight typing");

    // Forward SplitBlock to real worker and wait until BlockSplit switches active block
    worker_tx.send(split_cmd).expect("forward SplitBlock");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.editor
                .editing_block_id()
                .is_some_and(|id| id != original.id)
        }),
        "BlockSplit must activate new block"
    );

    // If still in the 1-frame pending-focus handoff, verify typing during handoff also works
    if h.editor.pending_focus_block().is_some() {
        if let Some(focus) = h.app.world.resource_mut::<FocusState>() {
            focus.focused = None;
        }
        h.app.send_input(TextCommitted::new("·").into());
        h.app.try_step().expect("capture handoff typing");
    } else {
        // Focus already landed; insert the same separator so expected text is uniform
        h.app.send_input(TextCommitted::new("·").into());
        h.app.try_step().expect("commit separator");
    }

    assert!(
        h.wait_until(Duration::from_secs(3), |h| {
            h.editor.pending_focus_block().is_none() && h.app.focused().is_some()
        }),
        "new block editor must finish gaining focus"
    );

    h.app.send_input(TextCommitted::new("第二句").into());
    h.app.try_step().expect("commit post-focus text");

    let new_block_id = h.editor.editing_block_id().expect("new block active");
    assert_eq!(h.editor.edit_draft_text(), "第一句·第二句后半");
    assert_eq!(h.editor.cursor_byte(), "第一句·第二句".len());

    flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
    for cmd in ui_cmd_rx.try_iter() {
        worker_tx.send(cmd).expect("forward flush cmd");
    }

    let db_path = h.db_path.clone();
    let tmp_dir = h.tmp_dir.clone();
    drop(worker_tx);
    drop(h);

    let storage = SuStorage::open(&db_path).expect("reopen test db");
    let view = storage.load_page_view(&page_name).expect("load page view");
    let orig_pos = view
        .blocks
        .iter()
        .position(|b| b.id == original.id)
        .expect("original block present");
    assert_eq!(view.blocks[orig_pos].content, "前半");
    assert_eq!(view.blocks[orig_pos + 1].id, new_block_id);
    assert_eq!(view.blocks[orig_pos + 1].content, "第一句·第二句后半");
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Mid-block Enter split with no in-flight typing places the cursor at the start (byte 0)
/// of the newly created block so subsequent typing prepends before the split right half.
#[test]
fn enter_split_mid_block_focuses_new_block_at_start() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let original = h.state.journal_days()[0].blocks[0].clone();
    let split_pos = "左段".len();
    h.editor
        .begin_edit_block_at(original.id, &original.page_name, "左段右段", split_pos);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    h.app.send_input(enter_key_event());
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.editor
                .editing_block_id()
                .is_some_and(|id| id != original.id)
                && h.editor.pending_focus_block().is_none()
                && h.app.focused().is_some()
        }),
        "Enter split must focus the new block"
    );

    assert_eq!(h.editor.edit_draft_text(), "右段");
    assert_eq!(
        h.editor.cursor_byte(),
        0,
        "cursor must land at the start of the newly split block"
    );
    assert!(!h.editor.is_dirty(), "unmodified split result starts clean");

    h.app.send_input(TextCommitted::new("新开头").into());
    h.app.try_step().expect("type at start of new block");
    assert_eq!(h.editor.edit_draft_text(), "新开头右段");

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// P0-3 failure path:
/// When `SplitBlock` fails and `CoreEvent::BlockSaveFailed { block_id, message }` arrives,
/// the original block's text remains completely intact in the editor, the draft stays dirty,
/// and an error toast with the message is shown.
#[test]
fn failed_split_leaves_original_text_intact_and_shows_toast() {
    let (mut h, ui_cmd_rx, worker_tx) = HeadlessHarness::new_with_cmd_proxy(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let original = h.state.journal_days()[0].blocks[0].clone();
    let original_text = "前半后半";
    let split_pos = "前半".len();

    h.editor
        .begin_edit_block_at(original.id, &original.page_name, original_text, split_pos);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");
    while ui_cmd_rx.try_recv().is_ok() {}

    // Press Enter -> sends SplitBlock while keeping original block mounted
    h.app.send_input(enter_key_event());
    h.app.try_step().expect("send SplitBlock");
    let split_cmd = ui_cmd_rx.try_recv().expect("SplitBlock sent");
    let sent_split_id = match split_cmd {
        CoreCmd::SplitBlock { split_id, .. } => split_id,
        other => panic!("expected SplitBlock, got {other:?}"),
    };
    assert!(h.editor.has_pending_split());

    // 1. Direct CoreEvent::BlockSaveFailed delivery
    let err_msg = "拆分保存失败：数据库不可写".to_string();
    apply_core_event(
        CoreEvent::BlockSaveFailed {
            block_id: original.id,
            op: BlockWriteOp::Split {
                split_id: sent_split_id,
            },
            message: err_msg.clone(),
        },
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );

    assert_eq!(h.editor.editing_block_id(), Some(original.id));
    assert_eq!(
        h.editor.edit_draft_text(),
        original_text,
        "failed split must leave original block text intact in the editor"
    );
    assert!(h.editor.is_dirty(), "failed split must keep draft dirty");
    assert!(
        !h.editor.has_pending_split(),
        "failed split must clear pending split state so user can continue editing"
    );
    assert!(h.state.toast_visible(), "failed split must show a toast");
    assert_eq!(h.state.toast_tone(), ToastTone::Error);
    assert_eq!(h.state.toast_message(), err_msg);

    // 2. End-to-end real su-core worker failure path (splitting a block deleted in SQLite)
    h.state.dismiss_toast();
    let missing_id = 999_999_i64;
    h.editor
        .begin_edit_block_at(missing_id, &original.page_name, original_text, split_pos);
    h.editor.begin_pending_split(missing_id, split_pos, true);
    let split_id_2 = h.editor.pending_split_id().expect("split_id_2 recorded");
    worker_tx
        .send(CoreCmd::SplitBlock {
            split_id: split_id_2,
            block_id: missing_id,
            left_content: "前半".to_string(),
            right_content: "后半".to_string(),
            focus_after_create: true,
        })
        .expect("send failing SplitBlock to worker");

    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.toast_visible()),
        "worker BlockSaveFailed must trigger error toast via bridge_tick"
    );
    assert_eq!(h.editor.editing_block_id(), Some(missing_id));
    assert_eq!(h.editor.edit_draft_text(), original_text);
    assert!(h.editor.is_dirty());
    assert!(!h.editor.has_pending_split());
    assert_eq!(h.state.toast_tone(), ToastTone::Error);
    assert!(!h.state.toast_message().is_empty());

    let tmp_dir = h.tmp_dir.clone();
    drop(worker_tx);
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// P0-2 follow-up:
/// `CoreEvent::BlockSaveFailed { block_id, message }` keeps that block's draft dirty
/// (never marks it saved) and displays `message`; only a matching `CoreEvent::BlockSaved`
/// (`is_new == false`) for the currently dispatched edit clears dirty.
#[test]
fn block_save_failed_keeps_draft_dirty_and_shows_message_until_matching_block_saved() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let blk = h.state.journal_days()[0].blocks[0].clone();
    let other_blk = h.state.journal_days()[0]
        .blocks
        .get(1)
        .cloned()
        .unwrap_or_else(|| {
            let mut b = blk.clone();
            b.id += 1000;
            b
        });

    h.editor
        .begin_edit_block(blk.id, &blk.page_name, &blk.content);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    h.app.send_input(TextCommitted::new(" 待保存内容").into());
    h.app.try_step().expect("mark draft dirty");
    assert!(h.editor.is_dirty());

    // Dispatch save, then fail it via CoreEvent::BlockSaveFailed
    h.editor.mark_save_dispatched(blk.id);
    let seq1 = h.editor.in_flight_save_seq().expect("seq1 recorded");
    let fail_msg = "保存失败：磁盘空间不足".to_string();
    apply_core_event(
        CoreEvent::BlockSaveFailed {
            block_id: blk.id,
            op: BlockWriteOp::Update {
                save_seq: Some(seq1),
            },
            message: fail_msg.clone(),
        },
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert!(
        h.editor.is_dirty(),
        "BlockSaveFailed must keep the active block's draft dirty"
    );
    assert!(h.state.toast_visible());
    assert_eq!(h.state.toast_tone(), ToastTone::Error);
    assert_eq!(h.state.toast_message(), fail_msg);

    // BlockSaved for another block must keep active block dirty
    apply_core_event(
        CoreEvent::BlockSaved {
            block: other_blk,
            is_new: false,
            focus_after_create: false,
            save_seq: Some(seq1),
        },
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert!(
        h.editor.is_dirty(),
        "BlockSaved for another block must keep active block dirty"
    );

    // Stale BlockSaved without a re-dispatched save must keep active block dirty
    apply_core_event(
        CoreEvent::BlockSaved {
            block: blk.clone(),
            is_new: false,
            focus_after_create: false,
            save_seq: Some(seq1),
        },
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert!(
        h.editor.is_dirty(),
        "unmatched BlockSaved after BlockSaveFailed must keep draft dirty"
    );

    // Re-dispatching save and receiving matching BlockSaved(is_new=false) clears dirty
    h.editor.mark_save_dispatched(blk.id);
    let seq2 = h.editor.in_flight_save_seq().expect("seq2 recorded");
    apply_core_event(
        CoreEvent::BlockSaved {
            block: blk.clone(),
            is_new: false,
            focus_after_create: false,
            save_seq: Some(seq2),
        },
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert!(
        !h.editor.is_dirty(),
        "matching BlockSaved for the latest dispatched save clears dirty"
    );

    // End-to-end real worker failure on UpdateBlock for a missing block id
    h.state.dismiss_toast();
    let missing_id = 888_888_i64;
    h.editor
        .begin_edit_block(missing_id, &blk.page_name, "未能落盘的正文");
    h.editor.mark_edited();
    h.editor.mark_save_dispatched(missing_id);
    let missing_seq = h.editor.in_flight_save_seq().expect("missing_seq recorded");
    h.bus.send(CoreCmd::UpdateBlock {
        block_id: missing_id,
        content: "未能落盘的正文".to_string(),
        save_seq: Some(missing_seq),
    });
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.toast_visible()),
        "real worker UpdateBlock failure must surface BlockSaveFailed toast"
    );
    assert!(h.editor.is_dirty());
    assert_eq!(h.state.toast_tone(), ToastTone::Error);
    assert!(!h.state.toast_message().is_empty());

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
