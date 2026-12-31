use super::{physics::Forces, scene::Scene};
use crate::theme::tokens;
use crate::views::styles::GHOST_BTN;
use crate::widgets::lucide::{Lucide, LucideIcon};
use mirui::prelude::*;
use mirui::ui::widgets::popover::{DismissPolicy, Placement, Popover};
use mirui::ui::widgets::slider::ValueChanged as SliderValueChanged;
use mirui::ui::widgets::{ButtonSize, Slider, Switch};
use std::{cell::RefCell, rc::Rc};

#[compose]
pub(super) fn graph_toggle(title: &'static str, enabled: Signal<bool>) -> Entity {
    let toggle = enabled.clone();
    ui! {
        Row (gap: 6, align: AlignItems::Center, shrink: 0) {
            Switch (
                frame: (30, 18), on: ${ enabled.get() },
                on_color: ColorToken::Primary, off_color: tokens::THREAD
            ) on Switch::Toggled {
                toggle.set(!toggle.get());
            }
            Text (title, font_size: 12, text_color: ColorToken::OnSurfaceVariant)
        }
    }
}

#[compose]
pub(super) fn layout_panel(
    anchor: Entity,
    forces: Signal<Forces>,
    target: Signal<Option<Entity>>,
) -> Entity {
    let reset = forces.clone();
    let popover = Popover::at_entity(anchor)
        .with_placement(Placement::BottomEnd)
        .with_offset(Fixed::from_int(6))
        .with_dismiss(DismissPolicy::ConsumeOutsideClick);
    ui! {
        Column (
            width: 284, padding: (14, 12), gap: 10, bg_color: tokens::CANVAS,
            border: (tokens::HAIRLINE, 1), border_radius: 10
        ) [popover, HitTarget, PointerFocus::Preserve] on Popover::Dismissed {
            target.set(None);
        } {
            force_slider("中心引力", forces.clone(), |s| &mut s.center, 1, 14)
            force_slider("节点斥力", forces.clone(), |s| &mut s.repulsion, 10, 150)
            force_slider("连线长度", forces.clone(), |s| &mut s.distance, 40, 240)
            force_slider("连线拉力", forces.clone(), |s| &mut s.strength, 5, 80)
            Divider (color: tokens::HAIRLINE)
            Row (width: Dimension::FULL, gap: 10, align: AlignItems::Center) {
                legend_dot("页面", ColorToken::Primary)
                legend_dot("日记", ColorToken::Secondary)
                legend_dot("聚焦", ColorToken::Tertiary)
                View (grow: 1)
                Button (style: GHOST_BTN, size: ButtonSize::Custom)
                on Tap {
                    reset.set(Forces::default());
                } {
                    Text ("恢复默认", font_size: 12, text_color: ColorToken::Primary)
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
    settings: Signal<Forces>,
    field: fn(&mut Forces) -> &mut i32,
    min: i32,
    max: i32,
) -> Entity {
    let update = settings.clone();
    ui! {
        Row (width: Dimension::FULL, height: 24, gap: 12, align: AlignItems::Center) {
            Text (title, font_size: 12, text_color: ColorToken::OnSurfaceVariant)
            Slider (
                min: min, max: max, value: ${ Fixed::from_int(*field(&mut settings.get())) },
                grow: 1, height: 14, track_color: tokens::THREAD,
                fill_color: ColorToken::Primary, thumb_color: tokens::CANVAS
            ) on Slider::ValueChanged(|ev: event!(SliderValueChanged)| {
                let mut next = update.get_untracked();
                *field(&mut next) = ev.new.round().to_int().clamp(min, max);
                update.set(next);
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
            Button (style: GHOST_BTN, size: ButtonSize::Custom)
            on Tap {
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
        Button (style: GHOST_BTN, size: ButtonSize::Custom, width: 28)
        on Tap {
            let mut scene = scene.borrow_mut();
            let center = scene.size * 0.5;
            scene.zoom_at(center, factor);
        } {
            View (frame: 14) [LucideIcon::new(icon, ColorToken::OnSurface)]
        }
    }
}
