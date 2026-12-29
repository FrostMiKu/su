use mirui::prelude::*;
use mirui::ui::icons::ICON_CHECK;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{Checkbox, ParagraphStyle};
use su_core::model::{Block, CoreCmd, MarkdownBlock, RichSpan};
use su_core::parser::toggle_task_checkbox;

use crate::bridge::{CoreBus, flush_and_exit_editor, open_page};
use crate::models::{ActiveEditor, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::rich_text::{RichAction, RichParagraph, estimate_rich_height};
use crate::views::styles::BODY_PARAGRAPH;

const BASE_READ_COLUMN_PX: i32 = 676;

/// Renders a Block's parsed Markdown AST with inline rich highlights,
/// clickable `[[WikiLink]]` / `#hashtag` pills, and interactive task checkboxes.
#[compose]
pub fn markdown_blocks_view(
    bus: model!(CoreBus),
    block: Block,
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let block_id = block.id;
    let page_name = block.page_name;
    let raw_content = block.content;
    ui! {
        Column (width: Dimension::FULL, gap: 4, shrink: 0) {
            walk block.markdown with node {
                markdown_block_node(
                    node,
                    block_id,
                    page_name.clone(),
                    raw_content.clone(),
                    bus.clone(),
                    editor.clone(),
                    suggest.clone(),
                    prefs.clone(),
                    nav.clone(),
                    BASE_READ_COLUMN_PX,
                )
            }
        }
    }
}

#[compose]
#[allow(clippy::too_many_arguments)]
fn markdown_block_node(
    node: MarkdownBlock,
    block_id: i64,
    page_name: String,
    raw_content: String,
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    approx_width_px: i32,
) -> Entity {
    let body_size = prefs.body_font_size();
    match node {
        MarkdownBlock::Heading { level, spans } => {
            let font_size = match level {
                1 => body_size.saturating_add(6),
                2 => body_size.saturating_add(4),
                _ => body_size.saturating_add(2),
            };
            let top_pad = match level {
                1 => 4,
                2 => 3,
                _ => 2,
            };
            ui! {
                View (
                    width: Dimension::FULL,
                    padding: Padding {
                        top: Dimension::px(top_pad),
                        right: Dimension::px(0),
                        bottom: Dimension::px(1),
                        left: Dimension::px(0),
                    },
                    shrink: 0
                ) {
                    interactive_rich_paragraph(
                        spans,
                        font_size,
                        true,
                        false,
                        false,
                        approx_width_px,
                        block_id,
                        page_name,
                        raw_content,
                        bus,
                        editor,
                        suggest,
                        nav,
                    )
                }
            }
        }
        MarkdownBlock::Paragraph { spans } => {
            ui! {
                interactive_rich_paragraph(
                    spans,
                    body_size,
                    false,
                    false,
                    false,
                    approx_width_px,
                    block_id,
                    page_name,
                    raw_content,
                    bus,
                    editor,
                    suggest,
                    nav,
                )
            }
        }
        MarkdownBlock::BlockQuote { blocks } => {
            let inner_w = (approx_width_px - 22).max(160);
            ui! {
                Row (
                    width: Dimension::FULL,
                    padding: Padding {
                        top: Dimension::px(4),
                        right: Dimension::px(10),
                        bottom: Dimension::px(4),
                        left: Dimension::px(12),
                    },
                    bg_color: tokens::CARD_BG,
                    border_radius: 6,
                    shrink: 0
                ) {
                    View (
                        position: Position::Absolute,
                        left: 0,
                        top: 2,
                        width: 3,
                        height: Dimension::FULL,
                        border_radius: 2,
                        bg_color: tokens::THREAD
                    )
                    Column (width: Dimension::FULL, gap: 4, shrink: 0) {
                        walk blocks with inner {
                            markdown_block_node(
                                inner,
                                block_id,
                                page_name.clone(),
                                raw_content.clone(),
                                bus.clone(),
                                editor.clone(),
                                suggest.clone(),
                                prefs.clone(),
                                nav.clone(),
                                inner_w,
                            )
                        }
                    }
                }
            }
        }
        MarkdownBlock::BulletItem { depth, spans } => {
            let indent = i32::from(depth) * 18;
            let inner_w = (approx_width_px - indent - 20).max(160);
            let dot_top = (i32::from(body_size) / 2).max(6);
            ui! {
                Row (
                    width: Dimension::FULL,
                    padding: Padding {
                        top: Dimension::px(0),
                        right: Dimension::px(0),
                        bottom: Dimension::px(0),
                        left: Dimension::px(indent),
                    },
                    gap: 8,
                    align: AlignItems::FlexStart,
                    shrink: 0
                ) {
                    View (
                        width: 12,
                        padding: Padding {
                            top: Dimension::px(dot_top),
                            right: Dimension::px(0),
                            bottom: Dimension::px(0),
                            left: Dimension::px(3),
                        },
                        shrink: 0
                    ) {
                        View (
                            width: 5,
                            height: 5,
                            border_radius: 3,
                            bg_color: tokens::TEXT_FAINT
                        )
                    }
                    View (grow: 1.0, shrink: 1) {
                        interactive_rich_paragraph(
                            spans,
                            body_size,
                            false,
                            false,
                            false,
                            inner_w,
                            block_id,
                            page_name,
                            raw_content,
                            bus,
                            editor,
                            suggest,
                            nav,
                        )
                    }
                }
            }
        }
        MarkdownBlock::OrderedItem {
            depth,
            number,
            spans,
        } => {
            let indent = i32::from(depth) * 18;
            let inner_w = (approx_width_px - indent - 28).max(160);
            let marker = format!("{number}.");
            ui! {
                Row (
                    width: Dimension::FULL,
                    padding: Padding {
                        top: Dimension::px(0),
                        right: Dimension::px(0),
                        bottom: Dimension::px(0),
                        left: Dimension::px(indent),
                    },
                    gap: 6,
                    align: AlignItems::FlexStart,
                    shrink: 0
                ) {
                    View (
                        width: 22,
                        padding: Padding {
                            top: Dimension::px(2),
                            right: Dimension::px(0),
                            bottom: Dimension::px(0),
                            left: Dimension::px(0),
                        },
                        shrink: 0
                    ) {
                        Text (
                            marker,
                            font: FontToken::Mono,
                            font_size: body_size.saturating_sub(2).max(11),
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                    View (grow: 1.0, shrink: 1) {
                        interactive_rich_paragraph(
                            spans,
                            body_size,
                            false,
                            false,
                            false,
                            inner_w,
                            block_id,
                            page_name,
                            raw_content,
                            bus,
                            editor,
                            suggest,
                            nav,
                        )
                    }
                }
            }
        }
        MarkdownBlock::TaskItem {
            depth,
            checked,
            checkbox_byte,
            spans,
        } => {
            let indent = i32::from(depth) * 18;
            let inner_w = (approx_width_px - indent - 26).max(160);
            let bus_chk = bus.clone();
            let raw_chk = raw_content.clone();
            ui! {
                Row (
                    width: Dimension::FULL,
                    padding: Padding {
                        top: Dimension::px(0),
                        right: Dimension::px(0),
                        bottom: Dimension::px(0),
                        left: Dimension::px(indent),
                    },
                    gap: 8,
                    align: AlignItems::FlexStart,
                    shrink: 0
                ) {
                    View (
                        padding: Padding {
                            top: Dimension::px(3),
                            right: Dimension::px(0),
                            bottom: Dimension::px(0),
                            left: Dimension::px(0),
                        },
                        shrink: 0
                    ) [PointerFocus::Preserve] {
                        Checkbox (
                            frame: (16, 16),
                            justify: JustifyContent::Center,
                            align: AlignItems::Center,
                            border: (
                                if checked {
                                    ColorToken::Primary
                                } else {
                                    tokens::THREAD
                                },
                                1,
                            ),
                            border_radius: 4,
                            checked: checked,
                            checked_color: ColorToken::Primary,
                            unchecked_color: tokens::INPUT_BG
                        ) [PointerFocus::Preserve] on Checkbox::Toggled {
                            if let Some(updated) = toggle_task_checkbox(&raw_chk, checkbox_byte) {
                                bus_chk.send(CoreCmd::UpdateBlock {
                                    block_id,
                                    content: updated,
                                });
                            }
                        } {
                            if checked {
                                Icon (
                                    ICON_CHECK,
                                    frame: 11,
                                    color: ColorToken::OnPrimary
                                )
                            }
                        }
                    }
                    View (grow: 1.0, shrink: 1) {
                        interactive_rich_paragraph(
                            spans,
                            body_size,
                            false,
                            checked,
                            checked,
                            inner_w,
                            block_id,
                            page_name,
                            raw_content,
                            bus,
                            editor,
                            suggest,
                            nav,
                        )
                    }
                }
            }
        }
        MarkdownBlock::CodeBlock { lang, code } => {
            ui! {
                Column (
                    width: Dimension::FULL,
                    padding: (12, 10),
                    gap: 4,
                    bg_color: tokens::CODE_BG,
                    border: (tokens::HAIRLINE, 1),
                    border_radius: 8,
                    shrink: 0
                ) on Tap {
                    flush_and_exit_editor(&bus, &editor, &suggest);
                    editor.begin_edit_block(block_id, &page_name, &raw_content);
                } {
                    if let Some(lang_label) = lang {
                        Text (
                            lang_label,
                            font: FontToken::Mono,
                            font_size: 10,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                    Text (
                        code,
                        width: Dimension::FULL,
                        font: FontToken::Mono,
                        font_size: body_size.saturating_sub(2).max(12),
                        text_color: ColorToken::OnSurface,
                        paragraph: BODY_PARAGRAPH
                    )
                }
            }
        }
        MarkdownBlock::Rule => {
            ui! {
                View (
                    width: Dimension::FULL,
                    padding: (0, 6),
                    shrink: 0
                ) on Tap {
                    flush_and_exit_editor(&bus, &editor, &suggest);
                    editor.begin_edit_block(block_id, &page_name, &raw_content);
                } {
                    Divider (color: tokens::HAIRLINE)
                }
            }
        }
    }
}

#[compose]
#[allow(clippy::too_many_arguments)]
fn interactive_rich_paragraph(
    spans: Vec<RichSpan>,
    font_size: u16,
    base_bold: bool,
    muted: bool,
    strikethrough: bool,
    approx_width_px: i32,
    block_id: i64,
    page_name: String,
    raw_content: String,
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let initial_h = estimate_rich_height(&spans, font_size, approx_width_px);
    let rich = RichParagraph::new(spans, font_size, base_bold, muted, strikethrough);
    let rich_hit = rich.clone();

    ui! {
        View (
            width: Dimension::FULL,
            height: initial_h,
            shrink: 0
        ) [rich] on Tap(|ev: event!(Tap)| {
            if let Some(RichAction::OpenPage(target)) = rich_hit.hit_test(ev.x, ev.y) {
                open_page(&bus, &nav, &editor, &suggest, target);
            } else {
                let caret_byte = rich_hit.caret_byte_at(ev.x, ev.y, &raw_content);
                flush_and_exit_editor(&bus, &editor, &suggest);
                editor.begin_edit_block_at(block_id, &page_name, &raw_content, caret_byte);
            }
        })
    }
}
