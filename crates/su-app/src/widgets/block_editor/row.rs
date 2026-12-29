use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::text_editing::SelectionChanged as TextSelectionChanged;
use mirui::ui::widgets::{ButtonSize, Placeholder, TextEditing};
use su_core::model::{Block, CoreCmd};

use crate::bridge::{CoreBus, InlineBlockEditor, flush_and_exit_editor, open_page};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::markdown::markdown_blocks_view;
use crate::widgets::block_editor::handle::{
    BLOCK_DRAG_GROUP, BLOCK_GUTTER_WIDTH, block_grip_handle,
};
use crate::widgets::block_editor::keyboard::{on_editor_key, on_editor_text_committed};

/// Reusable borderless block-editor row with a dedicated left grip handle (`Draggable`),
/// drop-to-reorder zone (`DropTarget`), and pixel-locked seamless inline editing.
#[compose]
#[allow(clippy::too_many_arguments)]
pub fn block_row(
    bus: model!(CoreBus),
    state: model!(AppState),
    block: Block,
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    show_source_page: bool,
) -> Entity {
    let block_id = block.id;
    let page_name_for_drop = block.page_name.clone();
    let source_page = block.page_name.clone();
    let drop_line_left = if show_source_page {
        0
    } else {
        BLOCK_GUTTER_WIDTH + 4
    };

    ui! {
        View (
            width: Dimension::FULL,
            padding: (0, 2),
            shrink: 0
        ) [DropTarget::new(BLOCK_DRAG_GROUP)] {
            Row (
                width: Dimension::FULL,
                gap: 4,
                align: AlignItems::FlexStart,
                shrink: 0
            ) {
                if !show_source_page {
                    block_grip_handle(block_id, state.clone(), editor.clone())
                }

                Column (
                    grow: 1,
                    shrink: 1,
                    gap: 4
                ) {
                    if show_source_page {
                        Row (width: Dimension::FULL, align: AlignItems::Center) {
                            Button (
                                text: source_page.clone(),
                                height: 22,
                                padding: (7, 1),
                                border_radius: 5,
                                font_size: 11,
                                size: ButtonSize::Compact,
                                normal_color: tokens::LINK_BG,
                                pressed_color: ColorToken::Primary,
                                text_color: tokens::LINK_FG,
                                pressed_text_color: ColorToken::OnPrimary
                            ) on Tap {
                                open_page(&bus, &nav, &editor, &suggest, source_page.clone());
                            }
                        }
                    }

                    if ${ editor.editing_block_id() == Some(block_id) } {
                        TextInput (
                            lines: 1,
                            max_rows: 16,
                            width: Dimension::FULL,
                            padding: (0, 0),
                            bg_color: Color::rgba(0, 0, 0, 0),
                            border_radius: 0,
                            focus_border_color: Color::rgba(0, 0, 0, 0),
                            cursor_color: ColorToken::Primary,
                            font_size: ${ prefs.body_font_size() }
                        ) [
                            InlineBlockEditor(block_id),
                            TextEditing::new(editor.edit_draft()),
                            TextInputCaret::new(),
                            Placeholder::new("输入内容…  [[ 双链  # 标签"),
                        ] on TextEditing::SelectionChanged(|ev: event!(TextSelectionChanged)| {
                            editor.update_cursor(ev.cursor as usize);
                        }) on FocusChanged(|ev: event!(FocusChanged)| {
                            if !ev.focused
                                && editor.editing_block_id() == Some(block_id)
                                && editor.pending_focus_block() != Some(block_id)
                                && !editor.has_pending_split_for(block_id)
                            {
                                flush_and_exit_editor(&bus, &editor, &suggest);
                            }
                        }) on Key(on_editor_key::callback(
                            bus.clone(),
                            state.clone(),
                            editor.clone(),
                            suggest.clone(),
                        )) on TextCommitted(on_editor_text_committed::callback(editor.clone()))
                    } else {
                        markdown_blocks_view(
                            bus.clone(),
                            block,
                            editor.clone(),
                            suggest.clone(),
                            prefs.clone(),
                            nav.clone(),
                        )
                    }
                }
            }

            if ${ !show_source_page && editor.drag_over_block_id() == Some(block_id) } {
                View (
                    position: Position::Absolute,
                    left: drop_line_left,
                    top: @height { (height - Fixed::from_int(2)).max(Fixed::ZERO) },
                    width: @width { (width - Fixed::from_int(drop_line_left)).max(Fixed::ZERO) },
                    height: 2,
                    border_radius: 1,
                    bg_color: ColorToken::Primary
                )
            }
        } on HoverChanged(|ev: event!(HoverChanged)| {
            if !show_source_page {
                editor.set_hovered_block(block_id, ev.hovered);
            }
        }) on DragEnter(|ev: event!(DragEnter)| {
            if !show_source_page && ev.payload as i64 != block_id {
                editor.set_drag_over_block(Some(block_id));
            }
        }) on DragLeave(|_ev: event!(DragLeave)| {
            if editor.drag_over_block_id() == Some(block_id) {
                editor.set_drag_over_block(None);
            }
        }) on Dropped(|ev: event!(Dropped)| {
            editor.set_drag_over_block(None);
            let dragged_id = ev.payload as i64;
            if !show_source_page && dragged_id != block_id {
                bus.send(CoreCmd::MoveBlock {
                    block_id: dragged_id,
                    target_page_name: page_name_for_drop.clone(),
                    after_block_id: Some(block_id),
                });
            }
        })
    }
}
