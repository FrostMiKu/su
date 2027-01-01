use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use chrono::{DateTime, Local, NaiveTime, TimeZone};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};

use crate::model::{
    BlockWriteOp, CoreCmd, CoreEvent, JournalPageBundle, journal_day, parse_journal_day_name,
    today_journal_day,
};
use crate::storage::SuStorage;

const DEFAULT_JOURNAL_WINDOW_DAYS: usize = 14;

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

struct BacklinkVisit {
    canonical_page: String,
    retained: BTreeSet<i64>,
}

struct WorkerState {
    loaded_journal_limit: usize,
    loaded_journal_days: BTreeSet<i32>,
    visit: Option<BacklinkVisit>,
}

impl WorkerState {
    fn new() -> Self {
        Self {
            loaded_journal_limit: DEFAULT_JOURNAL_WINDOW_DAYS,
            loaded_journal_days: BTreeSet::new(),
            visit: None,
        }
    }

    fn begin_visit(&mut self, canonical_page: String) {
        self.visit = Some(BacklinkVisit {
            canonical_page,
            retained: BTreeSet::new(),
        });
    }

    fn clear_visit(&mut self) {
        self.visit = None;
    }

    fn retain_blocks(&mut self, canonical_page: String, block_ids: impl IntoIterator<Item = i64>) {
        match &mut self.visit {
            Some(visit) if visit.canonical_page == canonical_page => {
                visit.retained.extend(block_ids);
            }
            _ => {
                let retained: BTreeSet<i64> = block_ids.into_iter().collect();
                self.visit = Some(BacklinkVisit {
                    canonical_page,
                    retained,
                });
            }
        }
    }

