use mirui::core::history::HistoryLimits;
use mirui::prelude::*;
use mirui::ui::widgets::TextDocument;
use su_core::model::{SuggestItem, SuggestMode};

pub const AUTOSAVE_DEBOUNCE_MS: u32 = 400;

fn clamp_char_boundary(
    len: usize,
    is_boundary: impl Fn(usize) -> bool,
    byte_offset: usize,
) -> usize {
    let mut pos = byte_offset.min(len);
    while pos > 0 && !is_boundary(pos) {
        pos -= 1;
    }
    pos
}

/// In-flight atomic block split state retained while `CoreCmd::SplitBlock` is executing
/// on the storage worker, capturing any characters typed before `CoreEvent::BlockSplit` arrives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingSplit {
    pub source_block_id: i64,
    pub split_caret: usize,
    pub queued_input: String,
    pub focus_after_create: bool,
}

/// Active unified block editor state across the entire document workspace.
///
/// Notion-style single-buffer editing: whichever block is currently active binds exclusively
/// to `edit_draft`, enabling seamless keyboard flow (`Enter` / `Backspace` / `Up` / `Down`)
/// across blocks without layout jumps.
#[model]
pub struct ActiveEditor {
    pub edit_draft: model!(owned TextDocument),
    #[observe]
    pub editing_block_id: Option<i64>,
    #[observe]
    pub editing_page_name: Option<String>,
    #[observe]
    pub cursor_byte: usize,
    #[observe]
    pub is_dirty: bool,
    pub focused_editor_entity: Option<Entity>,
    pub pending_focus_block: Option<i64>,
    pub pending_focus_byte: Option<usize>,
    pub suppress_commit_char: Option<char>,
    pub debounce_remaining_ms: u32,
    pub autosave_due: bool,
    pub last_edit_revision: u64,
    pub edit_seq: u64,
    pub in_flight_save: Option<(i64, u64)>,
    pub pending_split: Option<PendingSplit>,
    pub detached_split_save: Option<(i64, String)>,
    #[observe]
    pub drag_over_block_id: Option<i64>,
    #[observe]
    pub hovered_block_id: Option<i64>,
    #[observe]
    pub block_menu_target: Option<(i64, String)>,
    pub block_menu_anchor: Option<Entity>,
}

impl Default for ActiveEditor {
    fn default() -> Self {
        let mut edit_draft = TextDocument::indexed();
        edit_draft.enable_history(HistoryLimits::EDITOR_DEFAULT);
        Self {
            edit_draft: edit_draft.into(),
            editing_block_id: None,
            editing_page_name: None,
            cursor_byte: 0,
            is_dirty: false,
            focused_editor_entity: None,
            pending_focus_block: None,
            pending_focus_byte: None,
            suppress_commit_char: None,
            debounce_remaining_ms: 0,
            autosave_due: false,
            last_edit_revision: 0,
            edit_seq: 0,
            in_flight_save: None,
            pending_split: None,
            detached_split_save: None,
            drag_over_block_id: None,
            hovered_block_id: None,
            block_menu_target: None,
            block_menu_anchor: None,
        }
    }
}

#[model]
impl ActiveEditor {
    /// Load a block into the active inline editor with caret at end.
    pub fn begin_edit_block(&mut self, block_id: i64, page_name: &str, content: &str) {
        self.begin_edit_block_at(block_id, page_name, content, content.len());
    }

    pub fn begin_edit_block_at_start(&mut self, block_id: i64, page_name: &str, content: &str) {
        self.begin_edit_block_at(block_id, page_name, content, 0);
    }

    /// Load a block into the active inline editor and place the caret at `cursor_byte`.
    pub fn begin_edit_block_at(
        &mut self,
        block_id: i64,
        page_name: &str,
        content: &str,
        cursor_byte: usize,
    ) {
        self.edit_draft.disable_history();
        let _ = self.edit_draft.set_text(content);
        self.edit_draft.enable_history(HistoryLimits::EDITOR_DEFAULT);
        let safe_pos = clamp_char_boundary(content.len(), |p| content.is_char_boundary(p), cursor_byte);
        self.editing_block_id = Some(block_id);
        self.editing_page_name = Some(page_name.to_string());
        self.pending_focus_block = Some(block_id);
        self.pending_focus_byte = Some(safe_pos);
        self.cursor_byte = safe_pos;
        self.is_dirty = false;
        self.debounce_remaining_ms = 0;
        self.autosave_due = false;
        self.in_flight_save = None;
        if let Some(ref mut pending) = self.pending_split {
            pending.focus_after_create = false;
        }
        self.last_edit_revision = self.edit_draft.revision();
    }

