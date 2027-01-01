use super::{BlockAction, Document, DocumentKey, Session};
use crate::widgets::block_editor::selection_position::SelectionAnchor;
use mirui::core::history::HistoryLimits;
use mirui::prelude::*;
use mirui::ui::widgets::TextDocument;
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use su_core::model::{Block, CoreCmd};

pub const AUTOSAVE_DEBOUNCE_MS: u32 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SelectionBar {
    pub node: Entity,
    pub generation: u64,
}

#[model]
pub struct ActiveEditor {
    sessions: RefCell<HashMap<DocumentKey, Session>>,
    active: Option<Session>,
    excerpt_target: Option<String>,
    sequence: std::cell::Cell<u64>,
    #[observe]
    pub focused_editor_entity: Option<Entity>,
    #[observe]
    pub selection_anchor: Option<SelectionAnchor>,
    #[observe]
    pub hyperlink_form: Option<SelectionBar>,
    restore_focus: Option<Entity>,
    pub hyperlink_input: model!(owned TextDocument),
    #[observe]
    pub hyperlink_error: bool,
    #[observe]
    pub block_menu_target: Option<(usize, DocumentKey)>,
    pub block_menu_anchor: Option<Entity>,
    #[observe]
    pub grips: HashMap<DocumentKey, Vec<i32>>,
    #[observe]
    pub hovered: Option<(DocumentKey, usize)>,
}

impl Default for ActiveEditor {
    fn default() -> Self {
        let mut hyperlink_input = TextDocument::new();
        hyperlink_input.enable_history(HistoryLimits::EDITOR_DEFAULT);
        Self {
            sessions: Default::default(),
            active: None,
            excerpt_target: None,
            sequence: Default::default(),
            focused_editor_entity: None,
            selection_anchor: None,
            hyperlink_form: None,
            restore_focus: None,
            hyperlink_input: hyperlink_input.into(),
            hyperlink_error: false,
            block_menu_target: None,
            block_menu_anchor: None,
            grips: Default::default(),
            hovered: None,
        }
    }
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
        self.hyperlink_form = None;
        self.restore_focus = None;
        self.selection_anchor = None;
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
        self.hyperlink_form = None;
        self.restore_focus = None;
        self.selection_anchor = None;
        self.excerpt_target = None;
        if let Some(doc) = self.active.take() {
            let mut doc = doc.borrow_mut();
            doc.appending = false;
            doc.preedit = None;
            doc.drag_line = None;
            doc.show_selection_bar = false;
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

    pub fn selection_bar(&self) -> Option<SelectionBar> {
        self.selection_anchor.map(|anchor| anchor.bar)
    }

    pub fn set_selection_anchor(&mut self, anchor: Option<SelectionAnchor>) {
        self.selection_anchor = anchor;
        if self.hyperlink_form.is_some() && self.hyperlink_form != self.selection_bar() {
            self.close_hyperlink();
        }
    }

    pub fn edit_hyperlink(&mut self, bar: SelectionBar, url: String) {
        if self.selection_bar() != Some(bar) {
            return;
        }
        self.hyperlink_input.disable_history();
        let _ = self.hyperlink_input.set_capacity(8192.max(url.len()));
        let _ = self.hyperlink_input.set_text(&url);
        self.hyperlink_input
            .enable_history(mirui::core::history::HistoryLimits::EDITOR_DEFAULT);
        self.hyperlink_error = false;
        self.hyperlink_form = Some(bar);
    }

    pub fn report_invalid_hyperlink(&mut self) {
        self.hyperlink_error = true;
    }

    pub fn close_hyperlink(&mut self) {
        // Wait for the modal focus scope to unmount before returning to the page.
        if let Some(form) = self.hyperlink_form.take() {
            self.restore_focus = Some(form.node);
        }
    }

    pub fn requested_focus(&self) -> Option<Entity> {
        self.restore_focus
    }

    pub fn dismiss_selection_bar(&mut self, bar: SelectionBar) {
        if self.selection_bar() == Some(bar) {
            if let Some(session) = &self.active {
                let mut doc = session.borrow_mut();
                if doc.generation == bar.generation {
                    doc.show_selection_bar = false;
                }
            }
            self.selection_anchor = None;
        }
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
