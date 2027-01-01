use super::{PageEditor, page_for};
use crate::models::{ActiveEditor, BlockAction, DocumentKey};
use crate::theme::tokens;
use crate::widgets::lucide::{Lucide, LucideIcon};
use mirui::prelude::*;
use mirui::ui::Parent;
use mirui::ui::widgets::popover::{AnchorTarget, DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};

/// Drag-and-drop group ID shared by all block grip handles and block drop targets.
pub const BLOCK_DRAG_GROUP: u32 = 0x5355_0001;

/// Left overhang width reserved outside the block column for the floating grip handle.
/// Covers the full strip up to the block's left edge (`x = 0`) so moving the pointer
/// from text into the handle stays inside the block's hover subtree with zero gap.
pub const BLOCK_GUTTER_WIDTH: i32 = 28;

#[derive(Clone, Copy)]
pub struct Grab {
    pub page: Entity,
    pub offset: Point,
    pub width: Fixed,
}

#[mirui::component]
#[derive(Clone, Copy, Default)]
pub struct Grip(pub Option<Grab>);

#[event]
fn on_grip_start(
    node: entity!(),
    ev: event!(DragStart),
    index: usize,
    grips: query!(mut Grip),
    parents: query!(Parent),
    editors: query!(PageEditor),
) -> bool {
    if let Some((page, e)) = page_for(node, |n| parents.get(n), |n| editors.get(n))
        && let Some(mut grip) = grips.get(node)
        && let Some(block) = e.session.borrow().syntax.blocks.get(index)
    {
        let l = e.layout.borrow();
        let top = l.block_bounds(block).start;
        grip.0 = Some(Grab {
            page,
            offset: Point::new(ev.x - l.origin.x, ev.y - l.origin.y - top),
            width: l.preview_width(block),
        });
        e.editor.hover(e.session.borrow().key.clone(), None);
        e.suggest.close();
    }
    true
}

#[event]
fn on_grip_tap(
    node: entity!(),
    index: usize,
    parents: query!(Parent),
    editors: query!(PageEditor),
    commands: commands!(),
) {
    if let Some((page, e)) = page_for(node, |n| parents.get(n), |n| editors.get(n)) {
        commands.focus(page);
        e.editor
            .open_block_menu(index, e.session.borrow().key.clone(), node);
    }
}

/// Hover-revealed Lucide `GripVertical` block handle hanging to the left of the block column:
/// - Drag to reorder blocks across the page via MirUI's native `Draggable` protocol.
/// - Tap to open the anchored block action menu (`Popover`).
#[compose]
pub fn block_grip_handle(
    index: usize,
    top: i32,
    key: DocumentKey,
    editor: model!(ActiveEditor),
) -> Entity {
    let hovered_key = key.clone();
    ui! {
        View (
            position: Position::Absolute,
            left: 0,
            top: top,
            width: BLOCK_GUTTER_WIDTH,
            height: 22,
            padding: Padding {
                top: Dimension::px(0),
                right: Dimension::px(6),
                bottom: Dimension::px(0),
                left: Dimension::px(2),
            },
            justify: JustifyContent::FlexStart,
            align: AlignItems::Center
        ) [PointerFocus::Preserve, HitTarget] {
            Button (
                frame: (20, 20),
                border_radius: 5,
                justify: JustifyContent::Center,
                align: AlignItems::Center,
                size: ButtonSize::Custom,
                normal_color: tokens::CANVAS,
                pressed_color: tokens::NAV_ACTIVE
            ) [
                PointerFocus::Preserve,
                HoverCursor(CursorIcon::Grab),
                Grip::default(), Draggable::new(BLOCK_DRAG_GROUP).with_payload(index as u64),
            ] {
                if ${
                    editor.hovered()==Some((hovered_key.clone(),index)) || editor.block_menu_target()==Some((index,hovered_key.clone()))
                } {
                    View (frame: 14, shrink: 0) [
                        LucideIcon::new(Lucide::GripVertical, tokens::TEXT_FAINT).with_stroke(1.9)
                    ]
                }
            } on Tap(on_grip_tap::callback(index))
            on DragStart(on_grip_start::callback(index))
            on HoverChanged(|ev: event!(HoverChanged), drag: res!(DragDropState)| {
                if ev.hovered && !drag.is_dragging() {
                    editor.hover(key.clone(), Some(index));
                }
            })
        }
    }
}

/// Anchored block action menu opened when clicking a block's grip handle.
#[compose]
pub fn block_action_menu_popover(editor: model!(ActiveEditor)) -> Entity {
    let anchor = match editor.block_menu_anchor() {
        Some(entity) => AnchorTarget::Entity(entity),
        None => AnchorTarget::Point(Point::new(260, 180)),
    };
    let popover = Popover::new(anchor)
        .with_placement(Placement::BottomStart)
        .with_offset(Fixed::from_int(4))
        .with_dismiss(DismissPolicy::ConsumeOutsideClick);

    ui! {
        Column (
            width: 176,
            padding: (6, 6),
            gap: 2,
            bg_color: tokens::CANVAS,
            border: (ColorToken::Outline, 1),
            border_radius: 9
        ) [PointerFocus::Preserve, popover] on Popover::Dismissed {
            editor.close_block_menu();
        } {
                Button (
                    width: Dimension::FULL,
                    height: 28,
                    padding: (8, 4),
                    justify: JustifyContent::FlexStart,
                    align: AlignItems::Center,
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::CARD_BG
                ) [PointerFocus::Preserve] on Tap {
                    editor.menu_action(BlockAction::Insert);
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::Plus, ColorToken::OnSurfaceVariant)
                        ]
                        Text (
                            "在下方插入块",
                            font_size: 12,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }

                Button (
                    width: Dimension::FULL,
                    height: 28,
                    padding: (8, 4),
                    justify: JustifyContent::FlexStart,
                    align: AlignItems::Center,
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::CARD_BG
                ) [PointerFocus::Preserve] on Tap {
                    editor.menu_action(BlockAction::Up);
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::ArrowUp, ColorToken::OnSurfaceVariant)
                        ]
                        Text (
                            "上移一块",
                            font_size: 12,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }

                Button (
                    width: Dimension::FULL,
                    height: 28,
                    padding: (8, 4),
                    justify: JustifyContent::FlexStart,
                    align: AlignItems::Center,
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::CARD_BG
                ) [PointerFocus::Preserve] on Tap {
                    editor.menu_action(BlockAction::Down);
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::ArrowDown, ColorToken::OnSurfaceVariant)
                        ]
                        Text (
                            "下移一块",
                            font_size: 12,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }

                Divider (color: tokens::HAIRLINE)

                Button (
                    width: Dimension::FULL,
                    height: 28,
                    padding: (8, 4),
                    justify: JustifyContent::FlexStart,
                    align: AlignItems::Center,
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::CARD_BG
                ) [PointerFocus::Preserve] on Tap {
                    editor.menu_action(BlockAction::Delete);
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::Trash2, ColorToken::Error)
                        ]
                        Text (
                            "删除此块",
                            font_size: 12,
                            text_color: ColorToken::Error,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
        }
    }
}