    /// Exit inline block editing cleanly.
    pub fn exit_inline_edit(&mut self) {
        self.clear_active_edit_fields();
        self.pending_split = None;
    }

    /// Leave inline editing while keeping an in-flight split active so any characters typed
    /// before detaching can still be saved when `CoreEvent::BlockSplit` arrives.
    pub fn detach_for_pending_split(&mut self) {
        if let Some(ref mut pending) = self.pending_split {
            pending.focus_after_create = false;
        }
        self.clear_active_edit_fields();
    }

    fn clear_active_edit_fields(&mut self) {
        let _ = self.edit_draft.set_text("");
        self.editing_block_id = None;
        self.editing_page_name = None;
        self.pending_focus_block = None;
        self.pending_focus_byte = None;
        self.is_dirty = false;
        self.debounce_remaining_ms = 0;
        self.autosave_due = false;
        self.in_flight_save = None;
        self.last_edit_revision = self.edit_draft.revision();
    }

    /// Record an in-flight atomic split while keeping the current block editor mounted and intact.
    pub fn begin_pending_split(
        &mut self,
        block_id: i64,
        split_caret: usize,
        focus_after_create: bool,
    ) {
        let safe_caret = self
            .edit_draft
            .read(|s| clamp_char_boundary(s.len(), |p| s.is_char_boundary(p), split_caret));
        self.pending_split = Some(PendingSplit {
            source_block_id: block_id,
            split_caret: safe_caret,
            queued_input: String::new(),
            focus_after_create,
        });
        self.is_dirty = true;
        self.in_flight_save = None;
        self.debounce_remaining_ms = 0;
        self.autosave_due = false;
    }

    pub fn has_pending_split(&self) -> bool {
        self.pending_split.is_some()
    }

    pub fn has_pending_split_for(&self, block_id: i64) -> bool {
        self.pending_split
            .as_ref()
            .is_some_and(|p| p.source_block_id == block_id)
    }

    pub fn queue_pending_split_text(&mut self, text: &str) {
        if let Some(ref mut pending) = self.pending_split {
            pending.queued_input.push_str(text);
        }
    }

    pub fn pop_pending_split_char(&mut self) {
        if let Some(ref mut pending) = self.pending_split {
            pending.queued_input.pop();
        }
    }

    /// Capture text typed while a newly activated block editor is waiting for mount/focus.
    pub fn insert_text_before_focus(&mut self, text: &str) {
        if text.is_empty() || self.editing_block_id.is_none() {
            return;
        }
        let target = self.pending_focus_byte.unwrap_or(self.cursor_byte);
        let pos = self
            .edit_draft
            .read(|s| clamp_char_boundary(s.len(), |p| s.is_char_boundary(p), target));
        let _ = self.edit_draft.replace(pos..pos, text);
        let new_pos = pos + text.len();
        self.cursor_byte = new_pos;
        self.pending_focus_byte = Some(new_pos);
        self.last_edit_revision = self.edit_draft.revision();
        self.mark_edited();
    }

    /// Complete an atomic split when `CoreEvent::BlockSplit` arrives:
    /// opens the newly created block with the caret at its start (right after any text
    /// typed during the in-flight window). Records `detached_split_save` if the editor had
    /// already detached and queued text needs an immediate follow-up save.
    pub fn complete_pending_split(
        &mut self,
        original_block_id: i64,
        new_block_id: i64,
        new_page_name: &str,
        new_content: &str,
        focus_after_create: bool,
    ) {
        if let Some(pending) = self
            .pending_split
            .take_if(|p| p.source_block_id == original_block_id)
        {
            let queued = pending.queued_input;
            let should_focus = focus_after_create && pending.focus_after_create;
            let combined = if queued.is_empty() {
                new_content.to_string()
            } else {
                format!("{queued}{new_content}")
            };
            if should_focus {
                let cursor_pos = queued.len();
                self.begin_edit_block_at(new_block_id, new_page_name, &combined, cursor_pos);
                if !queued.is_empty() {
                    self.mark_edited();
                }
            } else if !queued.is_empty() {
                self.detached_split_save = Some((new_block_id, combined.trim_end().to_string()));
            }
            return;
        }

        if focus_after_create {
            self.begin_edit_block_at_start(new_block_id, new_page_name, new_content);
        }
    }

