use super::{
    PageEditor, code_block, format,
    layout::Layout,
    markdown_edit::{EnterAction, resolve_enter, resolve_tab},
};
use crate::bridge::{accept_suggest_candidate, update_suggestions};
use crate::dates;
use crate::models::Document;
use mirui::input::event::input::{
    KEY_BACKSPACE, KEY_DELETE, KEY_END, KEY_ESCAPE, KEY_HOME, KEY_LEFT, KEY_RETURN, KEY_RIGHT,
    KEY_TAB, KeyModifiers,
};
use mirui::prelude::*;
use mirui::ui::widgets::{EditorCursor, TextEditKind};
use su_core::parser::BLOCK_BREAK;

fn word_step(text: &str, mut pos: usize, left: bool) -> usize {
    let mut word = false;
    while let Some(c) = if left {
        text[..pos].chars().next_back()
    } else {
        text[pos..].chars().next()
    } {
        if c.is_alphanumeric() || c == '_' {
            word = true;
        } else if word {
            break;
        }
        if left {
            pos -= c.len_utf8();
        } else {
            pos += c.len_utf8();
        }
    }
    pos
}

fn horizontal(doc: &Document, left: bool, mods: KeyModifiers) -> usize {
    let head = doc.selection.cursor;
    if mods.meta {
        let range = &doc.syntax.lines[doc.line()].source;
        return if left { range.start } else { range.end };
    }
    doc.buffer.read(|s| {
        if mods.alt || mods.control {
            return s.floor_grapheme_boundary(word_step(&s.to_string(), head, left));
        }
        if left {
            s.prev_grapheme_boundary(head).unwrap_or(0)
        } else {
            s.next_grapheme_boundary(head).unwrap_or(s.len())
        }
    })
}

fn delete(doc: &mut Document, left: bool, mods: KeyModifiers) {
    if doc.appending {
        if left {
            doc.select(doc.selection);
        }
        return;
    }
    let selection = doc.selection;
    if !selection.is_empty() {
        doc.insert("", TextEditKind::Other);
        return;
    }
    let pos = selection.cursor;
    let target = horizontal(doc, left, mods);
    let mut range = target.min(pos)..target.max(pos);
    if !mods.meta && !mods.alt && !mods.control && !doc.syntax.lines[doc.line()].code {
        doc.buffer.read_str(|text| {
            if left && text[..pos].ends_with(BLOCK_BREAK) {
                range.start = pos - BLOCK_BREAK.len();
            }
            if !left && text[pos..].starts_with(BLOCK_BREAK) {
                range.end = pos + BLOCK_BREAK.len();
            }
        });
    }
    doc.replace(
        range.clone(),
        "",
        EditorCursor::caret(range.start),
        TextEditKind::Delete,
    );
}

