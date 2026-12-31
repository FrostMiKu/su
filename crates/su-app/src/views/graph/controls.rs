use super::scene::Scene;
use crate::models::{AppState, GraphForces, ToolbarMenu};
use crate::theme::tokens;
use crate::views::styles::GHOST_BTN;
use crate::views::toolbar::menu_button;
use crate::widgets::block_editor::on_single_line_key;
use crate::widgets::lucide::{Lucide, LucideIcon};
use crate::window::ToolbarControl;
use mirui::input::event::focus::FocusChanged;
use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::slider::ValueChanged as SliderValueChanged;
use mirui::ui::widgets::{
    ButtonSize, ParagraphStyle, Placeholder, Slider, Switch, TextEditing, TextOverflow,
};
use std::{cell::RefCell, rc::Rc};

#[compose]
pub(crate) fn graph_toolbar(state: model!(AppState)) -> Entity {
    ui! {
        Row (gap: 4, align: AlignItems::Center, shrink: 0) {
            if ${ state.graph_focus().is_some() } {
                Button (
                    style: GHOST_BTN,
                    size: ButtonSize::Custom,
                    normal_color: tokens::NAV_ACTIVE
                ) [ToolbarControl::new("退出聚焦"), PointerFocus::Preserve] on Tap {
                    state.set_graph_focus(None);
                } {
                    Row (gap: 5, align: AlignItems::Center) {
                        View (frame: 14, shrink: 0) [LucideIcon::new(Lucide::ArrowLeft, ColorToken::Primary)]
                        Text (
                            "退出聚焦",
                            font_size: 12,
                            text_color: ColorToken::Primary,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
            }
            if ${
                let _ = state.graph_query().revision();
                state.graph_focus().is_none()
                    && state.graph_query().read(|s| !s.trim().is_empty())
            } {
                Button (
                    height: 28,
                    max_width: 148,
                    padding: (8, 0),
                    border_radius: 7,
                    size: ButtonSize::Custom,
                    align: AlignItems::Center,
                    justify: JustifyContent::Center,
                    normal_color: tokens::LINK_BG,
                    pressed_color: tokens::NAV_ACTIVE
                ) [ToolbarControl::new("清除节点筛选"), PointerFocus::Preserve] on Tap {
                    let _ = state.graph_query().set_text("");
                } {
                    Row (gap: 5, align: AlignItems::Center) {
                        Text (
                            text: ${
                                let _ = state.graph_query().revision();
                                state.graph_query().read(|s| s.trim().to_string())
                            },
                            shrink: 1,
                            font_size: 12,
                            text_color: ColorToken::Primary,
                            paragraph: ParagraphStyle::label_start()
                                .with_overflow(TextOverflow::Ellipsis)
                        )
                        View (frame: 12, shrink: 0) [LucideIcon::new(Lucide::X, ColorToken::Primary)]
                    }
                }
            }
            menu_button(state.clone(), ToolbarMenu::Filters, Lucide::ListFilter, "筛选")
            menu_button(state.clone(), ToolbarMenu::Layout, Lucide::SlidersHorizontal, "布局")
        }
    }
}

#[compose]
pub(crate) fn graph_panel(state: model!(AppState), menu: ToolbarMenu) -> Entity {
    let focused = Signal::new(false);
    let focus_border = focused.clone();
    ui! {
        Column (width: Dimension::FULL, gap: 10, padding: (8, 6)) {
            if menu == ToolbarMenu::Filters {
                if ${ state.graph_focus().is_none() } {
                    Row (
                        width: Dimension::FULL,
                        height: 32,
                        padding: (8, 2),
                        gap: 6,
                        align: AlignItems::Center,
                        bg_color: tokens::INPUT_BG,
                        border_radius: 7,
                        border_width: 1,
                        border_color: ${
                            if focus_border.get() {
                                ThemedColor::from(ColorToken::Primary)
                            } else {
                                ThemedColor::Token(tokens::HAIRLINE)
                            }
                        }
                    ) {
                        View (frame: 14, shrink: 0) [
                            LucideIcon::new(Lucide::Search, ColorToken::OnSurfaceVariant)
                        ]
                        TextInput (
                            grow: 1,
                            height: 26,
                            padding: (1, 2),
                            font_size: 13,
                            focus_border_color: Color::rgba(0, 0, 0, 0)
                        ) [
                            PointerFocus::Automatic,
                            TextEditing::new(state.graph_query()),
                            TextInputCaret::new(),
                            Placeholder::new("按名称筛选节点…"),
                        ]
                        on FocusChanged(|ev: event!(FocusChanged)| {
                            focused.set(ev.focused);
                        })
                        on Key(on_single_line_key::callback(state.graph_query()))
                        on TextEditing::Submitted {
                            state.set_toolbar_menu(None);
                        }
                        if ${
                            let _ = state.graph_query().revision();
                            state.graph_query().read(|s| !s.is_empty())
                        } {
                            Button (
                                frame: 20,
                                border_radius: 5,
                                size: ButtonSize::Custom,
                                normal_color: tokens::INPUT_BG,
                                pressed_color: tokens::NAV_ACTIVE,
                                padding: 0,
                                align: AlignItems::Center,
                                justify: JustifyContent::Center
                            ) [PointerFocus::Preserve] on Tap {
                                let _ = state.graph_query().set_text("");
                            } {
                                View (frame: 12) [LucideIcon::new(Lucide::X, ColorToken::OnSurfaceVariant)]
                            }
                        }
                    }
                }
                Row (
                    width: Dimension::FULL,
                    height: 28,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Text (
                        "日记",
                        font_size: 13,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Switch (
                        frame: (30, 18),
                        on: ${ state.graph_journals() },
                        on_color: ColorToken::Primary,
                        off_color: tokens::THREAD
                    ) on Switch::Toggled {
                        state.toggle_graph_journals();
                    }
                }
                Row (
                    width: Dimension::FULL,
                    height: 28,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Text (
                        "孤立页面",
                        font_size: 13,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Switch (
                        frame: (30, 18),
                        on: ${ state.graph_isolated() },
                        on_color: ColorToken::Primary,
                        off_color: tokens::THREAD
                    ) on Switch::Toggled {
                        state.toggle_graph_isolated();
                    }
                }
                if ${
                    let _ = state.graph_query().revision();
                    !state.graph_journals()
                        || !state.graph_isolated()
                        || state.graph_query().read(|s| !s.trim().is_empty())
                } {
                    Divider (color: tokens::HAIRLINE)
                    Row (width: Dimension::FULL, justify: JustifyContent::FlexEnd) {
                        Button (style: GHOST_BTN, size: ButtonSize::Custom) on Tap {
                            state.reset_graph_filters();
                        } {
                            Text ("重置筛选", font_size: 12, text_color: ColorToken::Primary)
                        }
                    }
                }
            } else {
                force_slider("中心引力", state.clone(), |s| &mut s.center, 1, 14)
                force_slider("节点斥力", state.clone(), |s| &mut s.repulsion, 10, 150)
                force_slider("连线长度", state.clone(), |s| &mut s.distance, 40, 240)
                force_slider("连线拉力", state.clone(), |s| &mut s.strength, 5, 80)
                Divider (color: tokens::HAIRLINE)
                Row (width: Dimension::FULL, gap: 10, align: AlignItems::Center) {
                    legend_dot("页面", ColorToken::Primary)
                    legend_dot("日记", ColorToken::Secondary)
                    legend_dot("聚焦", ColorToken::Tertiary)
                    View (grow: 1)
                    Button (style: GHOST_BTN, size: ButtonSize::Custom) on Tap {
                        state.set_graph_forces(GraphForces::default());
                    } {
                        Text ("恢复默认", font_size: 12, text_color: ColorToken::Primary)
                    }
                }
            }
        }
    }
}

#[compose]
fn legend_dot(title: &'static str, color: ColorToken) -> Entity {
    ui! {
        Row (gap: 5, align: AlignItems::Center) {
            View (frame: 9, border_radius: 5, bg_color: color)
            Text (title, font_size: 12, text_color: ColorToken::OnSurfaceVariant)
        }
    }
}

#[compose]
fn force_slider(
    title: &'static str,
    state: model!(AppState),
    field: fn(&mut GraphForces) -> &mut i32,
    min: i32,
    max: i32,
) -> Entity {
    ui! {
        Row (width: Dimension::FULL, height: 24, gap: 12, align: AlignItems::Center) {
            Text (title, font_size: 12, text_color: ColorToken::OnSurfaceVariant)
            Slider (
                min: min,
                max: max,
                value: ${ Fixed::from_int(*field(&mut state.graph_forces())) },
                grow: 1,
                height: 14,
                track_color: tokens::THREAD,
                fill_color: ColorToken::Primary,
                thumb_color: tokens::CANVAS
            ) on Slider::ValueChanged(|ev: event!(SliderValueChanged)| {
                let mut next = state.graph_forces();
                *field(&mut next) = ev.new.round().to_int().clamp(min, max);
                state.set_graph_forces(next);
            })
        }
    }
}

#[compose]
pub(super) fn zoom_controls(scene: Rc<RefCell<Scene>>) -> Entity {
    let fit = scene.clone();
    ui! {
        Row (gap: 2, align: AlignItems::Center, shrink: 0) {
            zoom_button(scene.clone(), Lucide::Minus, 0.8)
            Button (style: GHOST_BTN, size: ButtonSize::Custom) on Tap {
                fit.borrow_mut().fit_view();
            } {
                Text ("适应", font_size: 12, text_color: ColorToken::OnSurfaceVariant)
            }
            zoom_button(scene.clone(), Lucide::Plus, 1.25)
        }
    }
}

#[compose]
fn zoom_button(scene: Rc<RefCell<Scene>>, icon: Lucide, factor: f32) -> Entity {
    ui! {
        Button (style: GHOST_BTN, size: ButtonSize::Custom, width: 28) on Tap {
            let mut scene = scene.borrow_mut();
            let center = scene.size * 0.5;
            scene.zoom_at(center, factor);
        } {
            View (frame: 14) [LucideIcon::new(icon, ColorToken::OnSurface)]
        }
    }
}
