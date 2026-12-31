use super::commands::SlashInput;
use super::{PageEditor, code_block, layout::Hit};
use crate::bridge::{open_page, update_suggestions};
use crate::views::rich_text::RichAction;
use mirui::input::event::input::TextCommitted;
use mirui::prelude::*;
use mirui::ui::text_input::{CompositionEnded, CompositionUpdated};
use mirui::ui::widgets::{EditorCursor, TextEditKind};
use su_core::parser::toggle_task_checkbox;

#[event]
pub fn committed(node: entity!(), ev: event!(TextCommitted), editors: query!(PageEditor)) -> bool {
    let Some(editor) = editors.get(node) else {
        return false;
    };
    let mut doc = editor.session.borrow_mut();
    let text = ev.text();
    if let Some(ch) = doc.suppressed.take()
        && text.eq_ignore_ascii_case(&ch.to_string())
    {
        return true;
    }
    if !text.is_empty() && text != "\r" && !code_block::complete_marker(&mut doc, text) {
        let typed = SlashInput::from_commit(&doc, text);
        doc.insert(text, TextEditKind::Insert);
        update_suggestions(&editor.bus, &editor.suggest, &mut doc, typed);
    }
    true
}

#[event]
pub fn preedit(node: entity!(), ev: event!(CompositionUpdated), editors: query!(PageEditor)) {
    if let Some(e) = editors.get(node) {
        let mut doc = e.session.borrow_mut();
        let text = ev.text();
        let at = ev.selection().map_or(text.len(), |s| {
            text.floor_char_boundary(s.end.min(text.len()))
        });
        doc.preedit = (!text.is_empty()).then(|| (text.to_owned(), at));
        doc.suggestion_pending = doc.preedit.is_none();
        doc.touch();
        e.suggest.suspend();
    }
}
#[event]
pub fn composition_end(
    node: entity!(),
    _ev: event!(CompositionEnded),
    editors: query!(PageEditor),
) {
    if let Some(e) = editors.get(node) {
        let mut doc = e.session.borrow_mut();
        if doc.preedit.take().is_some() {
            doc.suggestion_pending = true;
            doc.touch();
        }
    }
}

fn word(text: &str, pos: usize) -> EditorCursor {
    let mut start = pos;
    let mut end = pos;
    for c in text[..pos]
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
    {
        start -= c.len_utf8();
    }
    for c in text[pos..]
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
    {
        end += c.len_utf8();
    }
    EditorCursor::new(start, end)
}

#[event]
pub fn tap(
    node: entity!(),
    ev: event!(Tap),
    editors: query!(PageEditor),
    commands: commands!(),
) -> bool {
    if ev.target != node {
        return false;
    }
    let Some(e) = editors.get(node) else {
        return false;
    };
    let mut layout = e.layout.borrow_mut();
    let hit = layout.hit(ev.x - layout.origin.x, ev.y - layout.origin.y, true);
    if matches!(hit, Hit::BlockSeparator) {
        return true;
    }
    if let Hit::Link(action) = hit {
        match action {
            RichAction::OpenPage(page) => {
                commands.blur();
                open_page(&e.bus, &e.nav, &e.editor, &e.suggest, page);
            }
            RichAction::OpenHyperlink(url) => e.bus.open_hyperlink(url),
        }
        return true;
    }
    if !matches!(hit, Hit::Task(_)) {
        commands.focus(node);
    }
    e.suggest.close();
    let mut doc = e.session.borrow_mut();
    doc.preedit = None;
    match hit {
        Hit::Text(pos) => {
            let pos = doc
                .buffer
                .read(|s| s.floor_grapheme_boundary(pos.min(s.len())));
            let now = su_core::model::now_millis() as u64;
            let clicks = layout
                .last_click
                .filter(|(prev, ms, _)| *prev == pos && now.saturating_sub(*ms) < 420)
                .map_or(1, |(_, _, count)| count % 3 + 1);
            layout.last_click = Some((pos, now, clicks));
            let selection = match clicks {
                2 => doc.buffer.read_str(|s| word(s, pos)),
                3 => {
                    let r = &doc.syntax.lines[doc.buffer.read(|s| s.byte_to_line(pos))].source;
                    EditorCursor::new(r.start, r.end)
                }
                _ => EditorCursor::caret(pos),
            };
            doc.select(selection);
        }
        Hit::Append => {
            layout.last_click = None;
            let end = doc.buffer.len();
            doc.select(EditorCursor::caret(end));
            doc.appending = doc.continuation_row() == Some(doc.syntax.lines.len());
        }
        Hit::Task(byte) => {
            if let Some(updated) = toggle_task_checkbox(&doc.text(), byte) {
                let prev = doc.selection;
                doc.replace(
                    byte + 1..byte + 2,
                    &updated[byte + 1..byte + 2],
                    prev,
                    TextEditKind::Other,
                );
                doc.suggestion_pending = false;
                doc.reveal = false;
            }
        }
        Hit::BlockSeparator | Hit::Link(_) => unreachable!(),
    }
    true
}

#[event]
pub fn drag_start(
    node: entity!(),
    ev: event!(DragStart),
    editors: query!(PageEditor),
    commands: commands!(),
) -> bool {
    if ev.target != node {
        return false;
    }
    let Some(e) = editors.get(node) else {
        return false;
    };
    commands.focus(node);
    e.suggest.close();
    let layout = e.layout.borrow();
    let mut doc = e.session.borrow_mut();
    let point = layout.offset(ev.x - layout.origin.x, ev.y - layout.origin.y);
    let pos = doc
        .buffer
        .read(|s| s.floor_grapheme_boundary(point.min(s.len())));
    doc.drag_line = Some(if layout.focused {
        doc.line()
    } else {
        usize::MAX
    });
    doc.select(EditorCursor::caret(pos));
    true
}
#[event]
pub fn drag_move(node: entity!(), ev: event!(DragMove), editors: query!(PageEditor)) -> bool {
    if ev.target != node {
        return false;
    }
    let Some(e) = editors.get(node) else {
        return false;
    };
    let mut doc = e.session.borrow_mut();
    if doc.drag_line.is_none() {
        return false;
    }
    let layout = e.layout.borrow();
    let point = layout.offset(ev.x - layout.origin.x, ev.y - layout.origin.y);
    let pos = doc
        .buffer
        .read(|s| s.floor_grapheme_boundary(point.min(s.len())));
    let anchor = doc.selection.anchor;
    doc.select(EditorCursor::new(anchor, pos));
    true
}
fn finish_drag(e: &PageEditor) -> bool {
    let mut doc = e.session.borrow_mut();
    let dragged = doc.drag_line.take().is_some();
    if dragged {
        doc.touch();
    }
    dragged
}
#[event]
pub fn drag_end(node: entity!(), ev: event!(DragEnd), editors: query!(PageEditor)) -> bool {
    ev.target == node && editors.get(node).is_some_and(finish_drag)
}
#[event]
pub fn drag_cancel(node: entity!(), ev: event!(DragCancel), editors: query!(PageEditor)) -> bool {
    ev.target == node && editors.get(node).is_some_and(finish_drag)
}
