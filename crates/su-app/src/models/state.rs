use su_core::model::{
    Block, DaySummary, JournalPageBundle, Page, PageViewData, RefactorAction, RefactorLogEntry,
    RefactorPreview, SearchHit, TagTreeNode, today_journal_day,
};
use mirui::core::history::HistoryLimits;
use mirui::core::model::ModelList;
use mirui::prelude::*;
use mirui::ui::widgets::TextDocument;
use mirui::ui::widgets::recipes::ToastTone;
use mirui::ui::widgets::tree_view::{TreeNavAction, TreeNodeId, TreeProjection};

use crate::models::items::{
    CalendarDayItem, OnThisDayItem, PageRowItem, SearchHitItem, TagRowItem, TagTreeStore,
};

/// Unified application state across the Journal stream, standalone Pages, Sidebar, Search, and Refactors.
#[model]
pub struct AppState {
    #[observe]
    pub journal_days: Vec<JournalPageBundle>,
    #[observe]
    pub has_more_older: bool,

    #[observe]
    pub active_page: Option<PageViewData>,
    #[observe]
    pub page_settings_open: bool,

    pub search_hits: model!(owned ModelList<SearchHitItem>),
    #[observe]
    pub search_hits_len: usize,
    pub search_query: model!(owned TextDocument),
    pub last_search_revision: u64,
    pub search_request_seq: u64,

    pub new_page_input: model!(owned TextDocument),

    pub day_pages: model!(owned ModelList<PageRowItem>),
    #[observe]
    pub day_pages_len: usize,
    pub all_pages: model!(owned ModelList<PageRowItem>),
    #[observe]
    pub all_pages_len: usize,
    pub tag_rows: model!(owned ModelList<TagRowItem>),
    #[observe]
    pub tag_rows_len: usize,
    tag_tree_store: TagTreeStore,
    tag_projection: TreeProjection,

    #[observe]
    pub focus_day: i32,
    pub on_this_day: model!(owned ModelList<OnThisDayItem>),
    #[observe]
    pub on_this_day_len: usize,
    pub active_days: model!(owned ModelList<CalendarDayItem>),
    #[observe]
    pub active_days_len: usize,
    #[observe]
    pub recent_refactors: Vec<RefactorLogEntry>,

    pub page_aliases_doc: model!(owned TextDocument),
    pub rename_input_doc: model!(owned TextDocument),
    #[observe]
    pub cascade_children: bool,
    #[observe]
    pub keep_old_as_alias: bool,

    #[observe]
    pub pending_refactor: Option<(RefactorAction, RefactorPreview)>,

    #[observe]
    pub toast_visible: bool,
    #[observe]
    pub toast_message: String,
    #[observe]
    pub toast_tone: ToastTone,
    #[observe]
    pub toast_undo_log_id: Option<i64>,
    pub toast_remaining_ms: u32,
}

impl Default for AppState {
    fn default() -> Self {
        let mut search_query = TextDocument::new();
        let _ = search_query.set_capacity(512);
        search_query.enable_history(HistoryLimits::EDITOR_DEFAULT);
        let mut new_page_input = TextDocument::new();
        let _ = new_page_input.set_capacity(256);
        new_page_input.enable_history(HistoryLimits::EDITOR_DEFAULT);
        let mut page_aliases_doc = TextDocument::new();
        let _ = page_aliases_doc.set_capacity(1024);
        page_aliases_doc.enable_history(HistoryLimits::EDITOR_DEFAULT);
        let mut rename_input_doc = TextDocument::new();
        let _ = rename_input_doc.set_capacity(512);
        rename_input_doc.enable_history(HistoryLimits::EDITOR_DEFAULT);

        Self {
            journal_days: Vec::new(),
            has_more_older: false,
            active_page: None,
            page_settings_open: false,
            search_hits: ModelList::with_capacity(256).into(),
            search_hits_len: 0,
            search_query: search_query.into(),
            last_search_revision: 0,
            search_request_seq: 0,
            new_page_input: new_page_input.into(),
            day_pages: ModelList::with_capacity(128).into(),
            day_pages_len: 0,
            all_pages: ModelList::with_capacity(2048).into(),
            all_pages_len: 0,
            tag_rows: ModelList::with_capacity(1024).into(),
            tag_rows_len: 0,
            tag_tree_store: TagTreeStore::default(),
            tag_projection: TreeProjection::with_capacity(256),
            focus_day: today_journal_day(),
            on_this_day: ModelList::with_capacity(128).into(),
            on_this_day_len: 0,
            active_days: ModelList::with_capacity(128).into(),
            active_days_len: 0,
            recent_refactors: Vec::new(),
            page_aliases_doc: page_aliases_doc.into(),
            rename_input_doc: rename_input_doc.into(),
            cascade_children: true,
            keep_old_as_alias: true,
            pending_refactor: None,
            toast_visible: false,
            toast_message: String::new(),
            toast_tone: ToastTone::Info,
            toast_undo_log_id: None,
            toast_remaining_ms: 0,
        }
    }
}

