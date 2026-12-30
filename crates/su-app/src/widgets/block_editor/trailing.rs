use mirui::prelude::*;
use mirui::ui::widgets::ParagraphStyle;
use su_core::model::Block;

use crate::bridge::{CoreBus, activate_trailing_node};
use crate::models::{ActiveEditor, ActiveEditorRef, AppState, LinkSuggest, UiPrefs};
use crate::theme::tokens;

/// Vertical padding shared by `block_row` and `trailing_node` (2px top + 2px bottom).
pub const BLOCK_ROW_VERTICAL_PADDING: i32 = 2;

/// Single source of truth for the muted continuation placeholder shared by
/// `trailing_node` and focused empty `block_row` editors.
pub const CONTINUE_WRITING_PLACEHOLDER: &str = "继续写作…";

/// Single source of truth for the inner height of a single-line empty block row,
/// shared by unedited empty blocks and the virtual `TrailingNode` so toggling
/// between them keeps surrounding layout stationary.
pub fn single_line_block_height(font_size: u16) -> i32 {
    ((f32::from(font_size.max(11)) * 1.45).ceil() as i32).max(22)
}

/// Total height of one trailing writer row including vertical padding.
pub fn trailing_node_height(font_size: u16) -> i32 {
    single_line_block_height(font_size) + BLOCK_ROW_VERTICAL_PADDING * 2
}

/// Resolved state for a page's virtual trailing empty line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TrailingNodeSlot {
    pub after_block_id: Option<i64>,
}

/// Single source of truth for whether a page needs a virtual `TrailingNode` below its blocks.
///
/// Returns `None` when the page's last block is already an empty block (either currently
/// being edited with an empty draft or stored blank), keeping at most one empty trailing row.
pub fn trailing_node_slot(blocks: &[Block], editor: &ActiveEditorRef) -> Option<TrailingNodeSlot> {
    let Some(last) = blocks.last() else {
        return Some(TrailingNodeSlot {
            after_block_id: None,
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
    })
}

/// Virtual trailing empty block line aligned flush with the block prose column.
///
/// Always displays the unified muted continuation placeholder so users immediately recognize
/// they can click to write, and matches the exact height and font size of one empty `block_row`
/// so clicking replaces it in place with zero layout shift.
#[compose]
#[allow(clippy::too_many_arguments)]
pub fn trailing_node(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    page_name: String,
    slot: TrailingNodeSlot,
) -> Entity {
    ui! {
        View (
            width: Dimension::FULL,
            height: ${ Dimension::px(trailing_node_height(prefs.body_font_size())) },
            padding: (0, BLOCK_ROW_VERTICAL_PADDING),
            justify: JustifyContent::FlexStart,
            align: AlignItems::FlexStart,
            shrink: 0
        ) [HitTarget, PointerFocus::Preserve] {
            Text (
                CONTINUE_WRITING_PLACEHOLDER,
                width: Dimension::FULL,
                font_size: ${ prefs.body_font_size() },
                text_color: tokens::TEXT_FAINT,
                paragraph: ParagraphStyle::label_start()
            )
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

/// Persistent transparent blank canvas region beneath the trailing empty line.
///
/// Stays mounted whether the trailing line is virtual or already an active empty block,
/// keeping below-block sections stationary while letting clicks anywhere in the open space
/// focus the trailing writing line.
#[compose]
pub fn trailing_hit_area(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    page_name: String,
    height_px: i32,
) -> Entity {
    ui! {
        View (
            width: Dimension::FULL,
            height: height_px,
            shrink: 0
        ) [HitTarget, PointerFocus::Preserve] on Tap {
            activate_trailing_node(
                &bus,
                &state,
                &editor,
                &suggest,
                page_name.clone(),
                None,
            );
        }
    }
}
