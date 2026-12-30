use mirui::input::event::input::{
    KEY_BACKSPACE, KEY_DELETE, KEY_ESCAPE, KEY_LEFT, KEY_RETURN, KEY_RIGHT, KEY_TAB, KEY_UNKNOWN,
    TextCommitted,
};
use mirui::prelude::*;
use mirui::ui::widgets::TextDocument;
use mirui::ui::widgets::text_editing::{TextEditing, TextSelection};
use su_core::model::{BlockDirection, CoreCmd};

use crate::bridge::{
    CoreBus, accept_suggest_candidate, begin_block_edit, buffer_editor_text, flush_and_exit_editor,
    save_block, split_and_focus_block,
};
use crate::models::{ActiveEditor, AppState, LinkSuggest};
use crate::widgets::block_editor::markdown_edit::{EnterAction, resolve_enter, resolve_tab};

/// Unified block-editor keyboard handler returning `bool`:
/// - `Cmd/Ctrl + Z/Shift+Z/Y/A/C/X/V`: native undo/redo/select-all/clipboard
/// - `Enter` (no Shift): commit current block and immediately insert & focus a new block below
/// - `Shift + Enter`: passes through (`false`) for soft line break inside the current block
/// - Plain arrows cross block boundaries and Backspace/Delete join adjacent blocks.
/// - `Esc`: saves and exits editing mode
#[event]
#[allow(clippy::too_many_arguments)]
pub fn on_editor_key(
    node: entity!(),
    ev: event!(Key),
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    editors: query!(mut TextEditing),
    commands: commands!(),
) -> bool {
    if !ev.pressed {
        return false;
    }
    if editor.is_buffering_pending_edit() {
        if matches!(
            BoundaryAction::from_key(ev),
            Some(BoundaryAction::Merge(BlockDirection::Previous))
        ) {
            editor.pop_pending_edit_char();
            return true;
        }
        if ev.code == KEY_ESCAPE || ev.physical == Some(PhysicalKey::Escape) {
            flush_and_exit_editor(bus, editor, suggest);
            return true;
        }
        return true;
    }
    let mods = ev.modifiers.unwrap_or_default();
    let primary_mod = (mods.meta || mods.control) && !mods.alt;

    // 1. Standard desktop editing shortcuts (restoring exact caret position on undo/redo)
    if primary_mod {
        match ev.physical {
            Some(PhysicalKey::KeyZ) => {
                let before = editor.edit_draft_text();
                if mods.shift {
                    editor.redo_active_draft();
                } else {
                    editor.undo_active_draft();
                }
                let after = editor.edit_draft_text();
                let pos = cursor_after_diff(&before, &after);
                if let Some(mut te) = editors.get(node) {
                    let _ = te.set_selection(TextSelection {
                        anchor: pos,
                        cursor: pos,
                    });
                }
                editor.update_cursor(pos);
                return true;
            }
            Some(PhysicalKey::KeyY) => {
                let before = editor.edit_draft_text();
                editor.redo_active_draft_with_key('y');
                let after = editor.edit_draft_text();
                let pos = cursor_after_diff(&before, &after);
                if let Some(mut te) = editors.get(node) {
                    let _ = te.set_selection(TextSelection {
                        anchor: pos,
                        cursor: pos,
                    });
                }
                editor.update_cursor(pos);
                return true;
            }
            Some(PhysicalKey::KeyA) => {
                commands.selection().select_all(node);
                return true;
            }
            Some(PhysicalKey::KeyC) => {
                commands.clipboard().copy(node);
                return true;
            }
            Some(PhysicalKey::KeyX) => {
                commands.clipboard().cut(node);
                return true;
            }
            Some(PhysicalKey::KeyV) => {
                commands.clipboard().paste(node);
                return true;
            }
            _ => {}
        }
    }

    // 2. Autocomplete popover navigation & acceptance (`Up` / `Down` / `Enter` / `Tab` / `Esc`)
    let is_enter = ev.code == KEY_RETURN || ev.physical == Some(PhysicalKey::Enter);
    let is_tab = ev.code == KEY_TAB || ev.physical == Some(PhysicalKey::Tab);
    if suggest.open() {
        match ev.physical {
            Some(PhysicalKey::ArrowUp) => {
                suggest.move_up();
                return true;
            }
            Some(PhysicalKey::ArrowDown) => {
                suggest.move_down();
                return true;
            }
            Some(PhysicalKey::Escape) => {
                suggest.close();
                return true;
            }
            _ => {}
        }
        if ev.code == KEY_ESCAPE {
            suggest.close();
            return true;
        }
        if mods == Default::default()
            && (is_enter || is_tab)
            && let Some(name) = suggest.active_completion_target()
        {
            let pos = accept_suggest_candidate(editor, suggest, &name);
            if let Some(mut te) = editors.get(node) {
                let clamped = pos.min(te.len());
                let _ = te.set_selection(TextSelection {
                    anchor: clamped,
                    cursor: clamped,
                });
                editor.update_cursor(clamped);
                editor.clear_pending_focus();
            }
            return true;
        }
    }

    let Some(block_id) = editor.editing_block_id() else {
        return false;
    };
    let page_name = editor.editing_page_name();

    // 3. Plain Enter -> continue Markdown containers (code block / list / blockquote)
    // in place, or split/create the next block for paragraphs, headings, and exited containers.
    if is_enter
        && mods == Default::default()
        && let Some(pname) = page_name
    {
        let full = editor.edit_draft_text();
        let (sel_start, sel_end) = editors
            .get(node)
            .map(|te| {
                let range = te.selection().range();
                (range.start, range.end)
            })
            .unwrap_or_else(|| {
                let pos = editor.cursor_byte().min(full.len());
                (pos, pos)
            });
        match resolve_enter(&full, sel_start, sel_end) {
            EnterAction::EditInPlace {
                replace_range,
                insert,
                new_cursor,
            } => {
                let _ = editor.edit_draft().replace(replace_range, &insert);
                if let Some(mut te) = editors.get(node) {
                    let clamped = new_cursor.min(te.len());
                    let _ = te.set_selection(TextSelection {
                        anchor: clamped,
                        cursor: clamped,
                    });
                    editor.update_cursor(clamped);
                    editor.clear_pending_focus();
                }
            }
            EnterAction::SplitBlock { left, right } => {
                split_and_focus_block(
                    bus,
                    editor,
                    suggest,
                    pname,
                    Some(block_id),
                    Some(left),
                    right,
                );
            }
        }
        return true;
    }

    // 3b. Tab / Shift+Tab -> indent or outdent list items and fenced code block lines.
    if is_tab && !mods.control && !mods.meta && !mods.alt {
        let full = editor.edit_draft_text();
        let (sel_start, sel_end) = editors
            .get(node)
            .map(|te| {
                let range = te.selection().range();
                (range.start, range.end)
            })
            .unwrap_or_else(|| {
                let pos = editor.cursor_byte().min(full.len());
                (pos, pos)
            });
        if let Some(edit) = resolve_tab(&full, sel_start, sel_end, mods.shift) {
            if !edit.replace_range.is_empty() || !edit.insert.is_empty() {
                let _ = editor.edit_draft().replace(edit.replace_range, &edit.insert);
            }
            if let Some(mut te) = editors.get(node) {
                let clamped = edit.new_cursor.min(te.len());
                let _ = te.set_selection(TextSelection {
                    anchor: clamped,
                    cursor: clamped,
                });
                editor.update_cursor(clamped);
                editor.clear_pending_focus();
            }
            return true;
        }
    }

    // 4. Only an unmodified key at a collapsed caret can cross a block boundary.
    if mods == Default::default()
        && let Some(action) = BoundaryAction::from_key(ev)
        && let Some(input) = editors.get(node)
        && action.at_boundary(input.selection(), input.len())
        && let Some(page) = page_name
        && let Some(neighbor) = state.neighbor_block(&page, block_id, action.direction())
    {
        suggest.close();
        match action {
            BoundaryAction::Move(direction) => {
                if editor.has_unsaved_changes() {
                    let content = editor.edit_draft_text();
                    state.set_block_draft(block_id, &content);
                    save_block(bus, editor, block_id, content, false);
                }
                let caret = match direction {
                    BlockDirection::Previous => neighbor.content.len(),
                    BlockDirection::Next => 0,
                };
                editor.begin_edit_block_at(neighbor.id, &page, &neighbor.content, caret);
            }
            BoundaryAction::Merge(direction) => {
                let edit_id = begin_block_edit(editor, block_id, input.cursor());
                bus.send(CoreCmd::MergeBlocks {
                    edit_id,
                    block_id,
                    neighbor_id: neighbor.id,
                    direction,
                    content: editor.edit_draft_text(),
                });
            }
        }
        return true;
    }

    // 5. Escape -> save and return to clean reading view
    if ev.code == KEY_ESCAPE || ev.physical == Some(PhysicalKey::Escape) {
        flush_and_exit_editor(bus, editor, suggest);
        return true;
    }

    false
}

