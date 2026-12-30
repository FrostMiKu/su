use std::ops::Range;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{Checkbox, ParagraphStyle};
use su_core::model::{Block, CoreCmd, MarkdownBlock, RichSpan};
use su_core::parser::toggle_task_checkbox;

use crate::bridge::{CoreBus, flush_and_exit_editor, open_page};
use crate::models::{ActiveEditor, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::rich_text::{
    LocatedMarkdownBlock, RichAction, RichParagraph, estimate_rich_height, locate_markdown_blocks,
};
use crate::views::styles::BODY_PARAGRAPH;
use crate::widgets::block_editor::single_line_block_height;
use crate::widgets::lucide::{Lucide, LucideIcon};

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
    let located_nodes = locate_markdown_blocks(block.markdown, &raw_content);
    if located_nodes.is_empty() {
        return ui! {
            View (
                width: Dimension::FULL,
                height: ${ Dimension::px(single_line_block_height(prefs.body_font_size())) },
                shrink: 0
            ) [HitTarget] on Tap {
                flush_and_exit_editor(&bus, &editor, &suggest);
                editor.begin_edit_block_at_start(block_id, &page_name, &raw_content);
            }
        };
    }
    ui! {
        Column (width: Dimension::FULL, gap: 4, shrink: 0) {
            walk located_nodes with node {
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
    located: LocatedMarkdownBlock,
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
    let source_range = located.source_range;
    let children = located.children;
    match located.block {
        MarkdownBlock::Heading { level, spans } => {
            let font_size_delta: u16 = match level {
                1 => 6,
                2 => 4,
                _ => 2,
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
                        font_size_delta,
                        true,
                        false,
                        false,
                        approx_width_px,
                        source_range,
                        block_id,
                        page_name,
                        raw_content,
                        bus,
                        editor,
                        suggest,
                        prefs,
                        nav,
                    )
                }
            }
        }
        MarkdownBlock::Paragraph { spans } => {
            ui! {
                interactive_rich_paragraph(
                    spans,
                    0,
                    false,
                    false,
                    false,
                    approx_width_px,
                    source_range,
                    block_id,
                    page_name,
                    raw_content,
                    bus,
                    editor,
                    suggest,
                    prefs,
                    nav,
                )
            }
        }
        MarkdownBlock::BlockQuote { .. } => {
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
                        walk children with inner {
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
                        height: ${ (i32::from(prefs.body_font_size()) * 4 / 3).max(16) },
                        justify: JustifyContent::Center,
                        align: AlignItems::Center,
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
                            0,
                            false,
                            false,
                            false,
                            inner_w,
                            source_range,
                            block_id,
                            page_name,
                            raw_content,
                            bus,
                            editor,
                            suggest,
                            prefs,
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
                            font_size: ${ prefs.body_font_size().saturating_sub(2).max(11) },
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                    View (grow: 1.0, shrink: 1) {
                        interactive_rich_paragraph(
                            spans,
                            0,
                            false,
                            false,
                            false,
                            inner_w,
                            source_range,
                            block_id,
                            page_name,
                            raw_content,
                            bus,
                            editor,
                            suggest,
                            prefs,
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
                            top: Dimension::px(1),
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
                                    save_seq: None,
                                });
                            }
                        } {
                            if checked {
                                View (frame: 11, shrink: 0) [
                                    LucideIcon::new(Lucide::Check, ColorToken::OnPrimary).with_stroke(2.4)
                                ]
                            }
                        }
                    }
                    View (grow: 1.0, shrink: 1) {
                        interactive_rich_paragraph(
                            spans,
                            0,
                            false,
                            checked,
                            checked,
                            inner_w,
                            source_range,
                            block_id,
                            page_name,
                            raw_content,
                            bus,
                            editor,
                            suggest,
                            prefs,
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
                        font_size: ${ prefs.body_font_size().saturating_sub(2).max(12) },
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
    font_size_delta: u16,
    base_bold: bool,
    muted: bool,
    strikethrough: bool,
    approx_width_px: i32,
    source_range: Range<usize>,
    block_id: i64,
    page_name: String,
    raw_content: String,
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let initial_size = prefs.body_font_size().saturating_add(font_size_delta);
    let initial_h = estimate_rich_height(&spans, initial_size, approx_width_px);
    let rich = RichParagraph::new(spans, initial_size, base_bold, muted, strikethrough);
    let rich_hit = rich.clone();

    ui! {
        View (
            width: Dimension::FULL,
            height: initial_h,
            font_size: ${ prefs.body_font_size().saturating_add(font_size_delta) },
            shrink: 0
        ) [rich] on Tap(|ev: event!(Tap)| {
            if let Some(RichAction::OpenPage(target)) = rich_hit.hit_test(ev.x, ev.y) {
                open_page(&bus, &nav, &editor, &suggest, target);
            } else {
                let caret_byte =
                    rich_hit.caret_byte_at_range(ev.x, ev.y, &raw_content, source_range.clone());
                flush_and_exit_editor(&bus, &editor, &suggest);
                editor.begin_edit_block_at(block_id, &page_name, &raw_content, caret_byte);
            }
        })
    }
}
