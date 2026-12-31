use super::toolbar::{ICON_BTN, toolbar_divider};
use crate::models::{ActiveEditor, ActiveEditorRef, SelectionBar};
use crate::theme::tokens;
use crate::views::styles::{GHOST_BTN, PRIMARY_BTN};
use crate::widgets::block_editor::format::{self, Formatting, Status, TOOLS, Tool};
use crate::widgets::block_editor::on_single_line_key;
use crate::widgets::block_editor::selection_position::{SelectionAnchor, SelectionPopover};
use crate::widgets::lucide::{Lucide, LucideIcon};
use crate::window::ToolbarControl;
use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::popover::{DismissPolicy, Popover};
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Placeholder, TextEditing};
use su_core::parser::InlineKind;

const HEIGHT: i32 = 40;
const FORM_WIDTH: i32 = 336;

#[compose]
pub(super) fn selection_toolbar(anchor: SelectionAnchor, editor: model!(ActiveEditor)) -> Entity {
    let bar = anchor.bar;
    let tools = editor
        .active()
        .map(|session| {
            let doc = session.borrow();
            doc.buffer.read_str(|source| {
                let formatting = Formatting::new(source, &doc.syntax, doc.selection.range());
                TOOLS
                    .iter()
                    .map(|&tool| (tool, formatting.status(tool.kind)))
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default();
    let copy_only = tools.iter().all(|(_, status)| *status == Status::Disabled);
    let width = if copy_only { 74 } else { 286 };
    let popup = anchor
        .popover(width, HEIGHT)
        .with_dismiss(DismissPolicy::PassThrough);
    ui! {
        Row (
            width: width, height: HEIGHT, padding: 4,
            align: AlignItems::Center, justify: JustifyContent::SpaceBetween,
            bg_color: tokens::CANVAS, border_radius: 10,
            border: (ColorToken::Outline, 1)
        ) [HitTarget, PointerFocus::Preserve, popup, SelectionPopover(editor.clone())] on Popover::Dismissed {
            editor.dismiss_selection_bar(bar);
        } {
            if !copy_only {
                walk tools with item {
                    if item.0.kind == InlineKind::WikiLink {
                        toolbar_divider()
                    }
                    format_button(item.0, item.1, bar, editor.clone())
                }
                toolbar_divider()
            }
            Button (
                style: ICON_BTN,
                width: if copy_only { 64 } else { 30 },
                size: ButtonSize::Custom
            ) [PointerFocus::Preserve, ToolbarControl::new("复制")] {
                Row (align: AlignItems::Center, gap: 5) {
                    View (frame: 16) [LucideIcon::new(Lucide::Copy, ColorToken::OnSurfaceVariant)]
                    if copy_only {
                        Text ("复制", font_size: 12, text_color: ColorToken::OnSurface, paragraph: ParagraphStyle::label())
                    }
                }
            } on Tap(|commands: commands!()| {
                if editor.selection_bar() == Some(bar) {
                    commands.clipboard().copy(bar.node);
                    editor.dismiss_selection_bar(bar);
                }
            })
        }
    }
}

#[compose]
fn format_button(
    tool: Tool,
    status: Status,
    bar: SelectionBar,
    editor: model!(ActiveEditor),
) -> Entity {
    let control = ToolbarControl::new(tool.label);
    let control = match tool.shortcut {
        Some((_, _, keys)) => control.shortcut(keys),
        None => control,
    };
    let active = status == Status::Active;
    let color = if active {
        ColorToken::Primary
    } else {
        ColorToken::OnSurface
    };
    let stroke = if tool.kind == InlineKind::Bold {
        3.0
    } else {
        2.0
    };
    ui! {
        View (frame: 30, align: AlignItems::Center, justify: JustifyContent::Center) [PointerFocus::Preserve] {
            if status == Status::Disabled {
                View (frame: 17) [LucideIcon::new(tool.icon, tokens::THREAD).with_stroke(stroke)]
            } else {
                Button (
                    style: ICON_BTN, size: ButtonSize::Custom,
                    normal_color: if active { tokens::NAV_ACTIVE } else { tokens::CANVAS }
                ) [PointerFocus::Preserve, control] on Tap {
                    if editor.selection_bar() == Some(bar)
                        && let Some(session) = editor.active()
                        && session.borrow().generation == bar.generation
                    {
                        if tool.kind == InlineKind::MarkdownLink {
                            if let Some((url, _)) = format::selected_hyperlink(&session.borrow()) {
                                editor.edit_hyperlink(bar, url);
                            }
                        } else {
                            format::apply(&mut session.borrow_mut(), tool.kind);
                        }
                    }
                } {
                    View (frame: 17) [LucideIcon::new(tool.icon, color).with_stroke(stroke)]
                }
            }
        }
    }
}

fn submit(editor: &ActiveEditorRef, bar: SelectionBar, remove: bool) {
    if editor.hyperlink_form() != Some(bar) {
        return;
    }
    let Some(session) = editor.active() else {
        return;
    };
    let mut doc = session.borrow_mut();
    if doc.generation == bar.generation {
        let url = (!remove).then(|| editor.hyperlink_input().read(|s| s.to_string()));
        if !format::edit_hyperlink(&mut doc, url.as_deref()) {
            editor.report_invalid_hyperlink();
            return;
        }
    }
    editor.close_hyperlink();
}

#[compose]
pub(super) fn hyperlink_form(anchor: SelectionAnchor, editor: model!(ActiveEditor)) -> Entity {
    let bar = anchor.bar;
    let remove = editor
        .active()
        .and_then(|session| format::selected_hyperlink(&session.borrow()))
        .is_some_and(|(_, can_remove)| can_remove);
    let popup = anchor.popover(FORM_WIDTH, 116);
    ui! {
        Column (
            width: FORM_WIDTH, padding: 10, gap: 7, bg_color: tokens::CANVAS,
            border: (ColorToken::Outline, 1), border_radius: 10
        ) [popup, SelectionPopover(editor.clone()), FocusScope::modal(), PointerFocus::Preserve] {
            Row (width: Dimension::FULL, gap: 6, align: AlignItems::Center) {
                View (frame: 15) [LucideIcon::new(Lucide::Link, tokens::LINK_FG)]
                Text ("超链接", font_size: 13, text_color: ColorToken::OnSurface, paragraph: ParagraphStyle::label_start())
            }
            TextInput (
                width: Dimension::FULL, height: 30, padding: (8, 4), font_size: 13,
                bg_color: tokens::INPUT_BG, border_radius: 6, border: (tokens::HAIRLINE, 1)
            ) [
                TextEditing::new(editor.hyperlink_input()), TextInputCaret::new(),
                Placeholder::new("粘贴或输入链接地址"), InitialFocus,
            ] on Key(on_single_line_key::callback(editor.hyperlink_input()))
            on FocusChanged(|node: entity!(), ev: event!(FocusChanged), commands: commands!()| {
                if ev.focused { commands.selection().select_all(node); }
            })
            on TextEditing::Submitted { submit(&editor, bar, false); }
            if ${ editor.hyperlink_error() } {
                Text ("请输入链接地址", font_size: 12, text_color: ColorToken::Error, paragraph: ParagraphStyle::label_start())
            }
            Row (width: Dimension::FULL, gap: 6, align: AlignItems::Center) [PointerFocus::Preserve] {
                if remove {
                    Button (text: "移除链接", style: GHOST_BTN, size: ButtonSize::Compact)
                        [PointerFocus::Preserve] on Tap { submit(&editor, bar, true); }
                }
                View (grow: 1)
                Button (text: "取消", style: GHOST_BTN, size: ButtonSize::Compact)
                    [PointerFocus::Preserve] on Tap { editor.close_hyperlink(); }
                Button (text: "保存", style: PRIMARY_BTN, size: ButtonSize::Compact)
                    [PointerFocus::Preserve] on Tap { submit(&editor, bar, false); }
            }
        } on Popover::Dismissed { editor.close_hyperlink(); }
    }
}
