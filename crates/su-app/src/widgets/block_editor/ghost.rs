use mirui::prelude::*;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};

use crate::bridge::{CoreBus, insert_and_focus_block};
use crate::models::{ActiveEditor, LinkSuggest};
use crate::theme::tokens;
use crate::widgets::block_editor::handle::BLOCK_GUTTER_WIDTH;

/// Trailing blank block line aligned cleanly to the prose column:
/// - No icon in the left grip gutter.
/// - Shows a quiet placeholder hint only when the page is empty (`show_hint == true`);
///   when the page already has content, renders as a clean clickable empty line.
#[compose]
pub fn block_ghost_line(
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    page_name: String,
    after_block_id: Option<i64>,
    show_hint: bool,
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
                shrink: 0
            )
            Button (
                grow: 1,
                height: 28,
                padding: (0, 4),
                justify: JustifyContent::FlexStart,
                align: AlignItems::Center,
                border_radius: 4,
                size: ButtonSize::Custom,
                normal_color: tokens::CANVAS,
                pressed_color: tokens::CANVAS
            ) [PointerFocus::Preserve] {
                if show_hint {
                    Text (
                        hint,
                        font_size: 13,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
            } on Tap {
                insert_and_focus_block(
                    &bus,
                    &editor,
                    &suggest,
                    page_name.clone(),
                    after_block_id,
                );
            }
        }
    }
}