fn motion(doc: &mut Document, layout: &Layout, key: PhysicalKey, mods: KeyModifiers) {
    use PhysicalKey::*;
    let current = doc.selection;
    let head = current.cursor;
    if doc.appending {
        if matches!(key, ArrowDown | ArrowRight | End | Home) {
            return;
        }
        if key == ArrowLeft {
            doc.select(current);
            return;
        }
    }
    let mut preferred = None;
    let mut append = false;
    let next = match key {
        ArrowLeft | ArrowRight => {
            let left = key == ArrowLeft;
            if !mods.shift && !current.is_empty() && !mods.meta && !mods.control && !mods.alt {
                if left {
                    current.range().start
                } else {
                    current.range().end
                }
            } else {
                horizontal(doc, left, mods)
            }
        }
        Home | End if mods.control || mods.meta => {
            if key == Home {
                0
            } else {
                doc.buffer.len()
            }
        }
        Home | End => {
            let point = layout.position(doc.line(), head);
            layout.offset(
                if key == Home {
                    Fixed::ZERO
                } else {
                    Fixed::from_int(layout.width + 1)
                },
                point.y + point.h / 2,
            )
        }
        ArrowUp | ArrowDown if mods.meta || mods.control => {
            if key == ArrowUp {
                0
            } else {
                doc.buffer.len()
            }
        }
        ArrowUp | ArrowDown | PageUp | PageDown => {
            let point = layout.position(
                if doc.appending {
                    doc.syntax.lines.len()
                } else {
                    doc.line()
                },
                head,
            );
            let x = current.preferred_x.unwrap_or(point.x);
            preferred = Some(x);
            let up = matches!(key, ArrowUp | PageUp);
            let distance = if matches!(key, PageUp | PageDown) {
                point.h * 12
            } else {
                Fixed::from_int(3)
            };
            let y = if up {
                point.y - distance
            } else {
                point.y + point.h + distance
            };
            if y < Fixed::ZERO {
                0
            } else if y >= layout.height {
                doc.buffer.len()
            } else {
                layout.vertical_offset(x, y, up).unwrap_or_else(|| {
                    append = !mods.shift
                        && doc.syntax.lines[doc.line()].code
                        && doc.continuation_row() == Some(doc.syntax.lines.len());
                    doc.buffer.len()
                })
            }
        }
        _ => return,
    };
    let next = doc
        .buffer
        .read(|s| s.floor_grapheme_boundary(next.min(s.len())));
    let mut selection = EditorCursor::new(if mods.shift { current.anchor } else { next }, next);
    selection.preferred_x = preferred;
    doc.select(selection);
    doc.appending = append;
}

fn newline(doc: &mut Document, soft: bool) {
    if doc.appending {
        doc.appending = false;
        if !code_block::exit(doc) {
            doc.insert(BLOCK_BREAK, TextEditKind::Other);
        }
        return;
    }
    if code_block::enter(doc, soft) {
        return;
    }
    if soft {
        doc.insert("\n", TextEditKind::Other);
        return;
    }
    if super::table::enter(doc) {
        return;
    }
    let range = doc.selection.range();
    let text = doc.text();
    if text[range.clone()].contains('\n') {
        doc.insert(BLOCK_BREAK, TextEditKind::Other);
        return;
    }
    match resolve_enter(&text, range.start, range.end) {
        EnterAction::EditInPlace {
            replace_range,
            insert,
            new_cursor,
        } => doc.edit(replace_range, &insert, new_cursor),
        EnterAction::ParagraphBreak(range) => {
            let cursor = range.start + BLOCK_BREAK.len();
            doc.edit(range, BLOCK_BREAK, cursor);
        }
    }
}

fn calendar_key(editor: &PageEditor, key: PhysicalKey, mods: KeyModifiers) -> bool {
    use PhysicalKey::*;
    let Some(day) = editor.suggest.menu().calendar_date() else {
        return false;
    };
    if mods.alt || (mods.shift && !matches!(key, PageUp | PageDown)) {
        return false;
    }
    let next = match key {
        ArrowLeft => dates::add_days(day, -1),
        ArrowRight => dates::add_days(day, 1),
        ArrowUp => dates::add_days(day, -7),
        ArrowDown => dates::add_days(day, 7),
        PageUp => dates::add_months(day, if mods.shift { -12 } else { -1 }),
        PageDown => dates::add_months(day, if mods.shift { 12 } else { 1 }),
        Home => Some(dates::today()),
        Enter | Tab => return super::commands::select_date(&editor.editor, &editor.suggest, day),
        _ => return false,
    };
    if let Some(next) = next {
        editor.suggest.show_calendar(next);
    }
    true
}