    pub fn detached_split_save(&self) -> Option<(i64, String)> {
        self.detached_split_save.clone()
    }

    pub fn clear_detached_split_save(&mut self) {
        self.detached_split_save = None;
    }

    /// Handle `CoreEvent::BlockSaveFailed`: keep the block's draft dirty, clear any
    /// failed split/save flight state, and preserve the original text intact in the editor.
    pub fn handle_block_save_failed(&mut self, block_id: i64) {
        if let Some(pending) = self
            .pending_split
            .take_if(|p| p.source_block_id == block_id)
        {
            if self.editing_block_id == Some(block_id) {
                if !pending.queued_input.is_empty() {
                    let pos = self.edit_draft.read(|s| {
                        clamp_char_boundary(s.len(), |p| s.is_char_boundary(p), pending.split_caret)
                    });
                    let _ = self.edit_draft.replace(pos..pos, &pending.queued_input);
                    let new_pos = pos + pending.queued_input.len();
                    self.cursor_byte = new_pos;
                    self.pending_focus_block = Some(block_id);
                    self.pending_focus_byte = Some(new_pos);
                    self.last_edit_revision = self.edit_draft.revision();
                }
                self.edit_seq = self.edit_seq.wrapping_add(1);
                self.is_dirty = true;
                self.in_flight_save = None;
                self.debounce_remaining_ms = 0;
                self.autosave_due = false;
            }
            return;
        }

        if self.editing_block_id == Some(block_id) {
            self.is_dirty = true;
            if self.in_flight_save.is_some_and(|(id, _)| id == block_id) {
                self.in_flight_save = None;
            }
        }
    }

    pub fn set_focused_editor_entity(&mut self, entity: Option<Entity>) {
        self.focused_editor_entity = entity;
    }

    pub fn focused_editor_entity(&self) -> Option<Entity> {
        self.focused_editor_entity
    }

    pub fn pending_focus_block(&self) -> Option<i64> {
        self.pending_focus_block
    }

    pub fn pending_focus_byte(&self) -> Option<usize> {
        self.pending_focus_byte
    }

    pub fn clear_pending_focus(&mut self) {
        self.pending_focus_block = None;
        self.pending_focus_byte = None;
    }

    pub fn update_cursor(&mut self, cursor: usize) {
        self.cursor_byte = cursor;
    }

    pub fn mark_edited(&mut self) {
        self.edit_seq = self.edit_seq.wrapping_add(1);
        self.is_dirty = true;
        self.debounce_remaining_ms = AUTOSAVE_DEBOUNCE_MS;
        self.autosave_due = false;
    }

    /// Record that an `UpdateBlock` command was dispatched for the current edit sequence
    /// while keeping `is_dirty` true until `ack_block_saved` confirms persistence.
    pub fn mark_save_dispatched(&mut self, block_id: i64) {
        self.in_flight_save = Some((block_id, self.edit_seq));
        self.debounce_remaining_ms = 0;
        self.autosave_due = false;
    }

    /// Acknowledge a persisted `CoreEvent::BlockSaved` (`is_new == false`) for `block_id`.
    /// Clears `is_dirty` strictly when the acknowledged save covers the latest draft state.
    pub fn ack_block_saved(&mut self, block_id: i64) {
        if self.pending_split.is_none()
            && self.editing_block_id == Some(block_id)
            && self.in_flight_save == Some((block_id, self.edit_seq))
            && self.edit_draft.revision() == self.last_edit_revision
        {
            self.is_dirty = false;
            self.in_flight_save = None;
            self.debounce_remaining_ms = 0;
            self.autosave_due = false;
        }
    }

    /// Returns true when the active editor has edits not yet acknowledged as saved,
    /// including edits made on the current frame before `bridge_tick` observes the revision.
    pub fn has_unsaved_changes(&self) -> bool {
        self.editing_block_id.is_some()
            && (self.is_dirty || self.edit_draft.revision() != self.last_edit_revision)
    }

    /// Returns true while a debounce countdown or due autosave needs active frame pacing.
    pub fn needs_debounce_tick(&self) -> bool {
        self.editing_block_id.is_some()
            && self.pending_split.is_none()
            && self.is_dirty
            && (self.debounce_remaining_ms > 0 || self.autosave_due)
    }

    pub fn last_edit_revision(&self) -> u64 {
        self.last_edit_revision
    }

