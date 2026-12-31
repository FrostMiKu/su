use super::{BORDER, CARET_GAP, MENU_PADDING};
use crate::models::{ActiveEditor, ActiveEditorRef, EditorSuggestion, EditorSuggestionRef};
use crate::theme::tokens;
use crate::widgets::block_editor::commands::{Command, execute};
use crate::widgets::lucide::LucideIcon;
use mirui::prelude::*;
use mirui::surface::RenderViewport;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Scrollbar};

const GROUP_HEIGHT: i32 = 24;
const ROW_HEIGHT: i32 = 32;
const MAX_HEIGHT: i32 = ROW_HEIGHT * 8 + GROUP_HEIGHT * 2;

#[mirui::component]
#[derive(Clone)]
struct CommandRow(Command);

#[mirui::component]
#[derive(Clone)]
struct CommandList {
    editor: ActiveEditorRef,
    suggest: EditorSuggestionRef,
}

/// Leave the writing line visible even when neither side fits the full menu.
/// Popover chooses the side and Scroll handles the remaining commands.
#[system(order = Normal, expect = CommandList)]
pub fn sync_command_menu(
    lists: query!(CommandList, mut Style),
    rows: query!(Entity, CommandRow),
    carets: query!(TextInputCaret),
    viewport: res!(optional RenderViewport),
    commands: commands!(),
) {
    let mut reveal = None;
    for (list, mut style) in lists {
        let caret = list
            .editor
            .focused_editor_entity()
            .and_then(|node| carets.get(node))
            .and_then(|caret| caret.rect);
        if let (Some(caret), Some(viewport)) = (caret, viewport.as_deref()) {
            let height = Fixed::from(viewport.0.logical_size().1);
            let available = caret.y.max(height - caret.y - caret.h).to_int();
            let frame = 2 * (MENU_PADDING + BORDER) + CARET_GAP;
            let limit = Dimension::px((available - frame).clamp(ROW_HEIGHT, MAX_HEIGHT));
            if style.layout.max_height != limit {
                style.layout.max_height = limit;
            }
        }
        if let Some(selected) = list.suggest.pending_reveal() {
            reveal = Some((selected, list.suggest.clone()));
        }
    }
    if let Some((selected, suggest)) = reveal {
        for (node, row) in rows {
            if row.0 == selected {
                commands.scroll_into(node);
                suggest.revealed();
                break;
            }
        }
    }
}

fn rows(commands: Vec<Command>) -> Vec<(usize, Command, bool)> {
    let mut group = None;
    commands
        .into_iter()
        .enumerate()
        .map(|(i, command)| {
            let header = group != Some(command.group());
            group = Some(command.group());
            (i, command, header)
        })
        .collect()
}

fn list_height(commands: Vec<Command>) -> i32 {
    rows(commands)
        .iter()
        .map(|(_, _, header)| ROW_HEIGHT + if *header { GROUP_HEIGHT } else { 0 })
        .sum::<i32>()
        .min(MAX_HEIGHT)
}

#[compose]
pub fn command_list(editor: model!(ActiveEditor), suggest: model!(EditorSuggestion)) -> Entity {
    let list = CommandList {
        editor: editor.clone(),
        suggest: suggest.clone(),
    };
    ui! {
        Scroll (
            width: Dimension::FULL,
            height: ${ Dimension::px(list_height(suggest.commands())) }
        ) [list, Scrollbar::vertical(), PointerFocus::Preserve] {
            Column (width: Dimension::FULL, shrink: 0) [PointerFocus::Preserve] {
                walk ${ rows(suggest.commands()) } with row by row.clone() {
                    command_row(row.0, row.1.clone(), row.2, editor.clone(), suggest.clone())
                }
            }
        }
    }
}

#[compose]
fn command_row(
    index: usize,
    command: Command,
    header: bool,
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
) -> Entity {
    let label = command.title.to_string();
    let hint = command.hint();
    let icon = command.icon;
    let group = command.group();
    ui! {
        Column (width: Dimension::FULL, shrink: 0) [PointerFocus::Preserve, CommandRow(command.clone())] {
            if header {
                Row (height: GROUP_HEIGHT, align: AlignItems::Center, padding: (9, 0)) {
                    Text (
                        group,
                        font_size: 12,
                        text_color: ColorToken::OnSurfaceVariant,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
            }
            Button (
                width: Dimension::FULL,
                height: ROW_HEIGHT,
                padding: (10, 0),
                gap: 10,
                align: AlignItems::Center,
                border_radius: 6,
                size: ButtonSize::Custom,
                normal_color: ${ if suggest.selected_idx() == index { ColorToken::Primary } else { tokens::CANVAS } }
            ) [PointerFocus::Preserve] on Tap {
                execute(&editor, &suggest, command.clone());
            } {
                LucideIcon (
                    frame: 16,
                    shrink: 0,
                    icon: icon,
                    color: ${ ThemedColor::from(if suggest.selected_idx() == index { ColorToken::OnPrimary } else { ColorToken::OnSurfaceVariant }) }
                )
                Text (
                    label,
                    grow: 1,
                    font_size: 13,
                    text_color: ${ if suggest.selected_idx() == index { ColorToken::OnPrimary } else { ColorToken::OnSurface } },
                    paragraph: ParagraphStyle::label_start()
                )
                Text (
                    hint,
                    font_size: 12,
                    text_color: ${ if suggest.selected_idx() == index { ColorToken::OnPrimary } else { tokens::TEXT_FAINT } },
                    paragraph: ParagraphStyle::label_end()
                )
            }
        }
    }
}
