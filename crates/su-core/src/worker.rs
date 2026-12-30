use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::thread::{self, JoinHandle};

use crossbeam_channel::{Receiver, Sender, unbounded};

use crate::model::{Block, BlockWriteOp, CoreCmd, CoreEvent, JournalPageBundle, today_journal_day};
use crate::storage::SuStorage;

const DEFAULT_JOURNAL_WINDOW_DAYS: usize = 14;
const MAX_TRACKED_EDIT_RESULTS: usize = 64;

/// Handle held by the UI thread to communicate asynchronously with the `su-core` worker thread.
pub struct SuWorkerHandle {
    pub cmd_tx: Sender<CoreCmd>,
    pub event_rx: Receiver<CoreEvent>,
    join_handle: Option<JoinHandle<()>>,
}

impl SuWorkerHandle {
    /// Spawn the dedicated background worker thread that owns the SQLite connection.
    pub fn spawn(db_path: PathBuf) -> Self {
        Self::spawn_with_wake(db_path, || {})
    }

    /// Spawn the worker thread with a wakeup callback invoked whenever an event is emitted
    /// (e.g. waking a sleeping `SoftbufferHost` event loop).
    pub fn spawn_with_wake(db_path: PathBuf, on_event: impl Fn() + Send + 'static) -> Self {
        let (cmd_tx, cmd_rx) = unbounded::<CoreCmd>();
        let (event_tx, event_rx) = unbounded::<CoreEvent>();

        let join_handle = thread::Builder::new()
            .name("su-core-worker".to_string())
            .spawn(move || {
                run_worker_loop(db_path, cmd_rx, event_tx, on_event);
            })
            .expect("failed to spawn su-core worker thread");

        Self {
            cmd_tx,
            event_rx,
            join_handle: Some(join_handle),
        }
    }

    pub fn send(&self, cmd: CoreCmd) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn try_recv(&self) -> Option<CoreEvent> {
        self.event_rx.try_recv().ok()
    }
}

impl Drop for SuWorkerHandle {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(CoreCmd::Shutdown);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

struct EditResult {
    edit_id: u64,
    block_id: i64,
    content: String,
    caret: usize,
}

struct WorkerState {
    loaded_journal_limit: usize,
    loaded_journal_days: BTreeSet<i32>,
    completed_edits: VecDeque<EditResult>,
}

impl WorkerState {
    fn new() -> Self {
        Self {
            loaded_journal_limit: DEFAULT_JOURNAL_WINDOW_DAYS,
            loaded_journal_days: BTreeSet::new(),
            completed_edits: VecDeque::new(),
        }
    }

    fn record_edit_result(&mut self, edit_id: u64, block: &Block, caret: usize) {
        self.completed_edits.retain(|edit| edit.edit_id != edit_id);
        self.completed_edits.push_back(EditResult {
            edit_id,
            block_id: block.id,
            content: block.content.clone(),
            caret,
        });
        while self.completed_edits.len() > MAX_TRACKED_EDIT_RESULTS {
            self.completed_edits.pop_front();
        }
    }

    fn take_edit_result(&mut self, edit_id: u64) -> Option<EditResult> {
        let pos = self.completed_edits.iter().position(|edit| edit.edit_id == edit_id)?;
        self.completed_edits.remove(pos)
    }

    fn record_stream_replace(&mut self, limit_days: usize, days: &[JournalPageBundle]) {
        self.loaded_journal_days = days.iter().filter_map(|d| d.page.journal_day).collect();
        self.loaded_journal_limit = limit_days.max(self.loaded_journal_days.len()).max(1);
    }

