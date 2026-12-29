use mirui::prelude::*;
use mirui::ui::icons::ICON_PLUS;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};

use crate::bridge::{CoreBus, insert_and_focus_block};
use crate::models::{ActiveEditor, LinkSuggest};
use crate::theme::tokens;
use crate::widgets::block_editor::handle::BLOCK_GUTTER_WIDTH;

/// Quiet left-aligned trailing ghost block line aligned cleanly to the prose column.
#[compose]
pub fn block_ghost_line(
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    page_name: String,
    after_block_id: Option<i64>,
    hint: &'static str,
) -> Entity {
    ui! {
        Row (
            width: Dimension::FULL,
            gap: 4,
            align: AlignItems::Center,
            shrink: 0
        ) {
            View (
                width: BLOCK_GUTTER_WIDTH,
                height: 28,
                justify: JustifyContent::Center,
                align: AlignItems::Center,
                shrink: 0
            ) {
                Icon (
                    ICON_PLUS,
                    frame: 12,
                    color: tokens::TEXT_FAINT
                )
            }
            Button (
                grow: 1,
                height: 28,
                padding: (0, 4),
                justify: JustifyContent::FlexStart,
                align: AlignItems::Center,
                border_radius: 5,
                size: ButtonSize::Custom,
                normal_color: tokens::CANVAS,
                pressed_color: tokens::CARD_BG
            ) on Tap {
                insert_and_focus_block(
                    &bus,
                    &editor,
                    &suggest,
                    page_name.clone(),
                    after_block_id,
                );
            } {
                Text (
                    hint,
                    font_size: 13,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_start()
                )
            }
        }
    }
}
