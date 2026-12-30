use std::sync::{Arc, Barrier};
use std::time::Duration;

use mirui::input::event::focus::FocusState;
use mirui::input::event::input::{KEY_RETURN, TextCommitted};
use mirui::prelude::*;
use mirui::ui::widgets::recipes::ToastTone;
use su_core::model::{CoreCmd, CoreEvent, RefactorAction};
use su_core::storage::SuStorage;

use crate::bridge::{apply_core_event, flush_and_exit_editor, open_page};
use crate::models::{AUTOSAVE_DEBOUNCE_MS, Route};

use super::{HeadlessHarness, make_page_view};

fn enter_key_event() -> mirui::surface::InputEvent {
    mirui::surface::InputEvent::Key {
        code: KEY_RETURN,
        physical: Some(PhysicalKey::Enter),
        pressed: true,
        modifiers: None,
        repeat: Some(false),
    }
}

/// Defect 1 (P0):
/// Press Enter, type "第一句", and Quit BEFORE `CoreEvent::BlockSplit` arrives while a real
/// SQLite write lock delays the worker. The buffered text must be flushed to the newly created
/// block in SQLite before worker shutdown.
#[test]
fn enter_split_quit_before_ack_with_sqlite_lock_flushes_inflight_text() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let original = h.state.journal_days()[0].blocks[0].clone();
    let page_name = original.page_name.clone();
    let left_expected = "原块保留内容";

    h.editor
        .begin_edit_block(original.id, &page_name, left_expected);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");
    assert!(h.app.focused().is_some());

    // Acquire a real SQLite write lock on a background thread so CoreCmd::SplitBlock blocks
    // inside SQLite until Quit has already been dispatched.
    let db_path_for_lock = h.db_path.clone();
    let lock_acquired = Arc::new(Barrier::new(2));
    let release_lock = Arc::new(Barrier::new(2));
    let lock_acquired_bg = lock_acquired.clone();
    let release_lock_bg = release_lock.clone();

    let locker = std::thread::spawn(move || {
        let conn = rusqlite::Connection::open(&db_path_for_lock).expect("open lock conn");
        conn.execute_batch("BEGIN IMMEDIATE;")
            .expect("acquire real sqlite write lock");
        lock_acquired_bg.wait();
        release_lock_bg.wait();
        conn.execute_batch("ROLLBACK;").expect("release write lock");
    });
    lock_acquired.wait();

    // Enter sends SplitBlock (worker blocks on the real SQLite write lock)
    h.app.send_input(enter_key_event());
    h.app.try_step().expect("handle Enter split");
    assert!(h.editor.has_pending_edit_for(original.id));

    // Type "第一句" BEFORE BlockSplit ack arrives
    h.app.send_input(TextCommitted::new("第一句").into());
    h.app.try_step().expect("buffer in-flight text before ack");
    assert!(
        h.editor.has_pending_edit_for(original.id),
        "BlockSplit must still be in flight while SQLite lock is held"
    );

    // Quit immediately before BlockSplit arrives
    h.app.send_input(mirui::surface::InputEvent::Quit);
    let _ = h.app.try_step();

    // Release SQLite write lock, then drop harness (sends Shutdown & joins worker)
    release_lock.wait();
    locker.join().expect("locker thread finished");

    let db_path = h.db_path.clone();
    let tmp_dir = h.tmp_dir.clone();
    drop(h);

    let storage = SuStorage::open(&db_path).expect("reopen test db");
    let view = storage.load_page_view(&page_name).expect("reload page");
    let orig_pos = view
        .blocks
        .iter()
        .position(|b| b.id == original.id)
        .expect("original block exists");
    assert_eq!(view.blocks[orig_pos].content, left_expected);
    assert!(
        orig_pos + 1 < view.blocks.len(),
        "new split block must exist right after original block"
    );
    assert_eq!(
        view.blocks[orig_pos + 1].content,
        "第一句",
        "text typed before Quit while BlockSplit was in flight must be persisted in SQLite"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Defect 2 (P0):
/// On focus loss, keep the draft and dirty state intact until `BlockSaved` acknowledges the write.
/// If SQLite fails the write (via a real trigger), the user's edited text remains in the editor
/// with `is_dirty == true` while DB keeps the old text; retrying after the error resolves saves cleanly.
#[test]
fn focus_loss_write_failure_preserves_draft_and_dirty_in_editor() {
    let mut h = HeadlessHarness::new(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let blk = h.state.journal_days()[0].blocks[0].clone();
    let old_text = blk.content.clone();
    let edited_text = "失焦保存失败时必须保留的新正文";

    h.editor
        .begin_edit_block(blk.id, &blk.page_name, &old_text);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");
    assert!(h.app.focused().is_some());

    // Inject a real SQLite write failure on UPDATE blocks
    let raw_conn = rusqlite::Connection::open(&h.db_path).expect("open raw sqlite");
    raw_conn
        .execute_batch(
            "CREATE TRIGGER fail_focus_loss_update
             BEFORE UPDATE ON blocks
             BEGIN
                 SELECT RAISE(ABORT, 'simulated focus-loss write failure');
             END;",
        )
        .expect("install update failure trigger");

    // Edit text in the active editor
    let _ = h.editor.edit_draft().set_text(edited_text);
    h.app.try_step().expect("observe draft edit");
    assert!(h.editor.is_dirty());

    // Simulate focus loss on the inline TextInput
    if let Some(focus) = h.app.world.resource_mut::<FocusState>() {
        focus.focused = None;
    }
    flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);

    // Wait for the real worker to fail the write and deliver BlockSaveFailed
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.toast_visible() && h.state.toast_tone() == ToastTone::Error
        }),
        "SQLite trigger failure must surface an error toast"
    );

    assert_eq!(
        h.editor.editing_block_id(),
        Some(blk.id),
        "failed focus-loss save must keep the block open in the editor"
    );
    assert_eq!(
        h.editor.edit_draft_text(),
        edited_text,
        "failed focus-loss save must preserve the user's draft text"
    );
    assert!(
        h.editor.is_dirty(),
        "failed focus-loss save must keep is_dirty = true"
    );

    // DB still holds old_text
    let check_db = SuStorage::open(&h.db_path).expect("open db");
    assert_eq!(
        check_db.get_block(blk.id).unwrap().unwrap().content,
        old_text
    );
    drop(check_db);

    // Remove the failure trigger and retry focus-loss flush -> must persist and exit cleanly
    raw_conn
        .execute_batch("DROP TRIGGER fail_focus_loss_update;")
        .expect("drop failure trigger");
    drop(raw_conn);

    flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.editor.editing_block_id().is_none() && !h.editor.is_dirty()
        }),
        "after write succeeds, BlockSaved ack must clear dirty and exit inline edit"
    );

    let db_path = h.db_path.clone();
    let tmp_dir = h.tmp_dir.clone();
    drop(h);

    let final_db = SuStorage::open(&db_path).expect("reopen db");
    assert_eq!(
        final_db.get_block(blk.id).unwrap().unwrap().content,
        edited_text
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Defect 3 (P0):
/// An earlier `UpdateBlock` failure for the same block must NOT cancel an in-flight `SplitBlock`;
/// when the split subsequently succeeds, buffered text ("第一句") survives into the new block.
#[test]
fn earlier_update_failure_does_not_cancel_inflight_split_and_preserves_typing() {
    let (mut h, ui_cmd_rx, worker_tx) = HeadlessHarness::new_with_cmd_proxy(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let original = h.state.journal_days()[0].blocks[0].clone();
    let page_name = original.page_name.clone();

    h.editor
        .begin_edit_block(original.id, &page_name, "初始内容");
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");
    while ui_cmd_rx.try_recv().is_ok() {}

    // 1. User edits block and triggers an autosave UpdateBlock
    h.app.send_input(TextCommitted::new("补充").into());
    h.app.try_step().expect("observe edit");
    h.editor.tick_debounce(AUTOSAVE_DEBOUNCE_MS);
    h.app.try_step().expect("dispatch UpdateBlock");

    let update_cmd = ui_cmd_rx.try_recv().expect("UpdateBlock dispatched");
    assert!(matches!(update_cmd, CoreCmd::UpdateBlock { .. }));

    // 2. Before that UpdateBlock finishes, user presses Enter and types "第一句"
    h.app.send_input(enter_key_event());
    h.app.try_step().expect("dispatch SplitBlock");
    let split_cmd = ui_cmd_rx.try_recv().expect("SplitBlock dispatched");
    assert!(matches!(split_cmd, CoreCmd::SplitBlock { .. }));

    h.app.send_input(TextCommitted::new("第一句").into());
    h.app.try_step().expect("buffer 第一句 while split is in flight");
    assert!(h.editor.has_pending_edit_for(original.id));

    // 3. Make the earlier UpdateBlock fail on the real SQLite worker via a trigger
    let raw_conn = rusqlite::Connection::open(&h.db_path).expect("open raw conn");
    raw_conn
        .execute_batch(
            "CREATE TRIGGER fail_earlier_update
             BEFORE UPDATE ON blocks
             BEGIN
                 SELECT RAISE(ABORT, 'transient earlier update error');
             END;",
        )
        .expect("create update failure trigger");

    worker_tx
        .send(update_cmd)
        .expect("forward failing UpdateBlock");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.toast_visible()),
        "earlier UpdateBlock failure must deliver BlockSaveFailed"
    );

    // Crucial invariant: the pending split MUST remain active!
    assert!(
        h.editor.has_pending_edit_for(original.id),
        "earlier UpdateBlock failure must not cancel an in-flight SplitBlock"
    );

    // 4. Clear trigger and let SplitBlock succeed on the real worker
    raw_conn
        .execute_batch("DROP TRIGGER fail_earlier_update;")
        .expect("drop trigger");
    drop(raw_conn);

    worker_tx.send(split_cmd).expect("forward SplitBlock");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.editor
                .editing_block_id()
                .is_some_and(|id| id != original.id)
                && h.editor.pending_focus_block().is_none()
        }),
        "SplitBlock must succeed and focus the new block"
    );

    let new_block_id = h.editor.editing_block_id().expect("new block active");
    assert_eq!(
        h.editor.edit_draft_text(),
        "第一句",
        "buffered 第一句 must survive an earlier UpdateBlock failure"
    );

    flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
    for cmd in ui_cmd_rx.try_iter() {
        worker_tx.send(cmd).expect("forward flush");
    }

    let db_path = h.db_path.clone();
    let tmp_dir = h.tmp_dir.clone();
    drop(worker_tx);
    drop(h);

    let storage = SuStorage::open(&db_path).expect("reopen db");
    assert_eq!(
        storage.get_block(new_block_id).unwrap().unwrap().content,
        "第一句"
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Defect 4 (P0):
/// Typing into a different block while a split is in flight must go into that other block,
/// never routed into the split's new block, and the late `BlockSplit` must not steal focus.
#[test]
fn typing_in_another_block_during_inflight_split_stays_in_target_block() {
    let (mut h, ui_cmd_rx, worker_tx) = HeadlessHarness::new_with_cmd_proxy(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let blocks = h.state.journal_days()[0].blocks.clone();
    assert!(blocks.len() >= 2, "demo journal day has at least two blocks");
    let block_a = blocks[0].clone();
    let block_b = blocks[1].clone();

    // Start editing block A and press Enter (SplitBlock held in proxy)
    h.editor
        .begin_edit_block(block_a.id, &block_a.page_name, "块A原文");
    h.app.try_step().expect("mount editor A");
    h.app.try_step().expect("focus editor A");
    while ui_cmd_rx.try_recv().is_ok() {}

    h.app.send_input(enter_key_event());
    h.app.try_step().expect("dispatch SplitBlock for A");
    let split_cmd = ui_cmd_rx.try_recv().expect("SplitBlock A emitted");
    assert!(matches!(split_cmd, CoreCmd::SplitBlock { .. }));

    // Type "属于A拆分" while still on A, then switch to editing block B
    h.app.send_input(TextCommitted::new("属于A拆分").into());
    h.app.try_step().expect("buffer text for A split");

    flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
    let flush_split_cmds: Vec<CoreCmd> = ui_cmd_rx.try_iter().collect();
    assert!(
        flush_split_cmds
            .iter()
            .any(|c| matches!(c, CoreCmd::FlushPendingEdit { .. })),
        "leaving a pending split with queued input must emit FlushPendingEdit"
    );

    // Begin editing block B and type "写给B" while A's split is STILL in flight
    h.editor
        .begin_edit_block(block_b.id, &block_b.page_name, "块B原文");
    h.app.try_step().expect("mount editor B");
    h.app.try_step().expect("focus editor B");
    assert!(!h.editor.is_buffering_pending_edit());

    h.app.send_input(TextCommitted::new("·写给B").into());
    h.app.try_step().expect("type directly into B");
    assert_eq!(
        h.editor.editing_block_id(),
        Some(block_b.id),
        "must remain editing block B"
    );
    assert_eq!(
        h.editor.edit_draft_text(),
        "块B原文·写给B",
        "typing into block B must land in block B, not into block A's split buffer"
    );

    // Now let A's SplitBlock + FlushPendingEdit complete on the real worker
    worker_tx.send(split_cmd).expect("forward SplitBlock A");
    for cmd in flush_split_cmds {
        worker_tx.send(cmd).expect("forward FlushPendingEdit A");
    }
    // Wait until journal stream reflects the newly created split block
    let initial_len = blocks.len();
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.journal_days()[0].blocks.len() > initial_len
        }),
        "A's split must finish on worker"
    );

    // Late BlockSplit from A must NOT steal focus or overwrite block B's draft!
    assert_eq!(
        h.editor.editing_block_id(),
        Some(block_b.id),
        "late BlockSplit for A must not steal editing focus from block B"
    );
    assert_eq!(
        h.editor.edit_draft_text(),
        "块B原文·写给B",
        "block B's draft must stay intact after A's BlockSplit arrives"
    );

    // Also verify moving directly to another block (without flush_and_exit_editor) clears
    // pending_edit immediately so typing never routes into the previous block's split.
    h.editor.begin_pending_edit(block_a.id, 0);
    assert!(h.editor.has_pending_edit_for(block_a.id));
    h.editor
        .begin_edit_block(block_b.id, &block_b.page_name, "块B原文·写给B");
    assert!(!h.editor.has_pending_edit());
    h.app.try_step().expect("mount editor B after direct switch");
    h.app.try_step().expect("focus editor B after direct switch");

    // Flush B and verify SQLite contains both A's split block ("属于A拆分") and B's edits ("块B原文·写给B")
    h.editor.mark_edited();
    flush_and_exit_editor(&h.bus, &h.editor, &h.suggest);
    for cmd in ui_cmd_rx.try_iter() {
        worker_tx.send(cmd).expect("forward B save");
    }

    let db_path = h.db_path.clone();
    let tmp_dir = h.tmp_dir.clone();
    drop(worker_tx);
    drop(h);

    let storage = SuStorage::open(&db_path).expect("reopen db");
    let view = storage.load_page_view(&block_a.page_name).unwrap();
    let a_pos = view
        .blocks
        .iter()
        .position(|b| b.id == block_a.id)
        .unwrap();
    assert_eq!(view.blocks[a_pos + 1].content, "属于A拆分");
    assert_eq!(
        storage.get_block(block_b.id).unwrap().unwrap().content,
        "块B原文·写给B"
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Defect 5 (P0):
/// When two saves are dispatched in a row for the same block, the first `BlockSaved` ack must
/// keep `is_dirty == true` because its `save_seq` is older than the second edit; only the
/// second ack clears `is_dirty`.
#[test]
fn two_consecutive_saves_keep_dirty_until_second_revision_ack_arrives() {
    let (mut h, ui_cmd_rx, worker_tx) = HeadlessHarness::new_with_cmd_proxy(true);
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks() > 0));

    let blk = h.state.journal_days()[0].blocks[0].clone();
    h.editor
        .begin_edit_block(blk.id, &blk.page_name, "初始");
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");
    while ui_cmd_rx.try_recv().is_ok() {}

    // First edit -> autosave #1 dispatched (held in proxy)
    let _ = h.editor.edit_draft().set_text("第一版");
    h.app.try_step().expect("observe edit 1");
    h.editor.tick_debounce(AUTOSAVE_DEBOUNCE_MS);
    h.app.try_step().expect("dispatch save 1");
    let save_1 = ui_cmd_rx.try_recv().expect("save 1 emitted");
    let seq_1 = match &save_1 {
        CoreCmd::UpdateBlock { save_seq, content, .. } => {
            assert_eq!(content, "第一版");
            save_seq.expect("save 1 has sequence")
        }
        other => panic!("expected UpdateBlock 1, got {other:?}"),
    };

    // Second edit before save #1 ack arrives -> autosave #2 dispatched (held in proxy)
    let _ = h.editor.edit_draft().set_text("第二版");
    h.app.try_step().expect("observe edit 2");
    h.editor.tick_debounce(AUTOSAVE_DEBOUNCE_MS);
    h.app.try_step().expect("dispatch save 2");
    let save_2 = ui_cmd_rx.try_recv().expect("save 2 emitted");
    let seq_2 = match &save_2 {
        CoreCmd::UpdateBlock { save_seq, content, .. } => {
            assert_eq!(content, "第二版");
            save_seq.expect("save 2 has sequence")
        }
        other => panic!("expected UpdateBlock 2, got {other:?}"),
    };
    assert_ne!(seq_1, seq_2, "each edit must carry a distinct save_seq");

    // Forward ONLY save #1 to the real worker and wait for it to commit & journal refresh to land
    worker_tx.send(save_1).expect("forward save 1");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.journal_days()[0]
                .blocks
                .iter()
                .any(|b| b.id == blk.id && b.content == "第一版")
        }),
        "worker must execute save 1 and emit BlockSaved(seq_1)"
    );
    // Drain any remaining frames so BlockSaved(seq_1) has definitely been processed
    h.app.try_step().expect("step after save 1 ack");
    assert!(
        h.editor.is_dirty(),
        "stale save 1 ack must keep is_dirty = true while save 2 is still pending"
    );

    // Forward save #2 -> now matching ack clears is_dirty
    worker_tx.send(save_2).expect("forward save 2");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| !h.editor.is_dirty()),
        "matching save 2 ack must clear is_dirty"
    );

    let db_path = h.db_path.clone();
    let tmp_dir = h.tmp_dir.clone();
    drop(worker_tx);
    drop(h);

    let storage = SuStorage::open(&db_path).expect("reopen db");
    assert_eq!(storage.get_block(blk.id).unwrap().unwrap().content, "第二版");
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Defect 9 (P1):
/// When page 甲 carries alias 乙 and 乙 also has its own canonical page, a late `PageLoaded`
/// for 甲 must NEVER overwrite the currently shown 乙 page (nor populate route 乙 before 乙 loads).
#[test]
fn late_page_loaded_for_page_with_colliding_alias_cannot_overwrite_canonical_page() {
    let mut h = HeadlessHarness::new(false);

    // Seed real SQLite pages: 甲 (with alias 乙) and 乙 (its own canonical page)
    {
        let mut storage = SuStorage::open(&h.db_path).expect("open db");
        storage.create_block("甲", "甲的正文").unwrap();
        storage.create_block("乙", "乙的正文").unwrap();
        let page_a = storage.find_page_by_name("甲").unwrap().unwrap();
        storage
            .update_page_meta(page_a.id, false, &["乙".to_string()])
            .unwrap();
    }

    let real_view_a = SuStorage::open(&h.db_path)
        .unwrap()
        .load_page_view("甲")
        .unwrap();
    assert!(
        real_view_a.shadowed_aliases.iter().any(|s| s == "乙"),
        "real load_page_view(甲) must mark 乙 as a shadowed alias"
    );

    // Case 1: Route is 乙, active_page is not loaded yet; late real PageLoaded(甲) must be rejected
    let _ = h.nav.push(Route::Page("乙".to_string()));
    apply_core_event(
        CoreEvent::PageLoaded(real_view_a.clone()),
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert!(
        h.state.active_page().is_none(),
        "late PageLoaded(甲) must not populate route 乙 when 乙 is a canonical page"
    );

    // Case 2: Load real 乙 via worker, then deliver a late PageLoaded(甲) (both real and synthetic)
    h.bus.send(CoreCmd::LoadPage {
        page_name: "乙".to_string(),
    });
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state
                .active_page()
                .is_some_and(|p| p.page.name == "乙")
        }),
        "canonical page 乙 must load"
    );

    apply_core_event(
        CoreEvent::PageLoaded(real_view_a),
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert_eq!(
        h.state.active_page().map(|p| p.page.name),
        Some("乙".to_string()),
        "late real PageLoaded(甲) must never overwrite canonical 乙"
    );

    // Even a synthetic PageViewData without shadowed_aliases must not overwrite canonical 乙
    apply_core_event(
        CoreEvent::PageLoaded(make_page_view("甲", vec!["乙"])),
        &h.bus,
        &h.state,
        &h.editor,
        &h.suggest,
        &h.nav,
    );
    assert_eq!(
        h.state.active_page().map(|p| p.page.name),
        Some("乙".to_string()),
        "alias-matched PageLoaded must never overwrite an already shown canonical page"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

/// Defect 10 (P1):
/// Renaming a page with `keep_old_as_alias = false` redirects the active route to the new name,
/// and reloading the now-deleted old name never leaves a bogus active page with ID 0 — it clears
/// `active_page` and exposes a clean not-found/empty state instead.
#[test]
fn rename_without_alias_and_reloading_old_name_avoids_id_zero_page() {
    let mut h = HeadlessHarness::new(false);

    let page_id = {
        let mut storage = SuStorage::open(&h.db_path).expect("open db");
        storage.create_block("旧页面", "旧页面里的正文").unwrap();
        storage.find_page_by_name("旧页面").unwrap().unwrap().id
    };

    // Open 旧页面
    open_page(&h.bus, &h.nav, &h.editor, &h.suggest, "旧页面".to_string());
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state
                .active_page()
                .is_some_and(|p| p.page.id == page_id && p.page.name == "旧页面")
        }),
        "旧页面 must load initially with valid id"
    );

    // Rename 旧页面 -> 新页面 with keep_old_as_alias = false
    h.bus.send(CoreCmd::ExecuteRefactor {
        action: RefactorAction::Rename {
            page_id,
            new_name: "新页面".to_string(),
            cascade_children: false,
            keep_old_as_alias: false,
        },
    });
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.nav.top() == Some(Route::Page("新页面".to_string()))
                && h.state
                    .active_page()
                    .is_some_and(|p| p.page.id == page_id && p.page.name == "新页面")
        }),
        "RefactorCompleted must move active route to 新页面 instead of leaving a dead ID 0 page"
    );

    // Explicitly reload the old name 旧页面 (which no longer exists and is not an alias)
    open_page(&h.bus, &h.nav, &h.editor, &h.suggest, "旧页面".to_string());
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.missing_page_name().as_deref() == Some("旧页面")
        }),
        "reloading a removed page name must enter the missing-page empty state"
    );
    assert!(
        h.state.active_page().is_none(),
        "reloading a nonexistent page must not populate active_page with a bogus ID 0 page"
    );

    // Step and render to verify the empty/not-found UI renders cleanly
    h.app.try_step().expect("step missing page view");
    h.app.render().expect("render missing page view");

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn unlinked_mentions_section_hides_when_empty_defaults_collapsed_with_count_and_converts_sequentially() {
    let mut h = HeadlessHarness::new(false);
    let (b1_id, b2_id) = {
        let mut storage = SuStorage::open(&h.db_path).expect("open db");
        storage.ensure_page("安静页面", true).expect("create quiet page");
        let todo_id = storage.ensure_page("TODO", true).expect("create TODO");
        storage
            .update_page_meta(todo_id, true, &["待办".to_string()])
            .expect("set alias");
        let b1 = storage
            .create_block("2026-12-30", "第一条记录里提到待办事项")
            .expect("create b1");
        let b2 = storage
            .create_block("2026-12-29", "第二条记录里也有待办内容")
            .expect("create b2");
        (b1.id, b2.id)
    };

    let find_text_rect = |h: &HeadlessHarness, label: &str| {
        h.app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .filter(|(_, t)| t.resolve(None).as_ref() == label)
            .filter_map(|(ent, _)| h.app.rect_of(ent))
            .next()
    };

    // 1. Page with zero unlinked mentions must never render an empty "未链接提及" section.
    h.open_detail("安静页面");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.unlinked_mentions_page().as_deref() == Some("安静页面")
        }),
        "background unlinked-mention scan must complete for 安静页面"
    );
    h.app.try_step().expect("layout quiet page");
    h.app.render().expect("render quiet page");
    assert!(h.state.unlinked_mentions().is_empty());
    assert!(
        h.app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .filter(|(_, t)| t.resolve(None).starts_with("未链接提及"))
            .filter_map(|(ent, _)| h.app.rect_of(ent))
            .next()
            .is_none(),
        "empty unlinked-mentions section must stay completely hidden"
    );

    // 2. Page with alias mentions discovers count in background while staying collapsed by default.
    h.open_detail("TODO");
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.unlinked_mentions_page().as_deref() == Some("TODO")
                && h.state.unlinked_mentions().len() == 2
        }),
        "background scan must discover both alias mentions for TODO"
    );
    assert!(
        !h.state.unlinked_mentions_open(),
        "unlinked mentions section must default to collapsed even after background discovery"
    );
    h.app.try_step().expect("layout collapsed mentions header");
    h.app.render().expect("render collapsed mentions header");
    assert!(
        find_text_rect(&h, "转为双链").is_none(),
        "convert buttons must stay hidden while unlinked mentions section is collapsed"
    );

    // Expand the collapsed "未链接提及 · 2" header -> shows both mentions immediately.
    let header_rect = find_text_rect(&h, "未链接提及 · 2").expect("collapsed count header visible");
    super::mouse_click(
        &mut h.app,
        header_rect.x + header_rect.w / 2,
        header_rect.y + header_rect.h / 2,
    );
    assert!(h.state.unlinked_mentions_open());
    h.app.try_step().expect("layout expanded mentions");
    h.app.render().expect("render expanded mentions");

    let find_first_convert_btn = |h: &HeadlessHarness| {
        let mut rects: Vec<Rect> = h
            .app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .filter(|(_, t)| t.resolve(None).as_ref() == "转为双链")
            .filter_map(|(ent, _)| h.app.rect_of(ent))
            .collect();
        rects.sort_by_key(|r| r.y);
        rects.into_iter().next()
    };

    // Click the first "转为双链" button -> converts block 1 and refreshes count to 1.
    let first_btn = find_first_convert_btn(&h).expect("first convert button visible");
    super::mouse_click(
        &mut h.app,
        first_btn.x + first_btn.w / 2,
        first_btn.y + first_btn.h / 2,
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.unlinked_mentions().len() == 1
                && h.state
                    .active_page()
                    .is_some_and(|p| p.backlinks.len() == 1)
        }),
        "converting first alias mention must leave exactly 1 unlinked mention and add 1 backlink"
    );
    h.app.try_step().expect("layout remaining mention");
    h.app.render().expect("render remaining mention");

    // Click the remaining "转为双链" button -> converts block 2 and hides the section completely.
    let second_btn = find_first_convert_btn(&h).expect("second convert button visible");
    super::mouse_click(
        &mut h.app,
        second_btn.x + second_btn.w / 2,
        second_btn.y + second_btn.h / 2,
    );
    assert!(
        h.wait_until(Duration::from_secs(5), |h| {
            h.state.unlinked_mentions().is_empty()
                && !h.state.unlinked_mentions_open()
                && h.state
                    .active_page()
                    .is_some_and(|p| p.backlinks.len() == 2)
        }),
        "converting final mention must hide unlinked mentions section and show both backlinks"
    );
    assert!(
        !h.state.toast_visible(),
        "sequential conversions must succeed without stale-mention error toast"
    );

    // 3. Linked references (反向链接) are expanded by default, indent blocks under source page titles,
    //    and collapse via header click.
    h.app.try_step().expect("layout backlinks section");
    h.app.render().expect("render backlinks section");
    assert!(h.state.backlinks_open());
    let bl_header = find_text_rect(&h, "反向链接 · 2").expect("backlinks header visible");
    let source_page_rect = find_text_rect(&h, "2026-12-30").expect("backlink source page heading visible");
    let bl_block_rect = h
        .app
        .world
        .query::<crate::views::rich_text::RichParagraph>()
        .iter()
        .filter_map(|(ent, _)| {
            h.app
                .rect_of(ent)
                .filter(|r| r.y > source_page_rect.y && r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        })
        .min_by_key(|r| r.y)
        .expect("backlink block rendered below source page heading");
    assert!(
        bl_block_rect.x >= source_page_rect.x + Fixed::from_int(14),
        "backlink block ({:?}) must be indented relative to its source page heading ({:?})",
        bl_block_rect.x,
        source_page_rect.x
    );
    super::mouse_click(
        &mut h.app,
        bl_header.x + bl_header.w / 2,
        bl_header.y + bl_header.h / 2,
    );
    assert!(!h.state.backlinks_open());

    let storage = SuStorage::open(&h.db_path).expect("reopen db");
    assert_eq!(
        storage.get_block(b1_id).unwrap().unwrap().content,
        "第一条记录里提到[[TODO|待办]]事项"
    );
    assert_eq!(
        storage.get_block(b2_id).unwrap().unwrap().content,
        "第二条记录里也有[[TODO|待办]]内容"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