    fn record_stream_append(&mut self, days: &[JournalPageBundle]) {
        let mut newly_added = 0usize;
        for bundle in days {
            if let Some(day) = bundle.page.journal_day
                && self.loaded_journal_days.insert(day)
            {
                newly_added += 1;
            }
        }
        if newly_added > 0 {
            self.loaded_journal_limit = self
                .loaded_journal_limit
                .saturating_add(newly_added)
                .max(self.loaded_journal_days.len());
        }
    }
}

fn run_worker_loop(
    db_path: PathBuf,
    cmd_rx: Receiver<CoreCmd>,
    event_tx: Sender<CoreEvent>,
    on_event: impl Fn(),
) {
    let mut storage = match SuStorage::open(&db_path) {
        Ok(s) => s,
        Err(err) => {
            let _ = event_tx.send(CoreEvent::Error {
                message: format!("无法打开数据库: {err}"),
            });
            on_event();
            return;
        }
    };

    let mut state = WorkerState::new();
    let mut pending: VecDeque<CoreCmd> = VecDeque::new();

    loop {
        let cmd = match pending.pop_front() {
            Some(cmd) => cmd,
            None => match cmd_rx.recv() {
                Ok(cmd) => cmd,
                Err(_) => break,
            },
        };
        if matches!(cmd, CoreCmd::Shutdown) {
            break;
        }
        // Coalesce stale background unlinked-mention scans when newer navigation or mention
        // requests are already queued.
        if matches!(cmd, CoreCmd::LoadUnlinkedMentions { .. }) {
            while let Ok(next) = cmd_rx.try_recv() {
                pending.push_back(next);
            }
            let superseded = pending.iter().any(|queued| {
                matches!(
                    queued,
                    CoreCmd::Shutdown
                        | CoreCmd::LoadPage { .. }
                        | CoreCmd::LoadUnlinkedMentions { .. }
                )
            });
            if superseded {
                continue;
            }
        }
        handle_cmd(&mut storage, &mut state, cmd, &event_tx);
        on_event();
    }
}

fn handle_cmd(
    storage: &mut SuStorage,
    state: &mut WorkerState,
    cmd: CoreCmd,
    event_tx: &Sender<CoreEvent>,
) {
    match cmd {
        CoreCmd::LoadJournalStream { limit_days } => match storage.load_journal_stream(limit_days) {
            Ok((days, has_more_older)) => {
                state.record_stream_replace(limit_days, &days);
                let _ = event_tx.send(CoreEvent::JournalStreamLoaded {
                    days,
                    has_more_older,
                    replace: true,
                });
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::LoadMoreOlderDays {
            before_day,
            limit_days,
        } => match storage.load_more_older_days(before_day, limit_days) {
            Ok((days, has_more_older)) => {
                state.record_stream_append(&days);
                let _ = event_tx.send(CoreEvent::JournalStreamLoaded {
                    days,
                    has_more_older,
                    replace: false,
                });
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::LoadPage { page_name } => match storage.load_page_view(&page_name) {
            Ok(data) => {
                let _ = event_tx.send(CoreEvent::PageLoaded(data));
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::LoadUnlinkedMentions { page_name } => {
            match storage.load_unlinked_mentions(&page_name) {
                Ok((canonical_name, mentions)) => {
                    let _ = event_tx.send(CoreEvent::UnlinkedMentionsLoaded {
                        page_name: canonical_name,
                        mentions,
                    });
                }
                Err(e) => send_err(event_tx, e),
            }
        }
        CoreCmd::CreatePage { page_name } => {
            let trimmed = page_name.trim();
            if trimmed.is_empty() {
                return;
            }
            match storage.ensure_page(trimmed, true) {
                Ok(_) => {
                    if let Ok(data) = storage.load_page_view(trimmed) {
                        let _ = event_tx.send(CoreEvent::PageLoaded(data));
                    }
                    emit_sidebar(storage, today_journal_day(), event_tx);
                }
                Err(e) => send_err(event_tx, e),
            }
        }
        CoreCmd::DeletePage { page_id } => match storage.delete_page(page_id) {
            Ok((page_name, deleted_blocks, unwrapped_links)) => {
                let _ = event_tx.send(CoreEvent::PageDeleted {
                    page_id,
                    page_name,
                    deleted_blocks,
                    unwrapped_links,
                });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::ClearAllData => match storage.clear_all_data() {
            Ok((deleted_pages, deleted_blocks)) => {
                state.loaded_journal_days.clear();
                state.completed_edits.clear();
                let _ = event_tx.send(CoreEvent::AllDataCleared {
                    deleted_pages,
                    deleted_blocks,
                });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::CreateBlock {
            page_name,
            after_block_id,
            content,
            focus_after_create,
        } => match storage.create_block_after(&page_name, after_block_id, &content) {
            Ok(block) => {
                let pname = block.page_name.clone();
                let _ = event_tx.send(CoreEvent::BlockSaved {
                    block,
                    is_new: true,
                    focus_after_create,
                    save_seq: None,
                });
                emit_page_refresh(storage, state, event_tx, &pname);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::UpdateBlock {
            block_id,
            content,
            save_seq,
        } => match storage.update_block(block_id, &content) {
            Ok(block) => {
                let _ = event_tx.send(CoreEvent::BlockSaved {
                    block,
                    is_new: false,
                    focus_after_create: false,
                    save_seq,
                });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_block_save_failed(
                event_tx,
                block_id,
                BlockWriteOp::Update { save_seq },
                e,
            ),
        },
        CoreCmd::SplitBlock {
            split_id,
            block_id,
            left_content,
            right_content,
            focus_after_create,
        } => match storage.split_block(block_id, &left_content, &right_content) {
            Ok((original_block, new_block)) => {
                let pname = new_block.page_name.clone();
                state.record_edit_result(split_id, &new_block, 0);
                let _ = event_tx.send(CoreEvent::BlockSplit {
                    split_id,
                    original_block,
                    new_block,
                    focus_after_create,
                });
                emit_page_refresh(storage, state, event_tx, &pname);
            }
            Err(e) => send_block_save_failed(
                event_tx,
                block_id,
                BlockWriteOp::Split { split_id },
                e,
            ),
        },
        CoreCmd::MergeBlocks {
            edit_id,
            block_id,
            neighbor_id,
            direction,
            content,
        } => match storage.merge_blocks(block_id, neighbor_id, direction, &content) {
            Ok((block, caret)) => {
                let page_name = block.page_name.clone();
                state.record_edit_result(edit_id, &block, caret);
                let _ = event_tx.send(CoreEvent::BlocksMerged {
                    edit_id,
                    source_block_id: block_id,
                    block,
                    caret,
                });
                emit_page_refresh(storage, state, event_tx, &page_name);
            }
            Err(e) => send_block_save_failed(event_tx, block_id, BlockWriteOp::Merge { edit_id }, e),
        },
        CoreCmd::FlushPendingEdit { edit_id, text } => {
            if let Some(mut result) = state.take_edit_result(edit_id) {
                result.content.insert_str(result.caret, &text);
                match storage.update_block(result.block_id, &result.content) {
                    Ok(block) => {
                        let pname = block.page_name.clone();
                        let _ = event_tx.send(CoreEvent::BlockSaved {
                            block,
                            is_new: false,
                            focus_after_create: false,
                            save_seq: None,
                        });
                        emit_page_refresh(storage, state, event_tx, &pname);
                    }
                    Err(e) => send_block_save_failed(
                        event_tx,
                        result.block_id,
                        BlockWriteOp::Update { save_seq: None },
                        e,
                    ),
                }
            }
        }
        CoreCmd::DeleteBlock { block_id } => match storage.delete_block(block_id) {
            Ok(Some(page_name)) => {
                let _ = event_tx.send(CoreEvent::BlockDeleted {
                    block_id,
                    page_name,
                });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Ok(None) => {}
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::MoveBlock {
            block_id,
            target_page_name,
            after_block_id,
        } => match storage.move_block(block_id, &target_page_name, after_block_id) {
            Ok(true) => {
                emit_page_refresh(storage, state, event_tx, &target_page_name);
            }
            Ok(false) => {}
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::QuerySuggest {
            request_id,
            mode,
            query,
            limit,
        } => match storage.query_suggest(mode, &query, limit) {
            Ok(items) => {
                let _ = event_tx.send(CoreEvent::SuggestResult {
                    request_id,
                    mode,
                    items,
                });
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::UpdatePageMeta {
            page_id,
            pinned,
            aliases,
        } => match storage.update_page_meta(page_id, pinned, &aliases) {
            Ok(page) => {
                let name = page.name.clone();
                let _ = event_tx.send(CoreEvent::PageMetaUpdated { page });
                if let Ok(data) = storage.load_page_view(&name) {
                    let _ = event_tx.send(CoreEvent::PageLoaded(data));
                }
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::ConvertUnlinkedMention {
            block_id,
            byte_start,
            byte_end,
            matched_text,
            target_page_name,
        } => match storage.convert_unlinked_mention(
            block_id,
            byte_start,
            byte_end,
            &matched_text,
            &target_page_name,
        ) {
            Ok(block) => {
                let _ = event_tx.send(CoreEvent::BlockSaved {
                    block,
                    is_new: false,
                    focus_after_create: false,
                    save_seq: None,
                });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_block_save_failed(
                event_tx,
                block_id,
                BlockWriteOp::Update { save_seq: None },
                e,
            ),
        },
        CoreCmd::SearchBlocks {
            request_id,
            query,
            limit,
        } => match storage.search_blocks(&query, limit) {
            Ok(hits) => {
                let _ = event_tx.send(CoreEvent::SearchResults {
                    request_id,
                    query,
                    hits,
                });
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::LoadSidebarData { focus_day } => {
            emit_sidebar(storage, focus_day, event_tx);
        }
        CoreCmd::PreviewRefactor { action } => match storage.preview_refactor(&action) {
            Ok(preview) => {
                let _ = event_tx.send(CoreEvent::RefactorPreviewReady { action, preview });
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::ExecuteRefactor { action } => match storage.execute_refactor(&action) {
            Ok(result) => {
                let _ = event_tx.send(CoreEvent::RefactorCompleted { result });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::UndoRefactor { log_id } => match storage.undo_refactor(log_id) {
            Ok(summary) => {
                let _ = event_tx.send(CoreEvent::RefactorUndone { summary });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::ExportMarkdown { output_dir } => match storage.export_markdown(&output_dir) {
            Ok((file_count, block_count)) => {
                let _ = event_tx.send(CoreEvent::ExportCompleted {
                    output_dir,
                    file_count,
                    block_count,
                });
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::SeedDemoData => match storage.seed_demo_data() {
            Ok(block_count) => {
                let _ = event_tx.send(CoreEvent::DemoDataSeeded { block_count });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::Shutdown => {}
    }
}

fn emit_page_refresh(
    storage: &mut SuStorage,
    state: &mut WorkerState,
    event_tx: &Sender<CoreEvent>,
    page_name: &str,
) {
    emit_journal_refresh(storage, state, event_tx);
    if let Ok(data) = storage.load_page_view(page_name) {
        let _ = event_tx.send(CoreEvent::PageLoaded(data));
    }
    emit_sidebar(storage, today_journal_day(), event_tx);
}

fn emit_journal_refresh(
    storage: &mut SuStorage,
    state: &mut WorkerState,
    event_tx: &Sender<CoreEvent>,
) {
    let limit = state.loaded_journal_limit;
    if let Ok((days, has_more_older)) = storage.load_journal_stream(limit) {
        state.loaded_journal_days = days.iter().filter_map(|d| d.page.journal_day).collect();
        let _ = event_tx.send(CoreEvent::JournalStreamLoaded {
            days,
            has_more_older,
            replace: true,
        });
    }
}

fn emit_sidebar(storage: &SuStorage, focus_day: i32, event_tx: &Sender<CoreEvent>) {
    let day_pages = storage.list_day_linked_pages(focus_day).unwrap_or_default();
    let all_pages = storage.list_all_pages().unwrap_or_default();
    let on_this_day = storage.query_on_this_day(focus_day).unwrap_or_default();
    let active_days = storage.list_active_days(60).unwrap_or_default();
    let recent_refactors = storage.list_recent_refactors().unwrap_or_default();

    let _ = event_tx.send(CoreEvent::SidebarDataLoaded {
        focus_day,
        day_pages,
        all_pages,
        on_this_day,
        active_days,
        recent_refactors,
    });
}

fn send_block_save_failed(
    event_tx: &Sender<CoreEvent>,
    block_id: i64,
    op: BlockWriteOp,
    err: impl std::fmt::Display,
) {
    let _ = event_tx.send(CoreEvent::BlockSaveFailed {
        block_id,
        op,
        message: err.to_string(),
    });
}

fn send_err(event_tx: &Sender<CoreEvent>, err: impl std::fmt::Display) {
    let _ = event_tx.send(CoreEvent::Error {
        message: err.to_string(),
    });
}
