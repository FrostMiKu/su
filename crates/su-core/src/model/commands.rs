use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{
    Block, DaySummary, JournalPageBundle, Page, PageGraph, PageViewData, SearchHit, SuggestItem, SuggestMode,
    UnlinkedMention,
};

/// Strategy when globally deleting links to a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeleteMode {
    /// Unwrap syntax and keep readable text:
    /// `[[老王]]` -> `老王`, `[[老王|老同学]]` -> `老同学`, `#失眠` -> `失眠`.
    UnwrapText,
    /// For hashtags, remove the tag text and clean up surrounding horizontal whitespace;
    /// WikiLinks still unwrap cleanly to preserve sentence prose.
    RemoveHashtagAndSpaces,
}

/// Global refactor operation request targeting a `Page`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefactorAction {
    Rename {
        page_id: i64,
        new_name: String,
        cascade_children: bool,
        keep_old_as_alias: bool,
    },
    Merge {
        source_page_id: i64,
        target_page_id: i64,
        keep_old_as_alias: bool,
    },
    DeleteLinks {
        page_id: i64,
        mode: DeleteMode,
    },
}

/// Preview stats shown before user confirms a global refactor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefactorPreview {
    pub summary: String,
    pub affected_blocks: usize,
    pub affected_occurrences: usize,
    pub is_collision: bool,
    pub collision_target_id: Option<i64>,
    pub collision_target_name: Option<String>,
    pub affected_children: Vec<String>,
}

/// Result emitted after a global refactor commits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefactorResult {
    pub log_id: i64,
    pub summary: String,
    pub affected_blocks: usize,
    pub affected_occurrences: usize,
    pub renamed_from: Option<String>,
    pub renamed_to: Option<String>,
}

/// Identifies which block write command failed in `CoreEvent::BlockSaveFailed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockWriteOp {
    Update { save_seq: Option<u64> },
    Split { split_id: u64 },
    Merge { edit_id: u64 },
}

/// Metadata for a stored undo snapshot in `refactor_log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefactorLogEntry {
    pub id: i64,
    pub created_at: i64,
    pub summary: String,
}

/// Direction in the document order of a single page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockDirection {
    Previous,
    Next,
}

/// Commands sent from UI thread to `su-core` background worker.
#[derive(Debug, Clone)]
pub enum CoreCmd {
    TransferBlock {
        from: String,
        source: String,
        index: usize,
        to: String,
        target: String,
        slot: usize,
    },
    SaveDocument {
        page_name: String,
        excerpt: Option<i64>,
        expected: String,
        source: String,
        sequence: u64,
    },
    FinishExcerpt {
        block_id: i64,
        target_page: String,
    },
    LoadJournalStream {
        limit_days: usize,
    },
    LoadMoreOlderDays {
        before_day: i32,
        limit_days: usize,
    },
    /// Begin a new visit to `page_name`, clearing any retained backlink blocks
    /// from an earlier page visit.
    OpenPage {
        page_name: String,
    },
    /// Refresh `page_name` within the active page visit.
    LoadPage {
        page_name: String,
    },
    LoadUnlinkedMentions {
        page_name: String,
    },
    CreatePage {
        page_name: String,
    },
    DeletePage {
        page_id: i64,
    },
    ClearAllData,
    CreateBlock {
        page_name: String,
        after_block_id: Option<i64>,
        content: String,
        focus_after_create: bool,
    },
    UpdateBlock {
        block_id: i64,
        content: String,
        save_seq: Option<u64>,
    },
    /// Atomically update `block_id` to `left_content` and insert a new block
    /// containing `right_content` immediately after it in sort order.
    SplitBlock {
        split_id: u64,
        block_id: i64,
        left_content: String,
        right_content: String,
        focus_after_create: bool,
    },
    /// Join the live draft with its expected neighbor in document order.
    MergeBlocks {
        edit_id: u64,
        block_id: i64,
        neighbor_id: i64,
        direction: BlockDirection,
        content: String,
    },
    DeleteBlock {
        block_id: i64,
    },
    /// Move `block_id` into `target_page_name` immediately after `after_block_id`
    /// (`None` places it at the very top of `target_page_name`).
    MoveBlock {
        block_id: i64,
        target_page_name: String,
        after_block_id: Option<i64>,
    },
    QuerySuggest {
        request_id: u64,
        mode: SuggestMode,
        query: String,
        limit: usize,
    },
    TogglePagePin { page_name: String },
    UpdatePageMeta {
        page_id: i64,
        pinned: bool,
        aliases: Vec<String>,
    },
    ConvertUnlinkedMention {
        block_id: i64,
        byte_start: usize,
        byte_end: usize,
        matched_text: String,
        target_page_name: String,
    },
    SearchBlocks {
        request_id: u64,
        query: String,
        limit: usize,
    },
    LoadGraph,
    LoadSidebarData {
        focus_day: i32,
    },
    PreviewRefactor {
        action: RefactorAction,
    },
    ExecuteRefactor {
        action: RefactorAction,
    },
    UndoRefactor {
        log_id: Option<i64>,
    },
    ExportMarkdown {
        output_dir: PathBuf,
    },
    SeedDemoData,
    Shutdown,
}

/// Events sent from `su-core` background worker back to UI thread.
#[derive(Debug, Clone)]
pub enum CoreEvent {
    DocumentSaved {
        sequence: u64,
    },
    DocumentSaveFailed {
        sequence: u64,
        message: String,
    },
    JournalStreamLoaded {
        days: Vec<JournalPageBundle>,
        has_more_older: bool,
        replace: bool,
    },
    PageLoaded(PageViewData),
    UnlinkedMentionsLoaded {
        page_name: String,
        mentions: Vec<UnlinkedMention>,
    },
    BlockSaved {
        block: Block,
        is_new: bool,
        focus_after_create: bool,
        save_seq: Option<u64>,
    },
    /// Emitted when `CoreCmd::SplitBlock` commits both halves atomically.
    BlockSplit {
        split_id: u64,
        original_block: Block,
        new_block: Block,
        focus_after_create: bool,
    },
    BlocksMerged {
        edit_id: u64,
        source_block_id: i64,
        block: Block,
        caret: usize,
    },
    /// Emitted when a block write fails.
    BlockSaveFailed {
        block_id: i64,
        op: BlockWriteOp,
        message: String,
    },
    BlockDeleted {
        block_id: i64,
        page_name: String,
    },
    SuggestResult {
        request_id: u64,
        mode: SuggestMode,
        items: Vec<SuggestItem>,
    },
    PageMetaUpdated {
        page: Page,
    },
    SearchResults {
        request_id: u64,
        query: String,
        hits: Vec<SearchHit>,
    },
    GraphLoaded(Result<PageGraph, String>),
    SidebarDataLoaded {
        focus_day: i32,
        day_pages: Vec<Page>,
        all_pages: Vec<Page>,
        on_this_day: Vec<Block>,
        active_days: Vec<DaySummary>,
        recent_refactors: Vec<RefactorLogEntry>,
    },
    RefactorPreviewReady {
        action: RefactorAction,
        preview: RefactorPreview,
    },
    RefactorCompleted {
        result: RefactorResult,
    },
    RefactorUndone {
        summary: String,
    },
    ExportCompleted {
        output_dir: PathBuf,
        file_count: usize,
        block_count: usize,
    },
    DemoDataSeeded {
        block_count: usize,
    },
    PageDeleted {
        page_id: i64,
        page_name: String,
        deleted_blocks: usize,
        unwrapped_links: usize,
    },
    AllDataCleared {
        deleted_pages: usize,
        deleted_blocks: usize,
    },
    Error {
        message: String,
    },
}