#[model]
impl AppState {
    pub fn apply_journal_stream(
        &mut self,
        days: Vec<JournalPageBundle>,
        has_more_older: bool,
        replace: bool,
    ) {
        self.has_more_older = has_more_older;
        if replace {
            self.journal_days = days;
        } else {
            for bundle in days {
                if let Some(existing) = self
                    .journal_days
                    .iter_mut()
                    .find(|d| d.page.name == bundle.page.name)
                {
                    *existing = bundle;
                } else {
                    self.journal_days.push(bundle);
                }
            }
            self.journal_days
                .sort_by(|a, b| b.page.journal_day.cmp(&a.page.journal_day));
        }
    }

    pub fn oldest_journal_day(&self) -> Option<i32> {
        self.journal_days
            .last()
            .and_then(|b| b.page.journal_day)
    }

    pub fn total_journal_blocks(&self) -> usize {
        self.journal_days
            .iter()
            .map(|d| d.blocks.len() + d.backlinks.len())
            .sum()
    }

    pub fn journal_day_meta(&self, page_id: i64) -> Option<(String, Option<i32>, Option<i64>, usize)> {
        self.journal_days
            .iter()
            .find(|d| d.page.id == page_id)
            .map(|d| {
                (
                    d.page.name.clone(),
                    d.page.journal_day,
                    d.blocks.last().map(|b| b.id),
                    d.backlinks.len(),
                )
            })
    }

    /// Resolve the owning page name for `block_id` across active page & loaded journal stream.
    pub fn page_name_for_block(&self, block_id: i64) -> Option<String> {
        if let Some(ref view) = self.active_page {
            if let Some(b) = view.blocks.iter().find(|b| b.id == block_id) {
                return Some(b.page_name.clone());
            }
        }
        for day in &self.journal_days {
            if let Some(b) = day.blocks.iter().find(|b| b.id == block_id) {
                return Some(b.page_name.clone());
            }
        }
        None
    }

    /// Find the previous (`delta = -1`) or next (`delta = 1`) sibling block in the same page
    /// for seamless Notion-style Up/Down and empty-Backspace navigation.
    pub fn neighbor_block(&self, page_name: &str, block_id: i64, delta: i32) -> Option<Block> {
        let blocks: &[Block] = if let Some(ref view) = self.active_page {
            if view.page.name == page_name {
                &view.blocks
            } else {
                self.journal_days
                    .iter()
                    .find(|d| d.page.name == page_name)
                    .map(|d| d.blocks.as_slice())?
            }
        } else {
            self.journal_days
                .iter()
                .find(|d| d.page.name == page_name)
                .map(|d| d.blocks.as_slice())?
        };
        let pos = blocks.iter().position(|b| b.id == block_id)?;
        let target = if delta < 0 {
            pos.checked_sub(delta.unsigned_abs() as usize)?
        } else {
            pos.checked_add(delta as usize)?
        };
        blocks.get(target).cloned()
    }

    pub fn apply_page_loaded(&mut self, view: PageViewData) {
        let same_page = matches!(&self.active_page, Some(cur) if cur.page.name == view.page.name);
        if !same_page {
            self.page_settings_open = false;
        }
        let aliases_csv = view.page.aliases.join(", ");
        let _ = self.page_aliases_doc.set_text(&aliases_csv);
        let _ = self.rename_input_doc.set_text(&view.page.name);
        self.active_page = Some(view);
    }

    pub fn toggle_page_settings(&mut self) {
        self.page_settings_open = !self.page_settings_open;
    }

