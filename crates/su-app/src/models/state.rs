use std::collections::HashSet;
use std::rc::Rc;

use mirui::core::history::HistoryLimits;
use mirui::core::model::ModelList;
use mirui::prelude::*;
use mirui::ui::widgets::TextDocument;
use mirui::ui::widgets::recipes::{PickerFilter, ToastTone};
use su_core::model::{
    Block, JournalPageBundle, Page, PageGraph, PageViewData, RefactorAction, RefactorLogEntry,
    RefactorPreview, SearchHit, UnlinkedMention, parse_journal_day_name, today_journal_day,
    today_page_name,
};

use crate::fonts::{FontChoice, FontRole, system_font_families};
use crate::models::items::{
    FontOptionItem, GraphForces, OnThisDayItem, PageContextMenu, PageContextSource,
    PageRowItem, PendingDangerAction, SearchHitItem, SidebarPageEntry, ToolbarMenu,
};

const MAX_RECENT_PAGES: usize = 8;

#[derive(Clone, Default)]
pub enum GraphStatus {
    #[default]
    Idle,
    Loading,
    Ready(Rc<PageGraph>),
    Failed,
}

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
    pub missing_page_name: Option<String>,
    #[observe]
    pub page_settings_open: bool,
    #[observe]
    pub page_settings_tab: u8,
    #[observe]
    pub subpage_creator_open: bool,
    pub subpage_input_doc: model!(owned TextDocument),
    #[observe]
    pub backlinks_open: bool,
    #[observe]
    pub unlinked_mentions_open: bool,
    #[observe]
    pub unlinked_mentions_page: Option<String>,
    #[observe]
    pub unlinked_mentions: Vec<UnlinkedMention>,

    #[observe]
    pub toolbar_menu: Option<(ToolbarMenu, Entity)>,
    #[observe]
    pub toolbar_title_alpha: u8,
    #[observe]
    pub toolbar_title_color: Color,
    #[observe]
    pub scroll_to_top: bool,
    #[observe]
    pub graph_journals: bool,
    #[observe]
    pub graph_isolated: bool,
    #[observe]
    pub graph_focus: Option<i64>,
    #[observe]
    pub graph_forces: GraphForces,
    graph: GraphStatus,
    pub graph_query: model!(owned TextDocument),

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
    pub directory_pages: model!(owned ModelList<PageRowItem>),
    #[observe]
    pub directory_len: usize,
    page_index: Vec<Page>,
    #[observe]
    pub parent_page_names: Rc<HashSet<String>>,
    directory_revision: u64,
    #[observe]
    pub directory_day: chrono::NaiveDate,
    #[observe]
    pub all_pages_len: usize,

    #[observe]
    pub focus_day: i32,
    pub on_this_day: model!(owned ModelList<OnThisDayItem>),
    #[observe]
    pub on_this_day_len: usize,
    #[observe]
    pub active_journal_page_count: usize,
    #[observe]
    pub pinned_pages: Vec<SidebarPageEntry>,
    #[observe]
    pub recent_pages: Vec<SidebarPageEntry>,
    #[observe]
    pub recent_refactors: Vec<RefactorLogEntry>,
    #[observe]
    pub settings_tab: u8,
    #[observe]
    pub font_picker_target: Option<(FontRole, Entity)>,
    pub font_picker_items: model!(owned ModelList<FontOptionItem>),
    #[observe]
    pub font_picker_items_len: usize,
    pub font_search_doc: model!(owned TextDocument),
    pub last_font_search_revision: u64,

    pub page_aliases_doc: model!(owned TextDocument),
    pub rename_input_doc: model!(owned TextDocument),
    #[observe]
    pub cascade_children: bool,
    #[observe]
    pub keep_old_as_alias: bool,

    #[observe]
    pub pending_refactor: Option<(RefactorAction, RefactorPreview)>,
    #[observe]
    pub page_context_menu: Option<PageContextMenu>,
    context_menu_seq: u64,
    #[observe]
    pub pending_danger: Option<PendingDangerAction>,
    pending_open_page_settings_for: Option<String>,
    pending_open_subpage_creator_for: Option<String>,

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
        let mut graph_query = TextDocument::new();
        let _ = graph_query.set_capacity(256);
        graph_query.enable_history(HistoryLimits::EDITOR_DEFAULT);
        let mut new_page_input = TextDocument::new();
        let _ = new_page_input.set_capacity(256);
        new_page_input.enable_history(HistoryLimits::EDITOR_DEFAULT);
        let mut page_aliases_doc = TextDocument::new();
        let _ = page_aliases_doc.set_capacity(1024);
        page_aliases_doc.enable_history(HistoryLimits::EDITOR_DEFAULT);
        let mut rename_input_doc = TextDocument::new();
        let _ = rename_input_doc.set_capacity(512);
        rename_input_doc.enable_history(HistoryLimits::EDITOR_DEFAULT);
        let mut subpage_input_doc = TextDocument::new();
        let _ = subpage_input_doc.set_capacity(256);
        subpage_input_doc.enable_history(HistoryLimits::EDITOR_DEFAULT);
        let mut font_search_doc = TextDocument::new();
        let _ = font_search_doc.set_capacity(256);
        font_search_doc.enable_history(HistoryLimits::EDITOR_DEFAULT);

        Self {
            journal_days: Vec::new(),
            has_more_older: false,
            active_page: None,
            missing_page_name: None,
            page_settings_open: false,
            page_settings_tab: 0,
            subpage_creator_open: false,
            subpage_input_doc: subpage_input_doc.into(),
            backlinks_open: true,
            unlinked_mentions_open: false,
            unlinked_mentions_page: None,
            unlinked_mentions: Vec::new(),
            toolbar_menu: None,
            toolbar_title_alpha: 0,
            toolbar_title_color: Color::rgba(0, 0, 0, 0),
            scroll_to_top: false,
            graph_journals: true,
            graph_isolated: true,
            graph_focus: None,
            graph_forces: GraphForces::default(),
            graph: GraphStatus::Idle,
            graph_query: graph_query.into(),
            search_hits: ModelList::new().into(),
            search_hits_len: 0,
            search_query: search_query.into(),
            last_search_revision: 0,
            search_request_seq: 0,
            new_page_input: new_page_input.into(),
            day_pages: ModelList::new().into(),
            day_pages_len: 0,
            directory_pages: ModelList::new().into(),
            directory_len: 0,
            page_index: Vec::new(),
            parent_page_names: Rc::default(),
            directory_revision: 0,
            directory_day: chrono::Local::now().date_naive(),
            all_pages_len: 0,
            focus_day: today_journal_day(),
            on_this_day: ModelList::new().into(),
            on_this_day_len: 0,
            active_journal_page_count: 0,
            pinned_pages: Vec::new(),
            recent_pages: Vec::new(),
            recent_refactors: Vec::new(),
            settings_tab: 0,
            font_picker_target: None,
            font_picker_items: ModelList::new().into(),
            font_picker_items_len: 0,
            font_search_doc: font_search_doc.into(),
            last_font_search_revision: 0,
            page_aliases_doc: page_aliases_doc.into(),
            rename_input_doc: rename_input_doc.into(),
            cascade_children: true,
            keep_old_as_alias: true,
            pending_refactor: None,
            page_context_menu: None,
            context_menu_seq: 0,
            pending_danger: None,
            pending_open_page_settings_for: None,
            pending_open_subpage_creator_for: None,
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
    pub fn set_toolbar_menu(&mut self, menu: Option<(ToolbarMenu, Entity)>) {
        self.toolbar_menu = menu;
    }

    pub fn set_toolbar_scroll_state(&mut self, alpha: u8, color: Color) {
        self.toolbar_title_alpha = alpha;
        self.toolbar_title_color = color;
    }

    pub fn set_scroll_to_top(&mut self, value: bool) {
        self.scroll_to_top = value;
    }

    pub fn set_graph_focus(&mut self, page: Option<i64>) {
        self.graph_focus = page;
    }

    pub fn graph_focus_name(&self) -> Option<String> {
        let focus_id = self.graph_focus?;
        let GraphStatus::Ready(graph) = &self.graph else {
            return None;
        };
        graph
            .pages
            .iter()
            .find(|p| p.id == focus_id)
            .map(|p| p.name.clone())
    }

    pub fn reset_graph_filters(&mut self) {
        self.graph_journals = true;
        self.graph_isolated = true;
        let _ = self.graph_query.set_text("");
    }

    pub fn set_graph_forces(&mut self, forces: GraphForces) {
        self.graph_forces = forces;
    }

    pub fn toggle_graph_journals(&mut self) {
        self.graph_journals = !self.graph_journals;
    }

    pub fn toggle_graph_isolated(&mut self) {
        self.graph_isolated = !self.graph_isolated;
    }

    pub fn graph(&self) -> GraphStatus {
        self.graph.clone()
    }

    pub fn set_graph(&mut self, status: GraphStatus) {
        self.graph = status;
    }

    pub fn apply_journal_stream(
        &mut self,
        days: Vec<JournalPageBundle>,
        has_more_older: bool,
        replace: bool,
        draft: Option<&str>,
    ) {
        self.has_more_older = has_more_older;
        if replace {
            let mut days = days;
            // Keep a draft in date order, with the new local day at the top.
            if let Some(name) = draft
                && let Some(entry) = self.journal_days.iter().find(|d| d.page.name == name)
                && let Err(index) =
                    days.binary_search_by(|d| entry.page.journal_day.cmp(&d.page.journal_day))
                && index > 0
            {
                days.insert(index, entry.clone());
            }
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

    /// The journal stream always starts with today's page, including an empty one.
    #[observe]
    pub fn journal_today(&self) -> Option<i32> {
        self.journal_days
            .first()
            .and_then(|day| day.page.journal_day)
    }

    pub fn oldest_journal_day(&self) -> Option<i32> {
        self.journal_days.last().and_then(|b| b.page.journal_day)
    }

    pub fn has_journal_content(&self) -> bool {
        self.journal_days
            .iter()
            .any(|day| day.page.has_content || !day.backlinks.is_empty())
    }

    pub fn journal_document(&self, page_id: i64) -> Option<(String, Option<i32>, String)> {
        let day = self
            .journal_days
            .iter()
            .find(|day| day.page.id == page_id)?;
        Some((
            day.page.name.clone(),
            day.page.journal_day,
            su_core::parser::page_source(&day.blocks),
        ))
    }

    /// Returns true when a canonical page with exact `name` exists in the loaded workspace index.
    pub fn has_canonical_page(&self, name: &str) -> bool {
        let target = name.trim();
        if self.journal_days.iter().any(|d| d.page.name == target) {
            return true;
        }
        self.page_index.iter().any(|page| page.name == target)
    }

    /// Single source of truth for whether `view` is valid for the route `expected_page_name`.
    /// Rejects alias matches whenever `expected_page_name` is already shown as its own canonical
    /// page or exists as a canonical page in storage/index.
    pub fn view_matches_expected_page(
        &self,
        view: &PageViewData,
        expected_page_name: &str,
    ) -> bool {
        let target = expected_page_name.trim();
        if !page_view_matches_route(view, target) {
            return false;
        }
        if view.page.name != target
            && (self
                .active_page
                .as_ref()
                .is_some_and(|cur| cur.page.name == target)
                || self.has_canonical_page(target))
        {
            return false;
        }
        true
    }

    /// Apply an incoming `PageLoaded` payload strictly when it matches the authoritative
    /// `expected_page_name` derived from the active route; stale responses are ignored.
    /// If the page has no stored record (e.g. an old name after rename without alias), clears
    /// `active_page` and records `missing_page_name` instead of displaying a synthetic ID 0 page.
    pub fn apply_page_loaded(&mut self, view: PageViewData, expected_page_name: Option<&str>) {
        let Some(expected) = expected_page_name else {
            return;
        };
        if !self.view_matches_expected_page(&view, expected) {
            return;
        }
        if !view.has_page_record() {
            self.active_page = None;
            self.page_settings_open = false;
            self.page_settings_tab = 0;
            self.subpage_creator_open = false;
            self.reset_unlinked_mentions();
            self.missing_page_name = Some(expected.trim().to_string());
            return;
        }
        let same_page = matches!(&self.active_page, Some(cur) if cur.page.name == view.page.name);
        let want_settings = self
            .pending_open_page_settings_for
            .as_deref()
            .is_some_and(|name| name == view.page.name);
        if want_settings {
            self.pending_open_page_settings_for = None;
            self.page_settings_open = true;
            self.page_settings_tab = 0;
            self.subpage_creator_open = false;
            let _ = self.page_aliases_doc.set_text("");
            let _ = self.rename_input_doc.set_text(&view.page.name);
        } else if !same_page {
            self.page_settings_open = false;
            self.page_settings_tab = 0;
        }
        let want_subpage = self
            .pending_open_subpage_creator_for
            .as_deref()
            .is_some_and(|name| name == view.page.name);
        if want_subpage {
            self.pending_open_subpage_creator_for = None;
            let _ = self.subpage_input_doc.set_text("");
            self.subpage_creator_open = true;
            self.page_settings_open = false;
            self.page_settings_tab = 0;
        } else if !same_page {
            self.subpage_creator_open = false;
        }
        if view.backlinks.is_empty() {
            self.page_settings_tab = 0;
        }
        if !same_page {
            self.reset_unlinked_mentions();
            let _ = self.page_aliases_doc.set_text("");
            let _ = self.rename_input_doc.set_text(&view.page.name);
        }
        self.missing_page_name = None;
        self.record_recent_entry(SidebarPageEntry {
            page_name: view.page.name.clone(),
            is_journal_day: view.page.journal_day.is_some(),
        });
        self.active_page = Some(view);
    }

    /// Clear `active_page` whenever it no longer matches the current route target.
    pub fn sync_active_page_with_route(&mut self, expected_page_name: Option<&str>) {
        let expected_trimmed = expected_page_name.map(str::trim);
        let matches_current = match (&self.active_page, expected_trimmed) {
            (Some(cur), Some(expected)) => {
                page_view_matches_route(cur, expected)
                    && (cur.page.name == expected || !self.has_canonical_page(expected))
            }
            _ => false,
        };
        if self.active_page.is_some() && !matches_current {
            self.active_page = None;
            self.page_settings_open = false;
            self.page_settings_tab = 0;
            self.subpage_creator_open = false;
            self.reset_unlinked_mentions();
        }
        if self.missing_page_name.as_deref() != expected_trimmed {
            self.missing_page_name = None;
        }
    }

    pub fn clear_active_page(&mut self) {
        self.active_page = None;
        self.missing_page_name = None;
        self.page_settings_open = false;
        self.page_settings_tab = 0;
        self.subpage_creator_open = false;
        self.reset_unlinked_mentions();
    }

    pub fn toggle_backlinks(&mut self) {
        self.backlinks_open = !self.backlinks_open;
    }

    pub fn toggle_unlinked_mentions(&mut self) {
        self.unlinked_mentions_open = !self.unlinked_mentions_open;
    }

    pub fn apply_unlinked_mentions(&mut self, page_name: String, mentions: Vec<UnlinkedMention>) {
        if !self
            .active_page
            .as_ref()
            .is_some_and(|view| view.page.name == page_name)
        {
            return;
        }
        if mentions.is_empty() {
            self.unlinked_mentions_open = false;
        }
        self.unlinked_mentions_page = Some(page_name);
        self.unlinked_mentions = mentions;
    }

    fn reset_unlinked_mentions(&mut self) {
        self.backlinks_open = true;
        self.unlinked_mentions_open = false;
        self.unlinked_mentions_page = None;
        self.unlinked_mentions.clear();
    }

    pub fn open_page_settings(&mut self) {
        if let Some(view) = self.active_page.as_ref().filter(|v| v.page.id > 0) {
            let _ = self.rename_input_doc.set_text(&view.page.name);
            let _ = self.page_aliases_doc.set_text("");
            self.subpage_creator_open = false;
            self.page_settings_tab = 0;
            self.page_settings_open = true;
        }
    }

    pub fn close_page_settings(&mut self) {
        self.page_settings_open = false;
        self.page_settings_tab = 0;
    }

    pub fn set_page_settings_tab(&mut self, tab: u8) {
        self.page_settings_tab = tab.min(1);
    }

    pub fn open_subpage_creator(&mut self) {
        let _ = self.subpage_input_doc.set_text("");
        self.page_settings_open = false;
        self.page_settings_tab = 0;
        self.subpage_creator_open = true;
    }

    pub fn close_subpage_creator(&mut self) {
        self.subpage_creator_open = false;
    }

    pub fn set_settings_tab(&mut self, tab: u8) {
        self.settings_tab = tab.min(3);
        if self.settings_tab != 0 {
            self.font_picker_target = None;
        }
    }

    pub fn toggle_font_picker(&mut self, role: FontRole, anchor: Entity) {
        if self.font_picker_target.is_some_and(|(cur, _)| cur == role) {
            self.font_picker_target = None;
        } else {
            let _ = self.font_search_doc.set_text("");
            self.last_font_search_revision = self.font_search_doc.revision();
            self.rebuild_font_picker_items("");
            self.font_picker_target = Some((role, anchor));
        }
    }

    pub fn close_font_picker(&mut self) {
        self.font_picker_target = None;
    }

    pub fn last_font_search_revision(&self) -> u64 {
        self.last_font_search_revision
    }

    pub fn sync_font_search_query(&mut self, rev: u64) {
        self.last_font_search_revision = rev;
        let query = self.font_search_doc.read(|s| s.trim().to_string());
        self.rebuild_font_picker_items(&query);
    }

    fn rebuild_font_picker_items(&mut self, query: &str) {
        let choices: Vec<_> = FontChoice::PRESETS
            .into_iter()
            .chain(system_font_families().iter().map(FontChoice::System))
            .collect();
        let mut picker = PickerFilter::with_capacity(choices.len());
        picker.filter(query, choices.iter().map(|choice| choice.label()));
        let models = picker
            .matches()
            .iter()
            .map(|&(index, _)| FontOptionItem {
                choice: choices[index],
            })
            .collect();
        self.font_picker_items_len = replace_model_list(&mut self.font_picker_items, models);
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
        self.search_hits_len = replace_model_list(&mut self.search_hits, models);
    }

    pub fn apply_sidebar_data(
        &mut self,
        focus_day: i32,
        day_pages: Vec<Page>,
        all_pages: Vec<Page>,
        on_this_day: Vec<Block>,
        recent_refactors: Vec<RefactorLogEntry>,
    ) {
        self.graph = GraphStatus::Idle;
        self.focus_day = focus_day;
        self.recent_refactors = recent_refactors;

        let otd_models: Vec<OnThisDayItem> = on_this_day
            .into_iter()
            .map(|b| OnThisDayItem {
                page_name: b.page_name,
                preview: b.content.replace('\n', " "),
            })
            .collect();
        self.on_this_day_len = replace_model_list(&mut self.on_this_day, otd_models);

        self.active_journal_page_count = all_pages
            .iter()
            .filter(|page| page.journal_day.is_some() && page.has_content_or_backlinks())
            .count();

        let day_models: Vec<PageRowItem> =
            day_pages.into_iter().map(PageRowItem::from_page).collect();
        self.day_pages_len = replace_model_list(&mut self.day_pages, day_models);

        self.pinned_pages = all_pages
            .iter()
            .filter(|p| p.pinned)
            .map(|p| SidebarPageEntry {
                page_name: p.name.clone(),
                is_journal_day: p.journal_day.is_some(),
            })
            .collect();

        // Sync existing recent entries with fresh page metadata; seed initial trail on first load.
        let today_name = today_page_name();
        if self.recent_pages.is_empty() {
            self.recent_pages = all_pages
                .iter()
                .filter(|p| p.name != today_name && p.has_content_or_backlinks())
                .take(5)
                .map(|p| SidebarPageEntry {
                    page_name: p.name.clone(),
                    is_journal_day: p.journal_day.is_some(),
                })
                .collect();
        } else {
            let mut synced = Vec::with_capacity(self.recent_pages.len());
            for entry in &self.recent_pages {
                if let Some(p) = all_pages.iter().find(|p| p.name == entry.page_name) {
                    synced.push(SidebarPageEntry {
                        page_name: p.name.clone(),
                        is_journal_day: p.journal_day.is_some(),
                    });
                }
            }
            self.recent_pages = synced;
        }

        self.all_pages_len = all_pages.len();
        // Match the full "name/" prefix used by the child list, even for virtual ancestors.
        let mut parents = HashSet::new();
        for page in &all_pages {
            for (index, _) in page.name.match_indices('/') {
                parents.insert(page.name[..index].to_owned());
            }
        }
        self.parent_page_names = Rc::new(parents);
        self.page_index = all_pages;
        self.filter_directory();
    }

    pub fn sync_directory(&mut self) {
        self.directory_day = chrono::Local::now().date_naive();
        if self.new_page_input.revision() != self.directory_revision {
            self.filter_directory();
        }
    }

    fn filter_directory(&mut self) {
        self.directory_revision = self.new_page_input.revision();
        let query = self.new_page_input.read(|s| s.trim().to_string().to_lowercase());
        let rows = self.page_index
            .iter()
            .filter(|p| {
                query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.aliases.iter().any(|alias| alias.to_lowercase().contains(&query))
            })
            .cloned()
            .map(PageRowItem::from_page)
            .collect();
        self.directory_len = replace_model_list(&mut self.directory_pages, rows);
    }

    /// Record a visited page at the front of the Recent trail (deduplicated, bounded).
    pub fn record_recent_page(&mut self, page_name: &str) {
        let trimmed = page_name.trim();
        if trimmed.is_empty() {
            return;
        }
        let entry = match self.page_index.iter().find(|p| p.name == trimmed) {
            Some(p) => SidebarPageEntry {
                page_name: p.name.clone(),
                is_journal_day: p.journal_day.is_some(),
            },
            None => SidebarPageEntry {
                page_name: trimmed.to_string(),
                is_journal_day: parse_journal_day_name(trimmed).is_some(),
            },
        };
        self.record_recent_entry(entry);
    }

    fn record_recent_entry(&mut self, entry: SidebarPageEntry) {
        self.recent_pages
            .retain(|existing| existing.page_name != entry.page_name);
        self.recent_pages.insert(0, entry);
        self.recent_pages.truncate(MAX_RECENT_PAGES);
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

    pub fn open_page_context_menu(
        &mut self,
        page_name: String,
        anchor_x: Fixed,
        anchor_y: Fixed,
        source: PageContextSource,
    ) {
        self.context_menu_seq = self.context_menu_seq.wrapping_add(1);
        self.page_context_menu = Some(PageContextMenu {
            menu_seq: self.context_menu_seq,
            page_name,
            anchor_x,
            anchor_y,
            source,
        });
    }

    pub fn close_page_context_menu(&mut self) {
        self.page_context_menu = None;
    }

    pub fn open_page_settings_for(&mut self, page_name: &str) {
        let trimmed = page_name.trim().to_string();
        if let Some(view) = self
            .active_page
            .as_ref()
            .filter(|v| v.page.name == trimmed && v.page.id > 0)
        {
            let _ = self.rename_input_doc.set_text(&view.page.name);
            let _ = self.page_aliases_doc.set_text("");
            self.subpage_creator_open = false;
            self.page_settings_tab = 0;
            self.page_settings_open = true;
            self.pending_open_page_settings_for = None;
        } else {
            self.pending_open_page_settings_for = Some(trimmed);
        }
    }

    pub fn open_subpage_creator_for(&mut self, page_name: &str) {
        let trimmed = page_name.trim().to_string();
        let _ = self.subpage_input_doc.set_text("");
        if self
            .active_page
            .as_ref()
            .is_some_and(|v| v.page.name == trimmed)
        {
            self.page_settings_open = false;
            self.page_settings_tab = 0;
            self.subpage_creator_open = true;
            self.pending_open_subpage_creator_for = None;
        } else {
            self.pending_open_subpage_creator_for = Some(trimmed);
        }
    }

    pub fn remove_recent_page(&mut self, page_name: &str) {
        self.recent_pages
            .retain(|entry| entry.page_name != page_name);
    }

    pub fn find_page_meta(&self, page_name: &str) -> Option<(i64, bool)> {
        let name = page_name.trim();
        self.active_page
            .iter()
            .map(|view| &view.page)
            .chain(&self.page_index)
            .find(|page| page.name == name && page.id > 0)
            .map(|page| (page.id, page.pinned))
    }

    pub fn request_delete_page(&mut self, page_name: &str) {
        self.page_context_menu = None;
        if let Some((page_id, _)) = self.find_page_meta(page_name) {
            self.pending_danger = Some(PendingDangerAction::DeletePage { page_id });
        }
    }

    pub fn request_clear_all_data(&mut self) {
        self.page_context_menu = None;
        self.pending_danger = Some(PendingDangerAction::ClearAllData {
            page_count: self.all_pages_len,
        });
    }

    pub fn clear_pending_danger(&mut self) {
        self.pending_danger = None;
    }

    pub fn on_page_deleted(&mut self, page_id: i64, page_name: &str) {
        self.page_context_menu = None;
        self.pending_danger = None;
        self.recent_pages.retain(|e| e.page_name != page_name);
        self.pinned_pages.retain(|e| e.page_name != page_name);
        if self
            .active_page
            .as_ref()
            .is_some_and(|v| v.page.id == page_id || v.page.name == page_name)
        {
            self.active_page = None;
            self.page_settings_open = false;
            self.page_settings_tab = 0;
            self.subpage_creator_open = false;
            self.reset_unlinked_mentions();
        }
        if self.missing_page_name.as_deref() == Some(page_name) {
            self.missing_page_name = None;
        }
    }

    pub fn on_all_data_cleared(&mut self) {
        self.page_context_menu = None;
        self.pending_danger = None;
        self.pending_refactor = None;
        self.active_page = None;
        self.missing_page_name = None;
        self.page_settings_open = false;
        self.page_settings_tab = 0;
        self.subpage_creator_open = false;
        self.reset_unlinked_mentions();
        self.recent_pages.clear();
        self.pinned_pages.clear();
        self.recent_refactors.clear();
        self.search_hits.clear();
        self.search_hits_len = 0;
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

/// Single source of truth for whether a loaded `PageViewData` matches the expected route
/// target (either by canonical page name or one of its unshadowed aliases).
pub fn page_view_matches_route(view: &PageViewData, expected_page_name: &str) -> bool {
    let target = expected_page_name.trim();
    if view.page.name == target {
        return true;
    }
    view.page.aliases.iter().any(|alias| alias == target)
        && !view.shadowed_aliases.iter().any(|shadow| shadow == target)
}

/// Replace all entries of a `ModelList`, dynamically reserving capacity on demand so
/// items are preserved regardless of collection size.
fn replace_model_list<M: mirui::core::model::Model>(
    list: &mut ModelList<M>,
    items: Vec<M>,
) -> usize {
    list.clear();
    if items.len() > list.capacity() {
        let _ = list.reserve(items.len());
    }
    let mut count = 0usize;
    for item in items {
        if list.try_push(item).is_ok() {
            count += 1;
        }
    }
    count
}
