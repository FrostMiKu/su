use mirui::prelude::*;
use mirui::ui::widgets::TextDocument;
use mirui::ui::widgets::text_editing::{TextEditing, TextSelection};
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
