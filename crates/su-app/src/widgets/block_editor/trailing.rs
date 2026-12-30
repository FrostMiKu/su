use mirui::prelude::*;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};
use su_core::model::Block;

use crate::bridge::{CoreBus, activate_trailing_node};
use crate::models::{ActiveEditor, ActiveEditorRef, AppState, LinkSuggest};
use crate::theme::tokens;

/// Resolved state for a page's virtual trailing writer node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrailingNodeSlot {
    pub after_block_id: Option<i64>,
    pub show_hint: bool,
}

/// Single source of truth for whether a page needs a virtual `TrailingNode` below its blocks.
///
/// Returns `None` when the page's last block is already an empty block (either currently
/// being edited with an empty draft or stored blank), preventing duplicate trailing empty rows.
pub fn trailing_node_slot(blocks: &[Block], editor: &ActiveEditorRef) -> Option<TrailingNodeSlot> {
    let Some(last) = blocks.last() else {
        return Some(TrailingNodeSlot {
            after_block_id: None,
            show_hint: true,
        });
    };
    let last_is_empty = if editor.editing_block_id() == Some(last.id) {
        editor.editing_draft_empty()
    } else {
        last.content.trim().is_empty()
    };
    if last_is_empty {
        return None;
    }
    Some(TrailingNodeSlot {
        after_block_id: Some(last.id),
        show_hint: false,
    })
}

/// Virtual trailing writable region aligned flush with the block prose column.
///
/// - Shown when the page is empty (with a quiet placeholder hint) or ends with a non-empty block.
/// - Hidden while the last block is already an empty trailing block, so clicking outside blurs
///   and auto-cleans the empty block back to this virtual `TrailingNode`.
#[compose]
#[allow(clippy::too_many_arguments)]
pub fn trailing_node(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    page_name: String,
    slot: TrailingNodeSlot,
    height_px: i32,
    hint: &'static str,
) -> Entity {
    ui! {
        Button (
            width: Dimension::FULL,
            height: height_px,
            padding: (0, 4),
            justify: JustifyContent::FlexStart,
            align: AlignItems::FlexStart,
            border_radius: 4,
            size: ButtonSize::Custom,
            normal_color: tokens::CANVAS,
            pressed_color: tokens::CANVAS,
            shrink: 0
        ) [PointerFocus::Preserve] {
            if slot.show_hint {
                Text (
                    hint,
                    font_size: 13,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_start()
                )
            }
        } on Tap {
            activate_trailing_node(
                &bus,
                &state,
                &editor,
                &suggest,
                page_name.clone(),
                slot.after_block_id,
            );
        }
    }
}
