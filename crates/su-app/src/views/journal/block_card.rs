use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::text_editing::SelectionChanged as TextSelectionChanged;
use mirui::ui::widgets::{ButtonSize, Placeholder, TextEditing};
use su_core::model::Block;

use crate::bridge::{CoreBus, InlineBlockEditor, flush_and_exit_editor, open_page};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::journal::{on_editor_key, on_editor_text_committed};
use crate::views::markdown::markdown_blocks_view;

/// Seamless Notion-style document block:
/// - In reading mode, stacks cleanly with neighboring blocks as one continuous document
///   (no per-block timestamps, bullets, or edit toolbars breaking the prose flow).
/// - Clicking any text opens an aligned inline editor in place; pressing Enter creates the
///   next block immediately below, Backspace on an empty block removes it and returns to the
///   previous block, and Up/Down arrows navigate smoothly across blocks.
#[compose]
#[allow(clippy::too_many_arguments)]
pub fn block_card(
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
    let source_page = block.page_name.clone();

    ui! {
        Column (
            width: Dimension::FULL,
            padding: (0, 2),
            gap: 4,
            shrink: 0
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
                    padding: (4, 3),
                    bg_color: tokens::CANVAS,
                    border_radius: 4,
                    focus_border_color: ColorToken::Primary,
                    font_size: ${ prefs.body_font_size() }
                ) [
                    InlineBlockEditor(block_id),
                    TextEditing::new(editor.edit_draft()),
                    TextInputCaret::new(),
                    Placeholder::new("输入内容…  [[ 双链  # 标签  ·  Enter 下一块  ·  Shift+Enter 换行"),
                ] on TextEditing::SelectionChanged(|ev: event!(TextSelectionChanged)| {
                    editor.update_cursor(ev.cursor as usize);
                }) on FocusChanged(|ev: event!(FocusChanged)| {
                    if !ev.focused
                        && editor.editing_block_id() == Some(block_id)
                        && editor.pending_focus_block() != Some(block_id)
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
}
