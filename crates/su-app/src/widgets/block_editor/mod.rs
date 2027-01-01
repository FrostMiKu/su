mod clipboard;
mod code_block;
pub(crate) mod commands;
mod drag;
pub(crate) mod format;
mod handle;
mod highlight;
mod input;
mod keyboard;
mod layout;
mod markdown_edit;
mod paint;
pub(crate) mod selection_position;
mod table;

use crate::bridge::{CoreBus, expected_page_name, flush_and_exit_editor};
use crate::fonts::{FontHost, FontRole};
use crate::models::{
    ActiveEditor, ActiveEditorRef, CoreBusRef, DocumentKey, EditorSuggestion, EditorSuggestionRef,
    NavPathRef, Route, Session, UiPrefs,
};
use handle::{BLOCK_DRAG_GROUP, block_grip_handle};
use mirui::input::event::focus::{Focusable, PointerFocus};
use mirui::input::event::input::PointerMove;
use mirui::input::event::scroll::TouchAction;
use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::{Parent, text_input::TextInputCaret};
use std::{cell::RefCell, rc::Rc};

use code_block::code_copy_button;
pub use drag::{block_preview, block_preview_render};
pub use handle::block_action_menu_popover;
pub use paint::page_editor_render;

#[mirui::component]
#[derive(Clone)]
pub struct PageEditor {
    pub session: Session,
    pub layout: Rc<RefCell<layout::Layout>>,
    code_headers: Signal<Vec<(usize, i32, i32)>>,
    editor: ActiveEditorRef,
    bus: CoreBusRef,
    suggest: EditorSuggestionRef,
    nav: NavPathRef,
}

impl PageEditor {
    /// Vertical offset of a logical line in the current editor layout.
    pub(crate) fn line_top(&self, line: usize) -> Option<Fixed> {
        self.layout.borrow().rows.get(line).map(|row| row.y)
    }
}

/// Grips and the gutter both forward their gestures to the owning page.
fn page_for<'a>(
    node: Entity,
    parent: impl Fn(Entity) -> Option<&'a Parent>,
    editor: impl Fn(Entity) -> Option<&'a PageEditor>,
) -> Option<(Entity, &'a PageEditor)> {
    std::iter::successors(Some(node), |&n| parent(n).map(|p| p.0))
        .find_map(|n| editor(n).map(|page| (n, page)))
}

#[event]
fn focus_changed(node: entity!(), ev: event!(FocusChanged), editors: query!(PageEditor)) {
    let Some(e) = editors.get(node) else {
        return;
    };
    if ev.focused {
        e.editor
            .focus(node, e.session.clone(), expected_page_name(&e.nav));
    } else if e.editor.focused_editor_entity() == Some(node) && e.editor.hyperlink_form().is_none() {
        flush_and_exit_editor(&e.bus, &e.editor, &e.suggest);
    }
}

#[event]
fn hover(
    node: entity!(),
    ev: event!(PointerMove),
    editors: query!(PageEditor),
    drag: res!(DragDropState),
) -> bool {
    if drag.is_dragging() {
        return false;
    }
    let Some(e) = editors.get(node) else {
        return false;
    };
    let doc = e.session.borrow();
    if doc.key.excerpt.is_some() {
        return false;
    }
    let layout = e.layout.borrow();
    let index = layout.block_at(&doc, ev.y - layout.origin.y);
    if e.editor.hovered() != index.map(|i| (doc.key.clone(), i)) {
        e.editor.hover(doc.key.clone(), index);
    }
    false
}

#[compose]
pub fn page_editor(
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    key: DocumentKey,
    source: String,
) -> Entity {
    let session = editor.session(key.clone(), source);
    let rows = session.borrow().syntax.lines.len().max(1);
    let code_headers = Signal::new(Vec::new());
    let component = PageEditor {
        code_headers: code_headers.clone(),
        session,
        layout: Default::default(),
        editor: editor.clone(),
        bus: bus.clone(),
        suggest: suggest.clone(),
        nav: nav.clone(),
    };
    let hover_key = key.clone();
    let grip_key = key.clone();
    ui! {
        View (
            width: Dimension::FULL,
            shrink: 0,
            height: (rows as i32 + 1) * 24,
            font_size: ${ prefs.body_font_size() },
            font_stack: prefs.body_font_family().stack(FontRole::Body)
        ) [
            component,
            FontHost(FontRole::Body),
            HitTarget,
            HoverCursor(CursorIcon::Text),
            Focusable,
            SuppressFocusRing,
            PointerFocus::Preserve,
            TextInputCaret::new(),
            TouchAction::None,
            DropTarget::new(BLOCK_DRAG_GROUP)
        ] {
            walk ${ code_headers.get() } with item by item {
                code_copy_button(item.0, item.1, item.2)
            }
            View (
                position: Position::Absolute,
                left: -handle::BLOCK_GUTTER_WIDTH,
                top: 0,
                width: handle::BLOCK_GUTTER_WIDTH,
                height: Dimension::FULL
            ) [DropTarget::new(BLOCK_DRAG_GROUP), PointerFocus::Preserve] {
                walk ${ editor.grips().get(&key).into_iter().flatten().copied().enumerate().collect::<Vec<_>>() } with item by item {
                    block_grip_handle(item.0, item.1, grip_key.clone(), editor.clone())
                }
            } on Dropped(drag::dropped::callback())
        } on FocusChanged(focus_changed::callback())
        on PointerMove(hover::callback())
        on Dropped(drag::dropped::callback())
        on HoverChanged(|ev: event!(HoverChanged)| {
            if !ev.hovered && editor.hovered().is_some_and(|(k, _)| k == hover_key) {
                editor.hover(hover_key.clone(), None);
            }
        })
    }
}
