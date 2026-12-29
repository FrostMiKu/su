use std::path::PathBuf;
use std::thread::{self, JoinHandle};

use crossbeam_channel::{Receiver, Sender, unbounded};

use crate::model::{CoreCmd, CoreEvent, today_journal_day};
use crate::storage::SuStorage;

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

    while let Ok(cmd) = cmd_rx.recv() {
        if matches!(cmd, CoreCmd::Shutdown) {
            break;
        }
        handle_cmd(&mut storage, cmd, &event_tx);
        on_event();
    }
}

fn handle_cmd(storage: &mut SuStorage, cmd: CoreCmd, event_tx: &Sender<CoreEvent>) {
    match cmd {
        CoreCmd::LoadJournalStream { limit_days } => match storage.load_journal_stream(limit_days) {
            Ok((days, has_more_older)) => {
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
                });
                emit_journal_refresh(storage, event_tx);
                if let Ok(data) = storage.load_page_view(&pname) {
                    let _ = event_tx.send(CoreEvent::PageLoaded(data));
                }
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::UpdateBlock { block_id, content } => {
            match storage.update_block(block_id, &content) {
                Ok(block) => {
                    let _ = event_tx.send(CoreEvent::BlockSaved {
                        block,
                        is_new: false,
                        focus_after_create: false,
                    });
                    emit_journal_refresh(storage, event_tx);
                    emit_sidebar(storage, today_journal_day(), event_tx);
                }
                Err(e) => send_err(event_tx, e),
            }
        }
        CoreCmd::DeleteBlock { block_id } => match storage.delete_block(block_id) {
            Ok(Some(page_name)) => {
                let _ = event_tx.send(CoreEvent::BlockDeleted {
                    block_id,
                    page_name,
                });
                emit_journal_refresh(storage, event_tx);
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
                emit_journal_refresh(storage, event_tx);
                if let Ok(data) = storage.load_page_view(&target_page_name) {
                    let _ = event_tx.send(CoreEvent::PageLoaded(data));
                }
                emit_sidebar(storage, today_journal_day(), event_tx);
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
            target_page_name,
        } => match storage.convert_unlinked_mention(
            block_id,
            byte_start,
            byte_end,
            &target_page_name,
        ) {
            Ok(block) => {
                let _ = event_tx.send(CoreEvent::BlockSaved {
                    block,
                    is_new: false,
                    focus_after_create: false,
                });
                emit_journal_refresh(storage, event_tx);
                if let Ok(data) = storage.load_page_view(&target_page_name) {
                    let _ = event_tx.send(CoreEvent::PageLoaded(data));
                }
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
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
                emit_journal_refresh(storage, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::UndoRefactor { log_id } => match storage.undo_refactor(log_id) {
            Ok(summary) => {
                let _ = event_tx.send(CoreEvent::RefactorUndone { summary });
                emit_journal_refresh(storage, event_tx);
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
                emit_journal_refresh(storage, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::Shutdown => {}
    }
}

fn emit_journal_refresh(storage: &mut SuStorage, event_tx: &Sender<CoreEvent>) {
    if let Ok((days, has_more_older)) = storage.load_journal_stream(14) {
        let _ = event_tx.send(CoreEvent::JournalStreamLoaded {
            days,
            has_more_older,
            replace: true,
        });
    }
}

fn emit_sidebar(storage: &SuStorage, focus_day: i32, event_tx: &Sender<CoreEvent>) {
    let day_pages = storage.list_day_linked_pages(focus_day).unwrap_or_default();
    let tag_tree = storage.build_tag_tree().unwrap_or_default();
    let all_pages = storage.list_all_pages().unwrap_or_default();
    let on_this_day = storage.query_on_this_day(focus_day).unwrap_or_default();
    let active_days = storage.list_active_days(60).unwrap_or_default();
    let recent_refactors = storage.list_recent_refactors().unwrap_or_default();

    let _ = event_tx.send(CoreEvent::SidebarDataLoaded {
        focus_day,
        day_pages,
        tag_tree,
        all_pages,
        on_this_day,
        active_days,
        recent_refactors,
    });
}

fn send_err(event_tx: &Sender<CoreEvent>, err: impl std::fmt::Display) {
    let _ = event_tx.send(CoreEvent::Error {
        message: err.to_string(),
    });
}
