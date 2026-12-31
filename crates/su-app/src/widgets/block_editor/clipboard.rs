use super::PageEditor;
use mirui::prelude::*;
use mirui::ui::clipboard::{
    ClipboardData, ClipboardError, CopySelection, CutSelection, InspectSelection, PasteSelection,
    SelectionState,
};
use mirui::ui::selection::{RequestError, SelectAll};
use mirui::ui::widgets::{EditorCursor, TextEditKind};

#[event]
pub fn all(
    node: entity!(),
    _ev: event!(SelectAll),
    editors: query!(PageEditor),
) -> Result<(), RequestError> {
    let editor = editors.get(node).ok_or(RequestError::Unavailable)?;
    let mut doc = editor.session.borrow_mut();
    let len = doc.buffer.len();
    doc.select(EditorCursor::new(0, len));
    editor.suggest.close();
    Ok(())
}

#[event]
pub fn inspect(
    node: entity!(),
    _ev: event!(InspectSelection),
    editors: query!(PageEditor),
) -> Result<SelectionState, ClipboardError> {
    let editor = editors.get(node).ok_or(ClipboardError::Unavailable)?;
    let doc = editor.session.borrow();
    Ok(SelectionState::new(
        !doc.selection.is_empty(),
        (doc.generation, doc.selection),
    ))
}

#[event]
pub fn copy(
    node: entity!(),
    _ev: event!(CopySelection),
    editors: query!(PageEditor),
) -> Result<ClipboardData, ClipboardError> {
    let editor = editors.get(node).ok_or(ClipboardError::Unavailable)?;
    ClipboardData::text(&editor.session.borrow().selected())
}

#[event]
pub fn cut(
    node: entity!(),
    _ev: event!(CutSelection),
    editors: query!(PageEditor),
) -> Result<(), ClipboardError> {
    let editor = editors.get(node).ok_or(ClipboardError::Unavailable)?;
    editor.session.borrow_mut().insert("", TextEditKind::Other);
    Ok(())
}

#[event]
pub fn paste(
    node: entity!(),
    ev: event!(PasteSelection),
    editors: query!(PageEditor),
) -> Result<(), ClipboardError> {
    let editor = editors.get(node).ok_or(ClipboardError::Unavailable)?;
    let [item] = ev.data().items() else {
        return Err(ClipboardError::Unsupported);
    };
    let format = item
        .formats()
        .iter()
        .find(|f| f.mime().eq_ignore_ascii_case("text/plain"))
        .ok_or(ClipboardError::Unsupported)?;
    let text = std::str::from_utf8(format.bytes()).map_err(|_| ClipboardError::InvalidData)?;
    editor.suggest.close();
    editor.session.borrow_mut().insert(
        &text.replace("\r\n", "\n").replace('\r', "\n"),
        TextEditKind::Other,
    );
    Ok(())
}