    pub fn set_last_edit_revision(&mut self, rev: u64) {
        self.last_edit_revision = rev;
    }

    pub fn autosave_due(&self) -> bool {
        self.autosave_due
    }

    /// Tick debounce timer; sets `autosave_due` when debounce expires.
    pub fn tick_debounce(&mut self, dt_ms: u32) {
        if !self.is_dirty
            || self.editing_block_id.is_none()
            || self.pending_split.is_some()
            || self.debounce_remaining_ms == 0
        {
            return;
        }
        self.debounce_remaining_ms = self.debounce_remaining_ms.saturating_sub(dt_ms);
        if self.debounce_remaining_ms == 0 {
            self.autosave_due = true;
        }
    }

    pub fn edit_draft_text(&self) -> String {
        self.edit_draft.read(|s| s.to_string())
    }

    pub fn edit_draft_len(&self) -> usize {
        self.edit_draft.len()
    }

    pub fn undo_active_draft(&mut self) {
        self.suppress_commit_char = Some('z');
        let _ = self.edit_draft.undo();
    }

    pub fn redo_active_draft(&mut self) {
        self.suppress_commit_char = Some('z');
        let _ = self.edit_draft.redo();
    }

    pub fn redo_active_draft_with_key(&mut self, key_char: char) {
        self.suppress_commit_char = Some(key_char.to_ascii_lowercase());
        let _ = self.edit_draft.redo();
    }

    /// Check whether a committed character matches a pending shortcut ghost char (e.g. `"z"` after `Cmd+Z`).
    pub fn should_suppress_commit(&self, committed: &str) -> bool {
        let Some(expected) = self.suppress_commit_char else {
            return false;
        };
        let mut chars = committed.chars();
        matches!((chars.next(), chars.next()), (Some(ch), None) if ch.to_ascii_lowercase() == expected)
    }

    pub fn clear_suppressed_commit(&mut self) {
        self.suppress_commit_char = None;
    }

    pub fn set_drag_over_block(&mut self, block_id: Option<i64>) {
        self.drag_over_block_id = block_id;
    }

    pub fn set_hovered_block(&mut self, block_id: i64, hovered: bool) {
        if hovered {
            self.hovered_block_id = Some(block_id);
        } else if self.hovered_block_id == Some(block_id) {
            self.hovered_block_id = None;
        }
    }

    pub fn open_block_menu(&mut self, block_id: i64, page_name: String, anchor: Entity) {
        if self
            .block_menu_target
            .as_ref()
            .is_some_and(|(id, _)| *id == block_id)
        {
            self.block_menu_target = None;
            self.block_menu_anchor = None;
        } else {
            self.block_menu_target = Some((block_id, page_name));
            self.block_menu_anchor = Some(anchor);
        }
    }

    pub fn close_block_menu(&mut self) {
        self.block_menu_target = None;
        self.block_menu_anchor = None;
    }

    pub fn block_menu_anchor(&self) -> Option<Entity> {
        self.block_menu_anchor
    }

    /// Apply an autocomplete insertion into the active block draft and schedule
    /// syncing the live `TextEditing` caret to the end of the inserted link.
    pub fn apply_completion(&mut self, start: usize, end: usize, replacement: &str) {
        let current_len = self.edit_draft.len();
        let safe_end = end.min(current_len);
        let safe_start = start.min(safe_end);
        let _ = self.edit_draft.replace(safe_start..safe_end, replacement);
        let new_cursor = safe_start + replacement.len();
        self.cursor_byte = new_cursor;
        self.pending_focus_block = self.editing_block_id;
        self.pending_focus_byte = Some(new_cursor);
        self.edit_seq = self.edit_seq.wrapping_add(1);
        self.is_dirty = true;
        self.debounce_remaining_ms = AUTOSAVE_DEBOUNCE_MS;
        self.autosave_due = false;
        self.last_edit_revision = self.edit_draft.revision();
    }
}

/// Dual-mode inline autocomplete popover state (WikiLink `[[`/`【【` and Hashtag `#`/`＃`).
#[model]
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

impl Default for LinkSuggest {
    fn default() -> Self {
        Self {
            open: false,
            mode_is_hashtag: false,
            query: String::new(),
            selected_idx: 0,
            items: Vec::new(),
            trigger_start_byte: 0,
            trigger_end_byte: 0,
            latest_request_id: 0,
        }
    }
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
}
