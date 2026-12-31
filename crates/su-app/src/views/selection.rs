use super::toolbar::{ICON_BTN, toolbar_divider};
use crate::models::{ActiveEditor, SelectionBar};
use crate::theme::tokens;
use crate::widgets::block_editor::format::{self, Formatting, Status, TOOLS, Tool};
use crate::widgets::lucide::{Lucide, LucideIcon};
use crate::window::ToolbarControl;
use mirui::prelude::*;
use mirui::ui::widgets::popover::{DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};
use su_core::parser::InlineKind;

const HEIGHT: i32 = 40;
const GAP: i32 = 6;

fn popover(bar: SelectionBar, width: i32) -> Popover {
    let rect = bar.bounds;
    let available = bar.viewport.y + bar.viewport.h - rect.y - rect.h;
    let needed = Fixed::from_int(HEIGHT + GAP);
    let below = rect.y - bar.viewport.y < needed && available >= needed;
    let (y, placement) = if below {
        (rect.y + rect.h, Placement::BottomCenter)
    } else {
        (rect.y, Placement::TopCenter)
    };
    let inset = Fixed::from_int(width / 2 + GAP).min(bar.viewport.w / 2);
    let x = (rect.x + rect.w / 2).clamp(
        bar.viewport.x + inset,
        bar.viewport.x + bar.viewport.w - inset,
    );
    Popover::at_point(Point::new(x, y))
        .with_placement(placement)
        .with_offset(Fixed::from_int(GAP))
        .with_flip(false)
        .with_dismiss(DismissPolicy::PassThrough)
}

#[compose]
pub(super) fn selection_toolbar(bar: SelectionBar, editor: model!(ActiveEditor)) -> Entity {
    let tools = editor
        .active()
        .map(|session| {
            let doc = session.borrow();
            doc.buffer.read_str(|source| {
                let formatting = Formatting::new(source, &doc.syntax, doc.selection.range());
                TOOLS
                    .iter()
                    .map(|&tool| (tool, formatting.status(tool.kind)))
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default();
    let copy_only = tools.iter().all(|(_, status)| *status == Status::Disabled);
    let width = if copy_only { 74 } else { 254 };
    ui! {
        Row (
            width: width, height: HEIGHT, padding: 4,
            align: AlignItems::Center, justify: JustifyContent::SpaceBetween,
            bg_color: tokens::CANVAS, border_radius: 10,
            border: (ColorToken::Outline, 1)
        ) [HitTarget, PointerFocus::Preserve, popover(bar, width)] on Popover::Dismissed {
            editor.dismiss_selection_bar(bar);
        } {
            if !copy_only {
                walk tools with item {
                    if item.0.kind == InlineKind::WikiLink {
                        toolbar_divider()
                    }
                    format_button(item.0, item.1, bar, editor.clone())
                }
                toolbar_divider()
            }
            Button (
                style: ICON_BTN,
                width: if copy_only { 64 } else { 30 },
                size: ButtonSize::Custom
            ) [PointerFocus::Preserve, ToolbarControl::new("复制")] {
                Row (align: AlignItems::Center, gap: 5) {
                    View (frame: 16) [LucideIcon::new(Lucide::Copy, ColorToken::OnSurfaceVariant)]
                    if copy_only {
                        Text ("复制", font_size: 12, text_color: ColorToken::OnSurface, paragraph: ParagraphStyle::label())
                    }
                }
            } on Tap(|commands: commands!()| {
                if editor.selection_bar() == Some(bar) {
                    commands.clipboard().copy(bar.node);
                    editor.dismiss_selection_bar(bar);
                }
            })
        }
    }
}

#[compose]
fn format_button(
    tool: Tool,
    status: Status,
    bar: SelectionBar,
    editor: model!(ActiveEditor),
) -> Entity {
    let control = ToolbarControl::new(tool.label);
    let control = match tool.shortcut {
        Some((_, _, keys)) => control.shortcut(keys),
        None => control,
    };
    let active = status == Status::Active;
    let color = if active {
        ColorToken::Primary
    } else {
        ColorToken::OnSurface
    };
    let stroke = if tool.kind == InlineKind::Bold {
        3.0
    } else {
        2.0
    };
    ui! {
        View (frame: 30, align: AlignItems::Center, justify: JustifyContent::Center) [PointerFocus::Preserve] {
            if status == Status::Disabled {
                View (frame: 17) [LucideIcon::new(tool.icon, tokens::THREAD).with_stroke(stroke)]
            } else {
                Button (
                    style: ICON_BTN, size: ButtonSize::Custom,
                    normal_color: if active { tokens::NAV_ACTIVE } else { tokens::CANVAS }
                ) [PointerFocus::Preserve, control] on Tap {
                    if editor.selection_bar() == Some(bar)
                        && let Some(session) = editor.active()
                    {
                        let mut doc = session.borrow_mut();
                        if doc.generation == bar.generation {
                            format::apply(&mut doc, tool.kind);
                        }
                    }
                } {
                    View (frame: 17) [LucideIcon::new(tool.icon, color).with_stroke(stroke)]
                }
            }
        }
    }
}
