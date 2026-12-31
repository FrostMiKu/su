mod controls;
mod input;
mod paint;
mod physics;
mod scene;

use std::{cell::RefCell, rc::Rc};

use mirui::input::event::scroll::TouchAction;
use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Placeholder, TextEditing, TextOverflow};

use crate::bridge::CoreBus;
use crate::models::{
    ActiveEditor, ActiveEditorRef, AppState, AppStateRef, CoreBusRef, LinkSuggest, LinkSuggestRef,
    NavPathRef, Route,
};
use crate::theme::tokens;
use crate::views::styles::GHOST_BTN;
use crate::widgets::block_editor::on_single_line_key;
use crate::widgets::lucide::{Lucide, LucideIcon};
use controls::{graph_toggle, layout_panel, zoom_controls};
pub use paint::graph_render;
use physics::Forces;
use scene::Scene;

#[mirui::component]
#[derive(Clone)]
pub struct GraphCanvas {
    scene: Rc<RefCell<Scene>>,
    labels: Rc<RefCell<paint::Labels>>,
    forces: Signal<Forces>,
    journals: Signal<bool>,
    isolated: Signal<bool>,
    focus: Signal<Option<i64>>,
    summary: Signal<String>,
    hint: Signal<String>,
    message: Signal<String>,
    bus: CoreBusRef,
    state: AppStateRef,
    editor: ActiveEditorRef,
    suggest: LinkSuggestRef,
    nav: NavPathRef,
}

#[compose]
pub fn graph_page(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let scene = Rc::new(RefCell::new(Scene::default()));
    let journals = Signal::new(true);
    let isolated = Signal::new(true);
    let focus = Signal::new(None);
    let summary = Signal::new(String::new());
    let hint = Signal::new(String::new());
    let message = Signal::new("正在载入关系图谱…".to_string());
    let exit_focus = focus.clone();
    let forces = Signal::new(Forces::default());
    let layout_anchor = Signal::new(None::<Entity>);
    let toggle_layout = layout_anchor.clone();
    let panel_icon = layout_anchor.clone();
    let dismiss_layout = layout_anchor.clone();
    let component = GraphCanvas {
        forces: forces.clone(),
        scene: scene.clone(),
        labels: Default::default(),
        journals: journals.clone(),
        isolated: isolated.clone(),
        focus: focus.clone(),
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
            Row (
                width: Dimension::FULL, height: 50, padding: (16, 8), gap: 12,
                shrink: 0, align: AlignItems::Center
            ) {
                if ${ focus.get().is_some() } {
                    Button (style: GHOST_BTN, size: ButtonSize::Custom, grow: 1,
                        normal_color: tokens::NAV_ACTIVE
                    ) on Tap {
                        exit_focus.set(None);
                    } {
                        Row (gap: 6, align: AlignItems::Center) {
                            View (frame: 14) [LucideIcon::new(Lucide::ArrowLeft, ColorToken::Primary)]
                            Text ("退出聚焦", font_size: 12, text_color: ColorToken::Primary)
                        }
                    }
                } else {
                    Row (
                        grow: 1, height: 32, gap: 6, padding: (9, 2),
                        align: AlignItems::Center, border_radius: 8,
                        bg_color: tokens::INPUT_BG, border: (tokens::HAIRLINE, 1)
                    ) {
                        View (frame: 14, shrink: 0) [
                            LucideIcon::new(Lucide::Search, ColorToken::OnSurfaceVariant)
                        ]
                        TextInput (
                            grow: 1, height: 26, padding: (1, 2),
                            bg_color: tokens::INPUT_BG, font_size: 13
                        ) [
                            TextEditing::new(state.graph_query()),
                            TextInputCaret::new(),
                            Placeholder::new("搜索页面"),
                        ] on Key(on_single_line_key::callback(state.graph_query()))
                        if ${
                            let _ = state.graph_query().revision();
                            state.graph_query().read(|s| !s.is_empty())
                        } {
                            Button (frame: 20, size: ButtonSize::Custom, normal_color: tokens::INPUT_BG)
                            on Tap {
                                let _ = state.graph_query().set_text("");
                            } {
                                View (frame: 12) [LucideIcon::new(Lucide::X, ColorToken::OnSurfaceVariant)]
                            }
                        }
                    }
                }
                graph_toggle("日记", journals.clone())
                graph_toggle("孤立页面", isolated.clone())
                Button (style: GHOST_BTN, size: ButtonSize::Custom) {
                    Row (gap: 5, align: AlignItems::Center) {
                        Text ("布局", font_size: 12, text_color: ColorToken::OnSurfaceVariant)
                        LucideIcon (
                            frame: 13, icon: ${ if panel_icon.get().is_some() { Lucide::ChevronDown } else { Lucide::ChevronRight } },
                            color: ThemedColor::from(ColorToken::OnSurfaceVariant)
                        )
                    }
                } on Tap(|node: entity!()| {
                    toggle_layout.set(toggle_layout.get_untracked().is_none().then_some(node));
                })
            }
            View (width: Dimension::FULL, grow: 1, clip_children: true) {
                View (
                    style: StylePreset::FILL, justify: JustifyContent::Center,
                    align: AlignItems::Center
                ) [component, HitTarget, TouchAction::None] {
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
            walk ${ layout_anchor.get().into_iter().collect::<Vec<_>>() } with anchor by (anchor.id, anchor.generation) {
                layout_panel(anchor, forces.clone(), dismiss_layout.clone())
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