    pub fn apply_search_results(&mut self, request_id: u64, hits: Vec<SearchHit>) {
        if request_id != self.search_request_seq {
            return;
        }
        let models: Vec<SearchHitItem> = hits
            .into_iter()
            .map(|h| SearchHitItem {
                block_id: h.block_id,
                page_name: h.page_name,
                page_journal_day: h.page_journal_day,
                created_at: h.created_at,
                snippet: h.snippet,
            })
            .collect();
        self.search_hits_len = models.len();
        self.search_hits.clear();
        for item in models {
            let _ = self.search_hits.try_push(item);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_sidebar_data(
        &mut self,
        focus_day: i32,
        day_pages: Vec<Page>,
        tag_tree: Vec<TagTreeNode>,
        all_pages: Vec<Page>,
        on_this_day: Vec<Block>,
        active_days: Vec<DaySummary>,
        recent_refactors: Vec<RefactorLogEntry>,
    ) {
        self.focus_day = focus_day;
        self.recent_refactors = recent_refactors;

        let otd_models: Vec<OnThisDayItem> = on_this_day
            .into_iter()
            .map(|b| OnThisDayItem {
                page_name: b.page_name,
                preview: b.content.replace('\n', " "),
            })
            .collect();
        self.on_this_day_len = otd_models.len();
        self.on_this_day.clear();
        for item in otd_models {
            let _ = self.on_this_day.try_push(item);
        }

        let day_summary_models: Vec<CalendarDayItem> = active_days
            .into_iter()
            .map(|d| CalendarDayItem {
                page_name: d.page_name,
                meta_label: if d.backlink_count > 0 && d.block_count == 0 {
                    format!("{} 反链", d.backlink_count)
                } else {
                    format!("{} 块", d.block_count)
                },
            })
            .collect();
        self.active_days_len = day_summary_models.len();
        self.active_days.clear();
        for item in day_summary_models {
            let _ = self.active_days.try_push(item);
        }

        let day_models: Vec<PageRowItem> = day_pages
            .into_iter()
            .map(PageRowItem::from_page)
            .collect();
        self.day_pages_len = day_models.len();
        self.day_pages.clear();
        for item in day_models {
            let _ = self.day_pages.try_push(item);
        }

        let all_models: Vec<PageRowItem> = all_pages
            .into_iter()
            .map(PageRowItem::from_page)
            .collect();
        self.all_pages_len = all_models.len();
        self.all_pages.clear();
        for item in all_models {
            let _ = self.all_pages.try_push(item);
        }

        self.tag_tree_store.rebuild_from(&tag_tree);
        self.rebuild_tag_projection();
    }

    /// Toggle expand/collapse state for a tag tree branch by `TreeNodeId`.
    pub fn toggle_tag_node(&mut self, node_id: u32) {
        if self.tag_tree_store.toggle_node(TreeNodeId(node_id)) {
            self.rebuild_tag_projection();
        }
    }

    /// Keyboard `ArrowRight` handler via `TreeProjection::nav_right`.
    pub fn expand_tag_row(&mut self, row_index: usize) {
        if let TreeNavAction::Expand(id) = self.tag_projection.nav_right(row_index) {
            if self.tag_tree_store.set_expanded(id, true) {
                self.rebuild_tag_projection();
            }
        }
    }

    /// Keyboard `ArrowLeft` handler via `TreeProjection::nav_left`.
    pub fn collapse_tag_row(&mut self, row_index: usize) {
        if let TreeNavAction::Collapse(id) = self.tag_projection.nav_left(row_index) {
            if self.tag_tree_store.set_expanded(id, false) {
                self.rebuild_tag_projection();
            }
        }
    }

    fn rebuild_tag_projection(&mut self) {
        self.tag_projection.rebuild(&self.tag_tree_store);
        let rows: Vec<TagRowItem> = self
            .tag_projection
            .rows()
            .iter()
            .filter_map(|r| self.tag_tree_store.to_row_item(*r))
            .collect();
        self.tag_rows_len = rows.len();
        self.tag_rows.clear();
        for item in rows {
            let _ = self.tag_rows.try_push(item);
        }
    }

    pub fn last_search_revision(&self) -> u64 {
        self.last_search_revision
    }

    pub fn search_request_seq(&self) -> u64 {
        self.search_request_seq
    }

    pub fn next_search_request(&mut self, rev: u64) {
        self.last_search_revision = rev;
        self.search_request_seq = self.search_request_seq.wrapping_add(1);
    }

    pub fn toggle_cascade_children(&mut self) {
        self.cascade_children = !self.cascade_children;
    }

    pub fn toggle_keep_old_as_alias(&mut self) {
        self.keep_old_as_alias = !self.keep_old_as_alias;
    }

    pub fn set_pending_refactor(&mut self, action: RefactorAction, preview: RefactorPreview) {
        self.pending_refactor = Some((action, preview));
    }

    pub fn clear_pending_refactor(&mut self) {
        self.pending_refactor = None;
    }

    pub fn show_toast(
        &mut self,
        tone: ToastTone,
        message: String,
        undo_log_id: Option<i64>,
        duration_ms: u32,
    ) {
        self.toast_visible = true;
        self.toast_tone = tone;
        self.toast_message = message;
        self.toast_undo_log_id = undo_log_id;
        self.toast_remaining_ms = duration_ms;
    }

    pub fn dismiss_toast(&mut self) {
        self.toast_visible = false;
        self.toast_remaining_ms = 0;
        self.toast_undo_log_id = None;
    }

    pub fn tick_toast(&mut self, dt_ms: u32) {
        if !self.toast_visible || self.toast_remaining_ms == 0 {
            return;
        }
        self.toast_remaining_ms = self.toast_remaining_ms.saturating_sub(dt_ms);
        if self.toast_remaining_ms == 0 {
            self.toast_visible = false;
            self.toast_undo_log_id = None;
        }
    }
}