#[event]
pub fn key(
    node: entity!(),
    ev: event!(Key),
    editors: query!(PageEditor),
    commands: commands!(),
) -> bool {
    use PhysicalKey::*;
    let Some(e) = editors.get(node) else {
        return false;
    };
    if !ev.pressed {
        return false;
    }
    let mods = ev.modifiers.unwrap_or_default();
    let primary = (mods.meta || mods.control) && !mods.alt;
    let physical = match ev.code {
        KEY_RETURN => Some(Enter),
        KEY_TAB => Some(Tab),
        KEY_BACKSPACE => Some(Backspace),
        KEY_DELETE => Some(Delete),
        KEY_LEFT => Some(ArrowLeft),
        KEY_RIGHT => Some(ArrowRight),
        KEY_ESCAPE => Some(Escape),
        KEY_HOME => Some(Home),
        KEY_END => Some(End),
        _ => ev.physical,
    };
    let Some(k) = physical else {
        return false;
    };
    if e.session.borrow().preedit.is_some() {
        return false;
    }
    if primary {
        if let Some(tool) = format::TOOLS.iter().find(|tool| {
            tool.shortcut
                .is_some_and(|(key, shift, _)| k == key && mods.shift == shift)
        }) {
            let applied = format::apply(&mut e.session.borrow_mut(), tool.kind);
            if applied {
                e.suggest.close();
            }
            return applied;
        }
        match k {
            Enter if !mods.shift => {
                let exited = code_block::exit(&mut e.session.borrow_mut());
                if exited {
                    e.suggest.close();
                }
                return exited;
            }
            KeyA => commands.selection().select_all(node),
            KeyC => commands.clipboard().copy(node),
            KeyX => commands.clipboard().cut(node),
            KeyV => commands.clipboard().paste(node),
            KeyZ | KeyY => {
                let mut doc = e.session.borrow_mut();
                doc.history(mods.shift || k == KeyY);
                doc.suppressed = Some(if k == KeyY { 'y' } else { 'z' });
                e.suggest.close();
            }
            _ => {
                return match k {
                    ArrowLeft | ArrowRight | ArrowUp | ArrowDown | Home | End | PageUp
                    | PageDown => {
                        motion(&mut e.session.borrow_mut(), &e.layout.borrow(), k, mods);
                        e.suggest.close();
                        true
                    }
                    Backspace | Delete => {
                        delete(&mut e.session.borrow_mut(), k == Backspace, mods);
                        true
                    }
                    _ => false,
                };
            }
        }
        return true;
    }
    if e.session.borrow().suggestion_pending {
        update_suggestions(&e.bus, &e.suggest, &mut e.session.borrow_mut(), None);
    }
    if e.suggest.open() {
        if calendar_key(e, k, mods) {
            return true;
        }
        match k {
            ArrowUp if mods == KeyModifiers::default() => {
                e.suggest.move_up();
                return true;
            }
            ArrowDown if mods == KeyModifiers::default() => {
                e.suggest.move_down();
                return true;
            }
            Escape => {
                e.suggest.close();
                return true;
            }
            Enter | Tab if mods == KeyModifiers::default() => {
                if let Some(command) = e.suggest.selected_command() {
                    return super::commands::execute(&e.editor, &e.suggest, command);
                }
                if let Some(name) = e.suggest.active_completion_target() {
                    accept_suggest_candidate(&e.editor, &e.suggest, &name);
                    return true;
                }
            }
            _ => {}
        }
    }
    if k == Escape
        && let Some(bar) = e.editor.selection_bar()
    {
        e.editor.dismiss_selection_bar(bar);
        return true;
    }
    let mut doc = e.session.borrow_mut();
    doc.suppressed = None;
    match k {
        Enter => newline(&mut doc, mods.shift),
        Tab if doc.appending => return false,
        Tab => {
            if code_block::tab(&mut doc, mods.shift) || super::table::tab(&mut doc, mods.shift) {
                return true;
            }
            let r = doc.selection.range();
            if let Some(edit) = resolve_tab(&doc.text(), r.start, r.end, mods.shift) {
                doc.edit(edit.replace_range, &edit.insert, edit.new_cursor);
            } else {
                return false;
            }
        }
        Backspace | Delete => delete(&mut doc, k == Backspace, mods),
        ArrowLeft | ArrowRight | ArrowUp | ArrowDown | Home | End | PageUp | PageDown => {
            motion(&mut doc, &e.layout.borrow(), k, mods);
            e.suggest.close();
        }
        Escape => commands.blur(),
        _ => return false,
    }
    true
}