#[derive(Clone, Copy)]
enum BoundaryAction {
    Move(BlockDirection),
    Merge(BlockDirection),
}

impl BoundaryAction {
    fn from_key(key: &Key) -> Option<Self> {
        use BlockDirection::{Next, Previous};
        use PhysicalKey::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Backspace, Delete};
        match (key.code, key.physical) {
            (KEY_BACKSPACE, _) | (KEY_UNKNOWN, Some(Backspace)) => Some(Self::Merge(Previous)),
            (KEY_DELETE, _) | (KEY_UNKNOWN, Some(Delete)) => Some(Self::Merge(Next)),
            (KEY_LEFT, _) | (KEY_UNKNOWN, Some(ArrowLeft | ArrowUp)) => Some(Self::Move(Previous)),
            (KEY_RIGHT, _) | (KEY_UNKNOWN, Some(ArrowRight | ArrowDown)) => Some(Self::Move(Next)),
            _ => None,
        }
    }

    fn direction(self) -> BlockDirection {
        match self {
            Self::Move(direction) | Self::Merge(direction) => direction,
        }
    }

    fn at_boundary(self, selection: TextSelection, len: usize) -> bool {
        let boundary = match self.direction() {
            BlockDirection::Previous => 0,
            BlockDirection::Next => len,
        };
        selection.anchor == boundary && selection.cursor == boundary
    }
}

