use mirui::prelude::*;
use mirui::ui::widgets::popover::{AnchorTarget, DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ButtonSize, DropShadow, ParagraphStyle};
use su_core::model::{BlockDirection, CoreCmd};

use crate::bridge::{CoreBus, flush_and_exit_editor, insert_and_focus_block};
use crate::models::{ActiveEditor, AppState, LinkSuggest};
use crate::theme::tokens;
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Drag-and-drop group ID shared by all block grip handles and block drop targets.
pub const BLOCK_DRAG_GROUP: u32 = 0x5355_0001;

/// Left overhang width reserved outside the block column for the floating grip handle.
/// Covers the full strip up to the block's left edge (`x = 0`) so moving the pointer
/// from text into the handle stays inside the block's hover subtree with zero gap.
pub const BLOCK_GUTTER_WIDTH: i32 = 28;

#[event]
fn on_grip_tap(
    node: entity!(),
    block_id: i64,
    state: model!(AppState),
    editor: model!(ActiveEditor),
) {
    if let Some(page_name) = state.page_name_for_block(block_id) {
        editor.open_block_menu(block_id, page_name, node);
    }
}

/// Hover-revealed Lucide `GripVertical` block handle hanging to the left of the block column:
/// - Drag to reorder blocks across the page via MirUI's native `Draggable` protocol.
/// - Tap to open the anchored block action menu (`Popover`).
#[compose]
pub fn block_grip_handle(
    block_id: i64,
    state: model!(AppState),
    editor: model!(ActiveEditor),
) -> Entity {
    ui! {
        View (
            position: Position::Absolute,
            left: -BLOCK_GUTTER_WIDTH,
            top: 2,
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
                Draggable::new(BLOCK_DRAG_GROUP).with_payload(block_id as u64),
            ] {
                if ${
                    editor.hovered_block_id() == Some(block_id)
                        || editor
                            .block_menu_target()
                            .as_ref()
                            .is_some_and(|(id, _)| *id == block_id)
                } {
                    View (frame: 14, shrink: 0) [
                        LucideIcon::new(Lucide::GripVertical, tokens::TEXT_FAINT).with_stroke(1.9)
                    ]
                }
            } on Tap(on_grip_tap::callback(block_id, state.clone(), editor.clone()))
        }
    }
}

/// Anchored block action menu opened when clicking a block's grip handle.
#[compose]
pub fn block_action_menu_popover(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
) -> Entity {
    let anchor = match editor.block_menu_anchor() {
        Some(entity) => AnchorTarget::Entity(entity),
        None => AnchorTarget::Point(Point::new(260, 180)),
    };
    let popover = Popover::new(anchor)
        .with_placement(Placement::BottomStart)
        .with_offset(Fixed::from_int(4))
        .with_dismiss(DismissPolicy::ConsumeOutsideClick);

    ui! {
        Stack (width: 176) [PointerFocus::Preserve, popover] on Popover::Dismissed {
            editor.close_block_menu();
        } {
            View [
                DropShadow::new(id("su_block_menu_card"))
                    .with_blur_radius(14)
                    .with_offset(0, 5)
                    .with_opacity(72)
            ]

            Column (
                id: "su_block_menu_card",
                width: Dimension::FULL,
                padding: (6, 6),
                gap: 2,
                bg_color: tokens::CANVAS,
                border: (tokens::HAIRLINE, 1),
                border_radius: 9
            ) [PointerFocus::Preserve] {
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
                    if let Some((block_id, page_name)) = editor.block_menu_target() {
                        editor.close_block_menu();
                        insert_and_focus_block(&bus, &editor, &suggest, page_name, Some(block_id));
                    }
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
                    if let Some((block_id, page_name)) = editor.block_menu_target() {
                        editor.close_block_menu();
                        if let Some(prev) = state.neighbor_block(&page_name, block_id, BlockDirection::Previous) {
                            let before_prev = state.neighbor_block(&page_name, prev.id, BlockDirection::Previous);
                            bus.send(CoreCmd::MoveBlock {
                                block_id,
                                target_page_name: page_name,
                                after_block_id: before_prev.map(|b| b.id),
                            });
                        }
                    }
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
                    if let Some((block_id, page_name)) = editor.block_menu_target() {
                        editor.close_block_menu();
                        if let Some(next) = state.neighbor_block(&page_name, block_id, BlockDirection::Next) {
                            bus.send(CoreCmd::MoveBlock {
                                block_id,
                                target_page_name: page_name,
                                after_block_id: Some(next.id),
                            });
                        }
                    }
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
                    if let Some((block_id, _)) = editor.block_menu_target() {
                        editor.close_block_menu();
                        if editor.editing_block_id() == Some(block_id) {
                            editor.exit_inline_edit();
                        } else {
                            flush_and_exit_editor(&bus, &editor, &suggest);
                        }
                        bus.send(CoreCmd::DeleteBlock { block_id });
                    }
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
}
