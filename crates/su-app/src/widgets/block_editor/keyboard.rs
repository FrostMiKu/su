use mirui::input::event::input::{KEY_BACKSPACE, KEY_ESCAPE, KEY_RETURN, TextCommitted};
use mirui::prelude::*;
use mirui::ui::widgets::TextDocument;
use mirui::ui::widgets::text_editing::{TextEditing, TextSelection};
use su_core::model::CoreCmd;

use crate::bridge::{
    CoreBus, accept_suggest_candidate, flush_and_exit_editor, insert_and_focus_block,
    split_and_focus_block,
};
use crate::models::{ActiveEditor, AppState, LinkSuggest};

/// Unified block-editor keyboard handler returning `bool`:
/// - `Cmd/Ctrl + Z/Shift+Z/Y/A/C/X/V`: native undo/redo/select-all/clipboard
/// - `Enter` (no Shift): commit current block and immediately insert & focus a new block below
/// - `Shift + Enter`: passes through (`false`) for soft line break inside the current block
/// - `Backspace` on empty block: deletes the empty block and jumps back to the previous block
/// - `ArrowUp` at start / `ArrowDown` at end: smoothly moves focus to adjacent sibling block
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
    if editor.is_buffering_pending_split() {
        let is_backspace = ev.code == KEY_BACKSPACE || ev.physical == Some(PhysicalKey::Backspace);
        if is_backspace {
            editor.pop_pending_split_char();
            return true;
        }
        if ev.code == KEY_ESCAPE || ev.physical == Some(PhysicalKey::Escape) {
            flush_and_exit_editor(&bus, &editor, &suggest);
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

    // 2. Autocomplete popover navigation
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
            Some(PhysicalKey::Tab) => {
                if let Some(name) = suggest.selected_page_name() {
                    let pos = accept_suggest_candidate(&editor, &suggest, &name);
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
            _ => {}
        }
        if ev.code == KEY_ESCAPE {
            suggest.close();
            return true;
        }
    }

    let Some(block_id) = editor.editing_block_id() else {
        return false;
    };
    let page_name = editor.editing_page_name();

    // 3. Plain Enter -> split at caret (or append empty block when at end) and focus next block
    let is_enter = ev.code == KEY_RETURN || ev.physical == Some(PhysicalKey::Enter);
    if is_enter && !mods.shift {
        if let Some(pname) = page_name {
            let full = editor.edit_draft_text();
            let caret = editors
                .get(node)
                .map(|te| te.cursor())
                .unwrap_or_else(|| editor.cursor_byte())
                .min(full.len());
            if caret < full.len() && full.is_char_boundary(caret) {
                let left = full[..caret].to_string();
                let right = full[caret..].to_string();
                split_and_focus_block(
                    &bus,
                    &editor,
                    &suggest,
                    pname,
                    Some(block_id),
                    Some(left),
                    right,
                );
            } else {
                insert_and_focus_block(&bus, &editor, &suggest, pname, Some(block_id));
            }
            return true;
        }
    }

    // 4. Backspace on an empty block -> delete it and return focus to previous block
    let is_backspace = ev.code == KEY_BACKSPACE || ev.physical == Some(PhysicalKey::Backspace);
    if is_backspace && editor.edit_draft_len() == 0 {
        let prev = page_name
            .as_deref()
            .and_then(|p| state.neighbor_block(p, block_id, -1));
        suggest.close();
        editor.exit_inline_edit();
        bus.send(CoreCmd::DeleteBlock { block_id });
        if let Some(prev_blk) = prev {
            editor.begin_edit_block(prev_blk.id, &prev_blk.page_name, &prev_blk.content);
        }
        return true;
    }

    // 5. Seamless ArrowUp / ArrowDown across adjacent blocks at block boundaries
    if !mods.shift && !primary_mod {
        if ev.physical == Some(PhysicalKey::ArrowUp) && editor.cursor_byte() == 0 {
            if let Some(prev_blk) = page_name
                .as_deref()
                .and_then(|p| state.neighbor_block(p, block_id, -1))
            {
                flush_and_exit_editor(&bus, &editor, &suggest);
                editor.begin_edit_block(prev_blk.id, &prev_blk.page_name, &prev_blk.content);
                return true;
            }
        }
        if ev.physical == Some(PhysicalKey::ArrowDown)
            && editor.cursor_byte() >= editor.edit_draft_len()
        {
            if let Some(next_blk) = page_name
                .as_deref()
                .and_then(|p| state.neighbor_block(p, block_id, 1))
            {
                flush_and_exit_editor(&bus, &editor, &suggest);
                editor.begin_edit_block(next_blk.id, &next_blk.page_name, &next_blk.content);
                return true;
            }
        }
    }

    // 6. Escape -> save and return to clean reading view
    if ev.code == KEY_ESCAPE || ev.physical == Some(PhysicalKey::Escape) {
        flush_and_exit_editor(&bus, &editor, &suggest);
        return true;
    }

    false
}

/// Captures characters typed while a block split is in flight or waiting for focus,
/// and swallows the trailing ghost character (`"z"` / `"y"`) emitted by macOS winit
/// right after `Cmd+Z` / `Cmd+Y`, while passing all normal text commits through (`false`).
#[event]
pub fn on_editor_text_committed(
    ev: event!(TextCommitted),
    editor: model!(ActiveEditor),
) -> bool {
    if editor.is_buffering_pending_split() {
        editor.queue_pending_split_text(ev.text());
        return true;
    }
    if editor.pending_focus_block().is_some() {
        editor.insert_text_before_focus(ev.text());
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

    after.len().saturating_sub(suffix).max(prefix).min(after.len())
}
