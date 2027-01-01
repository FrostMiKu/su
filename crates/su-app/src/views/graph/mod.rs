mod controls;
mod input;
mod paint;
mod physics;
mod scene;

use std::{cell::RefCell, rc::Rc};

use mirui::input::event::scroll::TouchAction;
use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ParagraphStyle, TextOverflow};

use crate::bridge::CoreBus;
use crate::models::{
    ActiveEditor, ActiveEditorRef, AppState, AppStateRef, CoreBusRef, EditorSuggestion, EditorSuggestionRef,
    NavPathRef, Route,
};
use crate::theme::tokens;
use controls::zoom_controls;
pub(super) use controls::{graph_panel, graph_toolbar};
pub use paint::graph_render;
use scene::Scene;

#[mirui::component]
#[derive(Clone)]
pub struct GraphCanvas {
    scene: Rc<RefCell<Scene>>,
    labels: Rc<RefCell<paint::Labels>>,
    summary: Signal<String>,
    hint: Signal<String>,
    message: Signal<String>,
    bus: CoreBusRef,
    state: AppStateRef,
    editor: ActiveEditorRef,
    suggest: EditorSuggestionRef,
    nav: NavPathRef,
}

#[compose]
pub fn graph_page(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let scene = Rc::new(RefCell::new(Scene::default()));
    let summary = Signal::new(String::new());
    let hint = Signal::new(String::new());
    let message = Signal::new("正在载入关系图谱…".to_string());
    let component = GraphCanvas {
        scene: scene.clone(),
        labels: Default::default(),
        summary: summary.clone(),
        hint: hint.clone(),
        message: message.clone(),
        bus,
        state: state.clone(),
        editor,
        suggest,
        nav,
    };
    ui! {
        Column (style: StylePreset::FILL, bg_color: tokens::CANVAS) {
            View (width: Dimension::FULL, grow: 1, clip_children: true) {
                View (
                    style: StylePreset::FILL, justify: JustifyContent::Center,
                    align: AlignItems::Center
                ) [component, HitTarget, HoverCursor(CursorIcon::Grab), TouchAction::None] {
                    Text (text: ${ message.get() }, font_size: 14, text_color: ColorToken::OnSurfaceVariant)
                }
                on PointerDown(input::down::callback())
                on PointerMove(input::hover::callback())
                on HoverChanged(input::leave::callback())
                on Wheel(input::wheel::callback())
                on Magnify(input::magnify::callback())
            }
            Row (
                width: Dimension::FULL, height: 38, shrink: 0, gap: 12, padding: (18, 6),
                align: AlignItems::Center
            ) {
                Text (text: ${ summary.get() }, shrink: 0, font_size: 12,
                    text_color: ColorToken::OnSurfaceVariant, paragraph: ParagraphStyle::label_start())
                Text (text: ${ hint.get() }, grow: 1, font_size: 12,
                    text_color: ColorToken::OnSurfaceVariant, paragraph: ParagraphStyle::label_end().with_overflow(TextOverflow::Ellipsis))
                zoom_controls(scene.clone())
            }

        }
    }
}

#[cfg(test)]
impl GraphCanvas {
    pub(crate) fn page_point(&self, name: &str) -> Option<Point> {
        let scene = self.scene.borrow();
        let i = scene
            .sim
            .order
            .iter()
            .find(|&&i| scene.page(i).name == name)?;
        let point = scene.origin + scene.screen(*i);
        Some(Point::new(
            Fixed::from_f32(point.x),
            Fixed::from_f32(point.y),
        ))
    }

    pub(crate) fn settled(&self) -> bool {
        let scene = self.scene.borrow();
        scene.zoom > 0. && !scene.sim.running()
    }
}
