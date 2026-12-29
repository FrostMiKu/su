use mirui::prelude::*;
use mirui::ui::icons::{ICON_ARROW_DOWN, ICON_ARROW_UP, ICON_CROSS, ICON_PLUS};
use mirui::ui::widgets::popover::{AnchorTarget, DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ButtonSize, DropShadow, ParagraphStyle};
use su_core::model::CoreCmd;

use crate::bridge::{CoreBus, flush_and_exit_editor, insert_and_focus_block};
use crate::models::{ActiveEditor, AppState, LinkSuggest};
use crate::theme::tokens;

/// Drag-and-drop group ID shared by all block grip handles and block drop targets.
pub const BLOCK_DRAG_GROUP: u32 = 0x5355_0001;

/// Fixed left gutter width reserved for the block grip handle so prose never shifts.
pub const BLOCK_GUTTER_WIDTH: i32 = 24;

/// Build a crisp 6-dot (2x3) Notion-style grip icon vector `Path` in MirUI's 24x24 viewbox.
pub fn grip_dots_path() -> Path {
    let mut path = Path::new();
    let cols = [8, 15];
    let rows = [5, 11, 17];
    let size = Fixed::from_int(3);
    for &y in &rows {
        for &x in &cols {
            let fx = Fixed::from_int(x);
            let fy = Fixed::from_int(y);
            path.move_to(Point::new(fx, fy))
                .line_to(Point::new(fx + size, fy))
                .line_to(Point::new(fx + size, fy + size))
                .line_to(Point::new(fx, fy + size))
                .close();
        }
    }
    path
}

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

/// Notion-style left block grip handle:
/// - Drag to reorder blocks across the page via MirUI's native `Draggable` protocol.
/// - Tap to open the anchored block action menu (`Popover`).
#[compose]
pub fn block_grip_handle(
    block_id: i64,
    state: model!(AppState),
    editor: model!(ActiveEditor),
) -> Entity {
    let grip_path = grip_dots_path();
    ui! {
        View (
            width: BLOCK_GUTTER_WIDTH,
            padding: Padding {
                top: Dimension::px(2),
                right: Dimension::px(0),
                bottom: Dimension::px(0),
                left: Dimension::px(0),
            },
            justify: JustifyContent::Center,
            align: AlignItems::FlexStart,
            shrink: 0
        ) [PointerFocus::Preserve] {
            Button (
                frame: (20, 20),
                border_radius: 5,
                justify: JustifyContent::Center,
                align: AlignItems::Center,
                size: ButtonSize::Custom,
                normal_color: ${
                    if editor.editing_block_id() == Some(block_id)
                        || editor
                            .block_menu_target()
                            .as_ref()
                            .is_some_and(|(id, _)| *id == block_id)
                    {
                        tokens::CARD_BG
                    } else {
                        tokens::CANVAS
                    }
                },
                pressed_color: tokens::NAV_ACTIVE
            ) [
                PointerFocus::Preserve,
                Draggable::new(BLOCK_DRAG_GROUP).with_payload(block_id as u64),
            ] {
                Icon (
                    path: grip_path,
                    frame: 14,
                    color: ${
                        if editor.editing_block_id() == Some(block_id)
                            || editor
                                .block_menu_target()
                                .as_ref()
                                .is_some_and(|(id, _)| *id == block_id)
                        {
                            ColorToken::OnSurfaceVariant
                        } else {
                            tokens::THREAD
                        }
                    }
                )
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
                        Icon (ICON_PLUS, frame: 12, color: ColorToken::OnSurfaceVariant)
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
                        if let Some(prev) = state.neighbor_block(&page_name, block_id, -1) {
                            let before_prev = state.neighbor_block(&page_name, prev.id, -1);
                            bus.send(CoreCmd::MoveBlock {
                                block_id,
                                target_page_name: page_name,
                                after_block_id: before_prev.map(|b| b.id),
                            });
                        }
                    }
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        Icon (ICON_ARROW_UP, frame: 12, color: ColorToken::OnSurfaceVariant)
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
                        if let Some(next) = state.neighbor_block(&page_name, block_id, 1) {
                            bus.send(CoreCmd::MoveBlock {
                                block_id,
                                target_page_name: page_name,
                                after_block_id: Some(next.id),
                            });
                        }
                    }
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        Icon (ICON_ARROW_DOWN, frame: 12, color: ColorToken::OnSurfaceVariant)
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
                        Icon (ICON_CROSS, frame: 11, color: ColorToken::Error)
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