    fn retained_for(&self, canonical_page: &str) -> Option<&BTreeSet<i64>> {
        self.visit
            .as_ref()
            .filter(|visit| visit.canonical_page == canonical_page && !visit.retained.is_empty())
            .map(|visit| &visit.retained)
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

/// Wake an idle journal at local midnight, including days with a UTC offset change.
fn until_next_day(now: DateTime<impl TimeZone>) -> Duration {
    now.date_naive()
        .succ_opt()
        .and_then(|day| {
            day.and_time(NaiveTime::MIN)
                .and_local_timezone(now.timezone())
                .earliest()
        })
        .and_then(|midnight| (midnight - now).to_std().ok())
        // Some time zones move the clock forward at midnight.
        .unwrap_or(Duration::from_secs(60))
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
    let mut date = Local::now().date_naive();

    loop {
        let now = Local::now();
        if now.date_naive() != date {
            date = now.date_naive();
            if state
                .loaded_journal_days
                .last()
                .is_some_and(|&day| day != journal_day(date))
            {
                handle_cmd(
                    &mut storage,
                    &mut state,
                    CoreCmd::RefreshJournalDate,
                    &event_tx,
                );
                on_event();
            }
        }
        let cmd = match pending.pop_front() {
            Some(cmd) => cmd,
            None => match cmd_rx.recv_timeout(until_next_day(now)) {
                Ok(cmd) => cmd,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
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
                        | CoreCmd::OpenPage { .. }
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
        CoreCmd::LoadJournalStream { limit_days } => {
            state.clear_visit();
            emit_journal_window(storage, state, event_tx, limit_days);
        }
        CoreCmd::RefreshJournalDate => {
            emit_journal_refresh(storage, state, event_tx);
            emit_sidebar(storage, today_journal_day(), event_tx);
        }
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
        CoreCmd::OpenPage { page_name } => {
            let canonical = storage
                .canonical_page_name(&page_name)
                .unwrap_or_else(|_| page_name.trim().to_string());
            state.begin_visit(canonical);
            emit_page(storage, state, event_tx, &page_name);
        }
        CoreCmd::LoadPage { page_name } => emit_page(storage, state, event_tx, &page_name),
        CoreCmd::FinishExcerpt {
            block_id,
            target_page,
        } => {
            let ids = storage.finish_excerpt(block_id);
            let canonical = storage
                .canonical_page_name(&target_page)
                .unwrap_or_else(|_| target_page.trim().to_string());
            state.retain_blocks(canonical, ids);
            emit_page(storage, state, event_tx, &target_page);
        }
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
                Ok(_) => emit_page_meta_refresh(storage, state, event_tx, trimmed),
                Err(e) => send_err(event_tx, e),
            }
        }
        CoreCmd::DeletePage { page_id } => match storage.delete_page(page_id) {
            Ok((page_name, unwrapped_links)) => {
                let _ = event_tx.send(CoreEvent::PageDeleted {
                    page_id,
                    page_name,
                    unwrapped_links,
                });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::ClearAllData => match storage.clear_all_data() {
            Ok(deleted_pages) => {
                state.loaded_journal_days.clear();
                state.clear_visit();
                let _ = event_tx.send(CoreEvent::AllDataCleared { deleted_pages });
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::TransferBlock {
            from,
            source,
            index,
            to,
            target,
            slot,
        } => match storage.transfer_block(&from, &source, index, &to, &target, slot) {
            Ok(()) => emit_page_refresh(storage, state, event_tx, &to),
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::SaveDocument {
            page_name,
            excerpt,
            expected,
            source,
            sequence,
        } => match storage.save_document(&page_name, excerpt, &expected, &source) {
            Ok(()) => {
                let _ = event_tx.send(CoreEvent::DocumentSaved { sequence });
                emit_page_refresh(storage, state, event_tx, &page_name);
            }
            Err(error) => {
                let _ = event_tx.send(CoreEvent::DocumentSaveFailed {
                    sequence,
                    message: error.to_string(),
                });
            }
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
            Err(e) => {
                send_block_save_failed(event_tx, block_id, BlockWriteOp::Update { save_seq }, e)
            }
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
                let _ = event_tx.send(CoreEvent::BlockSplit {
                    split_id,
                    original_block,
                    new_block,
                    focus_after_create,
                });
                emit_page_refresh(storage, state, event_tx, &pname);
            }
            Err(e) => {
                send_block_save_failed(event_tx, block_id, BlockWriteOp::Split { split_id }, e)
            }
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
                let _ = event_tx.send(CoreEvent::BlocksMerged {
                    edit_id,
                    source_block_id: block_id,
                    block,
                    caret,
                });
                emit_page_refresh(storage, state, event_tx, &page_name);
            }
            Err(e) => {
                send_block_save_failed(event_tx, block_id, BlockWriteOp::Merge { edit_id }, e)
            }
        },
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
        CoreCmd::TogglePagePin { page_name } => match storage.toggle_page_pin(&page_name) {
            Ok(()) => emit_page_meta_refresh(storage, state, event_tx, &page_name),
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::UpdatePageMeta {
            target,
            pinned,
            aliases,
        } => match storage.update_page_meta(target, pinned, &aliases) {
            Ok(page) => {
                let name = page.name.clone();
                let _ = event_tx.send(CoreEvent::PageMetaUpdated { page });
                emit_page_meta_refresh(storage, state, event_tx, &name);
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
        CoreCmd::LoadGraph => {
            let graph = storage.load_graph().map_err(|e| e.to_string());
            let _ = event_tx.send(CoreEvent::GraphLoaded(graph));
        }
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
            Ok(file_count) => {
                let _ = event_tx.send(CoreEvent::ExportCompleted {
                    output_dir,
                    file_count,
                });
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::SeedDemoData => match storage.seed_demo_data() {
            Ok(()) => {
                let _ = event_tx.send(CoreEvent::DemoDataSeeded);
                emit_journal_refresh(storage, state, event_tx);
                emit_sidebar(storage, today_journal_day(), event_tx);
            }
            Err(e) => send_err(event_tx, e),
        },
        CoreCmd::Shutdown => {}
    }
}

fn emit_page_meta_refresh(
    storage: &SuStorage,
    state: &mut WorkerState,
    event_tx: &Sender<CoreEvent>,
    page_name: &str,
) {
    if parse_journal_day_name(page_name).is_some() {
        emit_journal_refresh(storage, state, event_tx);
    }
    emit_page_and_sidebar(storage, state, event_tx, page_name);
}

fn emit_page_refresh(
    storage: &SuStorage,
    state: &mut WorkerState,
    event_tx: &Sender<CoreEvent>,
    page_name: &str,
) {
    emit_journal_refresh(storage, state, event_tx);
    emit_page_and_sidebar(storage, state, event_tx, page_name);
}

fn emit_page(
    storage: &SuStorage,
    state: &WorkerState,
    event_tx: &Sender<CoreEvent>,
    page_name: &str,
) {
    let canonical = storage
        .canonical_page_name(page_name)
        .unwrap_or_else(|_| page_name.trim().to_string());
    let result = match state.retained_for(&canonical) {
        Some(retained) => storage.load_page_view_with_retained(page_name, retained),
        None => storage.load_page_view(page_name),
    };
    match result {
        Ok(data) => {
            let _ = event_tx.send(CoreEvent::PageLoaded(data));
        }
        Err(e) => send_err(event_tx, e),
    }
}

fn emit_page_and_sidebar(
    storage: &SuStorage,
    state: &WorkerState,
    event_tx: &Sender<CoreEvent>,
    page_name: &str,
) {
    emit_page(storage, state, event_tx, page_name);
    emit_sidebar(storage, today_journal_day(), event_tx);
}

fn emit_journal_refresh(
    storage: &SuStorage,
    state: &mut WorkerState,
    event_tx: &Sender<CoreEvent>,
) {
    // Make room for the new day and keep the oldest loaded entry in view.
    let mut limit = state.loaded_journal_limit;
    if let Some(&last) = state.loaded_journal_days.last()
        && last < today_journal_day()
    {
        limit = limit.max(state.loaded_journal_days.len() + 1);
    }
    emit_journal_window(storage, state, event_tx, limit);
}

fn emit_journal_window(
    storage: &SuStorage,
    state: &mut WorkerState,
    event_tx: &Sender<CoreEvent>,
    limit_days: usize,
) {
    match storage.load_journal_stream(limit_days) {
        Ok((days, has_more_older)) => {
            state.record_stream_replace(limit_days, &days);
            let _ = event_tx.send(CoreEvent::JournalStreamLoaded {
                days,
                has_more_older,
                replace: true,
            });
        }
        Err(e) => send_err(event_tx, e),
    }
}

fn emit_sidebar(storage: &SuStorage, focus_day: i32, event_tx: &Sender<CoreEvent>) {
    let day_pages = storage.list_day_linked_pages(focus_day).unwrap_or_default();
    let all_pages = storage.list_all_pages().unwrap_or_default();
    let on_this_day = storage.query_on_this_day(focus_day).unwrap_or_default();
    let recent_refactors = storage.list_recent_refactors().unwrap_or_default();

    let _ = event_tx.send(CoreEvent::SidebarDataLoaded {
        focus_day,
        day_pages,
        all_pages,
        on_this_day,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{format_journal_day, shift_journal_day};

    #[test]
    fn idle_journal_wakes_at_local_midnight() {
        let now = DateTime::parse_from_rfc3339("2026-12-31T23:59:59.750+09:00").unwrap();
        assert_eq!(until_next_day(now), Duration::from_millis(250));
        let midnight = now + Duration::from_millis(250);
        assert_eq!(until_next_day(midnight), Duration::from_secs(86_400));
    }

    #[test]
    fn refreshing_the_date_keeps_the_oldest_loaded_journal_and_the_page_visit() {
        let today = today_journal_day();
        let yesterday = shift_journal_day(today, -1);
        let oldest = shift_journal_day(today, -2);
        let mut storage = SuStorage::open_in_memory().unwrap();
        for day in [yesterday, oldest] {
            storage
                .create_block(&format_journal_day(day), "日记")
                .unwrap();
        }
        let mut state = WorkerState::new();
        let (previous, _) = storage.load_more_older_days(today, 2).unwrap();
        state.record_stream_replace(2, &previous);
        state.retain_blocks("读书".into(), [12]);
        let (send, events) = unbounded();
        handle_cmd(&mut storage, &mut state, CoreCmd::RefreshJournalDate, &send);

        let CoreEvent::JournalStreamLoaded {
            days,
            has_more_older,
            ..
        } = events.try_recv().unwrap()
        else {
            panic!("expected a journal refresh");
        };
        let dates: Vec<_> = days.iter().filter_map(|day| day.page.journal_day).collect();
        assert_eq!(dates, [today, yesterday, oldest]);
        assert!(!has_more_older);
        assert!(
            matches!(events.try_recv(), Ok(CoreEvent::SidebarDataLoaded { focus_day, .. }) if focus_day == today)
        );
        assert!(
            state
                .retained_for("读书")
                .is_some_and(|ids| ids.contains(&12))
        );
    }
}