/// Buffers typing until a split, merge, or focus change completes,
/// and swallows the trailing ghost character (`"z"` / `"y"`) emitted by macOS winit
/// right after `Cmd+Z` / `Cmd+Y`, while passing all normal text commits through (`false`).
#[event]
pub fn on_editor_text_committed(ev: event!(TextCommitted), editor: model!(ActiveEditor)) -> bool {
    if buffer_editor_text(editor, ev.text()) {
        return true;
    }
    let suppress = editor.should_suppress_commit(ev.text());
    editor.clear_suppressed_commit();
    suppress
}

/// Standard desktop editing shortcuts (`Cmd/Ctrl + Z/Shift+Z/Y/A/C/X/V`) for single-line fields.
#[event]
pub fn on_single_line_key(
    node: entity!(),
    ev: event!(Key),
    doc: model!(TextDocument),
    editors: query!(mut TextEditing),
    commands: commands!(),
) -> bool {
    if !ev.pressed {
        return false;
    }
    let mods = ev.modifiers.unwrap_or_default();
    if !((mods.meta || mods.control) && !mods.alt) {
        return false;
    }
    match ev.physical {
        Some(PhysicalKey::KeyZ) => {
            let before = doc.read(|s| s.to_string());
            if mods.shift {
                let _ = doc.redo();
            } else {
                let _ = doc.undo();
            }
            let after = doc.read(|s| s.to_string());
            let pos = cursor_after_diff(&before, &after);
            if let Some(mut te) = editors.get(node) {
                let _ = te.set_selection(TextSelection {
                    anchor: pos,
                    cursor: pos,
                });
            }
            true
        }
        Some(PhysicalKey::KeyY) => {
            let before = doc.read(|s| s.to_string());
            let _ = doc.redo();
            let after = doc.read(|s| s.to_string());
            let pos = cursor_after_diff(&before, &after);
            if let Some(mut te) = editors.get(node) {
                let _ = te.set_selection(TextSelection {
                    anchor: pos,
                    cursor: pos,
                });
            }
            true
        }
        Some(PhysicalKey::KeyA) => {
            commands.selection().select_all(node);
            true
        }
        Some(PhysicalKey::KeyC) => {
            commands.clipboard().copy(node);
            true
        }
        Some(PhysicalKey::KeyX) => {
            commands.clipboard().cut(node);
            true
        }
        Some(PhysicalKey::KeyV) => {
            commands.clipboard().paste(node);
            true
        }
        _ => false,
    }
}

/// Compute the UTF-8 byte offset right at the end of the changed region between `before` and `after`
/// so Undo/Redo places the caret exactly where the text changed.
fn cursor_after_diff(before: &str, after: &str) -> usize {
    let mut prefix = 0usize;
    for (ca, cb) in before.chars().zip(after.chars()) {
        if ca == cb {
            prefix += ca.len_utf8();
        } else {
            break;
        }
    }

    let b_rem = &before[prefix..];
    let a_rem = &after[prefix..];
    let mut suffix = 0usize;
    for (ca, cb) in b_rem.chars().rev().zip(a_rem.chars().rev()) {
        if ca == cb {
            suffix += ca.len_utf8();
        } else {
            break;
        }
    }

    after
        .len()
        .saturating_sub(suffix)
        .max(prefix)
        .min(after.len())
}
