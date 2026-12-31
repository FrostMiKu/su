use super::{BlockAction, Document, DocumentKey, Session};
use mirui::prelude::*;
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use su_core::model::{Block, CoreCmd, SuggestItem, SuggestMode};

pub const AUTOSAVE_DEBOUNCE_MS: u32 = 400;

#[model]
#[derive(Default)]
pub struct ActiveEditor {
    sessions: RefCell<HashMap<DocumentKey, Session>>,
    active: Option<Session>,
    excerpt_target: Option<String>,
    sequence: std::cell::Cell<u64>,
    #[observe]
    pub focused_editor_entity: Option<Entity>,
    #[observe]
    pub block_menu_target: Option<(usize, DocumentKey)>,
    pub block_menu_anchor: Option<Entity>,
    #[observe]
    pub grips: HashMap<DocumentKey, Vec<i32>>,
    #[observe]
    pub hovered: Option<(DocumentKey, usize)>,
}

#[model]
impl ActiveEditor {
    pub fn session(&self, key: DocumentKey, source: String) -> Session {
        self.sessions
            .borrow_mut()
            .entry(key.clone())
            .or_insert_with(|| Rc::new(RefCell::new(Document::new(key, source))))
            .clone()
    }

    #[native(skip)]
    pub fn refresh(&self, name: &str, blocks: &[Block]) {
        let sessions = self.sessions.borrow();
        let key = DocumentKey {
            page: name.to_owned(),
            excerpt: None,
        };
        if let Some(doc) = sessions.get(&key) {
            doc.borrow_mut()
                .reconcile(su_core::parser::page_source(blocks));
        }
    }

    /// Only the backlink section supplies individual excerpts. Source page refreshes
    /// can contain several records belonging to the same ongoing edit.
    #[native(skip)]
    pub fn refresh_backlinks(&self, backlinks: &[Block], retained: &[Block]) -> bool {
        // A different excerpt may have just finished. Update its neighbours
        // only if the focused editor still represents one unchanged record.
        if let Some(active) = &self.active {
            let doc = active.borrow();
            if let Some(id) = doc.key.excerpt
                && !backlinks
                    .iter()
                    .chain(retained.iter())
                    .any(|b| b.id == id && doc.buffer.read_str(|text| text == b.content))
            {
                return false;
            }
        }
        let sessions = self.sessions.borrow();
        for b in backlinks.iter().chain(retained.iter()) {
            if let Some(doc) = sessions.get(&DocumentKey {
                page: b.page_name.clone(),
                excerpt: Some(b.id),
            }) {
                doc.borrow_mut().reconcile(b.content.clone());
            }
        }
        true
    }

    pub fn focus(&mut self, node: Entity, doc: Session, target_page: Option<String>) {
        self.excerpt_target = target_page.filter(|_| doc.borrow().key.excerpt.is_some());
        self.focused_editor_entity = Some(node);
        self.active = Some(doc);
    }

    pub fn finish_excerpt(&self) -> Option<CoreCmd> {
        Some(CoreCmd::FinishExcerpt {
            block_id: self.active.as_ref()?.borrow().key.excerpt?,
            target_page: self.excerpt_target.clone()?,
        })
    }

    pub fn active(&self) -> Option<Session> {
        self.active.clone()
    }

    pub fn exit_inline_edit(&mut self) {
        self.excerpt_target = None;
        if let Some(doc) = self.active.take() {
            let mut doc = doc.borrow_mut();
            doc.appending = false;
            doc.preedit = None;
            doc.drag_line = None;
            doc.buffer.seal_history();
        }
        self.focused_editor_entity = None;
        self.close_block_menu();
    }

    pub fn release_closed_pages(&mut self) {
        let sessions = self.sessions.get_mut();
        sessions.retain(|_, doc| Rc::strong_count(doc) > 1 || doc.borrow().dirty());
        self.grips.retain(|key, _| sessions.contains_key(key));
    }

    pub fn forget(&mut self, name: Option<&str>) {
        self.sessions
            .get_mut()
            .retain(|key, _| name.is_some_and(|n| key.page != n));
        self.grips
            .retain(|key, _| name.is_some_and(|n| key.page != n));
        if self
            .active
            .as_ref()
            .is_some_and(|doc| name.is_none_or(|n| doc.borrow().key.page == n))
        {
            self.exit_inline_edit();
        }
    }

    pub fn edit_draft_text(&self) -> String {
        self.active
            .as_ref()
            .map(|d| d.borrow().text())
            .unwrap_or_default()
    }
    pub fn cursor_byte(&self) -> usize {
        self.active
            .as_ref()
            .map_or(0, |d| d.borrow().selection.cursor)
    }
    pub fn needs_debounce_tick(&self) -> bool {
        self.sessions
            .borrow()
            .values()
            .any(|d| matches!(d.borrow().debounce, Some(ms) if ms!=u32::MAX))
    }

    pub fn poll_saves(&self, elapsed: u32) -> Vec<CoreCmd> {
        let mut commands = vec![];
        for doc in self.sessions.borrow().values() {
            if let Some(cmd) = doc.borrow_mut().save(self.sequence.get(), elapsed) {
                self.sequence.set(self.sequence.get().wrapping_add(1));
                commands.push(cmd);
            }
        }
        commands
    }

    pub fn acknowledge(&self, seq: u64, success: bool) -> Option<DocumentKey> {
        for doc in self.sessions.borrow().values() {
            let mut doc = doc.borrow_mut();
            if doc.acknowledge(seq, success) {
                return Some(doc.key.clone());
            }
        }
        None
    }

    pub fn apply_completion(&self, start: usize, end: usize, replacement: &str) {
        if let Some(doc) = &self.active {
            let mut doc = doc.borrow_mut();
            doc.edit(start..end, replacement, start + replacement.len());
            doc.suggestion_pending = false;
        }
    }

    pub fn update_grips(&mut self, key: DocumentKey, rows: Vec<i32>) {
        self.grips.insert(key, rows);
    }

    pub fn hover(&mut self, key: DocumentKey, index: Option<usize>) {
        self.hovered = index.map(|i| (key, i));
    }

    pub fn open_block_menu(&mut self, index: usize, key: DocumentKey, anchor: Entity) {
        self.block_menu_target = Some((index, key));
        self.block_menu_anchor = Some(anchor);
    }
    pub fn block_menu_anchor(&self) -> Option<Entity> {
        self.block_menu_anchor
    }
    pub fn close_block_menu(&mut self) {
        self.block_menu_anchor = None;
        self.block_menu_target = None;
    }
    pub fn menu_action(&mut self, action: BlockAction) {
        if let Some((idx, key)) = self.block_menu_target.take()
            && let Some(doc) = self.sessions.get_mut().get(&key)
        {
            doc.borrow_mut().block_action(idx, action);
        }
        self.close_block_menu();
    }
}
/// Dual-mode inline autocomplete popover state (WikiLink `[[`/`【【` and Hashtag `#`/`＃`).
#[model]
#[derive(Default)]
pub struct LinkSuggest {
    #[observe]
    pub open: bool,
    #[observe]
    pub mode_is_hashtag: bool,
    #[observe]
    pub query: String,
    #[observe]
    pub selected_idx: usize,
    #[observe]
    pub items: Vec<SuggestItem>,
    pub trigger_start_byte: usize,
    pub trigger_end_byte: usize,
    pub latest_request_id: u64,
}

#[model]
impl LinkSuggest {
    pub fn begin_query(
        &mut self,
        mode: SuggestMode,
        trigger_start: usize,
        trigger_end: usize,
        query: String,
    ) {
        self.latest_request_id = self.latest_request_id.wrapping_add(1);
        self.open = true;
        self.mode_is_hashtag = matches!(mode, SuggestMode::Hashtag);
        self.trigger_start_byte = trigger_start;
        self.trigger_end_byte = trigger_end;
        self.query = query;
        self.selected_idx = 0;
    }

    pub fn latest_request_id(&self) -> u64 {
        self.latest_request_id
    }

    pub fn trigger_start_byte(&self) -> usize {
        self.trigger_start_byte
    }

    pub fn trigger_end_byte(&self) -> usize {
        self.trigger_end_byte
    }

    pub fn set_results(&mut self, request_id: u64, mode: SuggestMode, items: Vec<SuggestItem>) {
        if request_id != self.latest_request_id || !self.open {
            return;
        }
        self.mode_is_hashtag = matches!(mode, SuggestMode::Hashtag);
        self.items = items;
        if self.selected_idx >= self.items.len() {
            self.selected_idx = 0;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.items.clear();
        self.selected_idx = 0;
    }

    pub fn move_up(&mut self) {
        if self.items.is_empty() {
            return;
        }
        if self.selected_idx == 0 {
            self.selected_idx = self.items.len() - 1;
        } else {
            self.selected_idx -= 1;
        }
    }

    pub fn move_down(&mut self) {
        if self.items.is_empty() {
            return;
        }
        self.selected_idx = (self.selected_idx + 1) % self.items.len();
    }

    pub fn mode(&self) -> SuggestMode {
        if self.mode_is_hashtag {
            SuggestMode::Hashtag
        } else {
            SuggestMode::WikiLink
        }
    }

    pub fn selected_page_name(&self) -> Option<String> {
        self.items
            .get(self.selected_idx)
            .map(|it| it.page_name.clone())
    }

    /// Completion target when accepting autocomplete via keyboard (`Enter` / `Tab`):
    /// the highlighted candidate if present, or the trimmed non-empty query for new creation.
    pub fn active_completion_target(&self) -> Option<String> {
        if let Some(name) = self.selected_page_name() {
            return Some(name);
        }
        let query = self.query.trim();
        (!query.is_empty()).then(|| query.to_string())
    }
}
