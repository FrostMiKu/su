use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Scrollbar};
use su_core::model::{CoreCmd, format_page_heading, today_journal_day};

use crate::bridge::{CoreBus, open_page};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::styles::{BODY_PARAGRAPH, PANEL_CARD, PRIMARY_BTN, SECTION_LABEL, SUBTLE_BTN};
use crate::widgets::block_editor::{block_ghost_line, block_row};

/// Main infinite-scrolling Journal stream: every day is a continuous block-editor Page
/// keyed stably by `page_id` so clicking or editing one block never rebuilds sibling blocks.
#[compose]
pub fn journal_page(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let today = today_journal_day();

    ui! {
        Scroll (
            grow: 1,
            width: Dimension::FULL,
            align: AlignItems::Center,
            padding: (32, 16),
            bg_color: tokens::CANVAS
        ) [Scrollbar::vertical()] {
            Column (
                width: Dimension::FULL,
                max_width: 744,
                gap: 32,
                padding: (0, 8),
                shrink: 0
            ) {
                walk ${ state.journal_days().into_iter().map(|d| d.page.id).collect::<Vec<_>>() } with page_id by page_id {
                    journal_day_section(
                        page_id,
                        today,
                        bus.clone(),
                        state.clone(),
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                    )
                }

                if ${ state.total_journal_blocks() == 0 } {
                    Column (
                        style: PANEL_CARD,
                        padding: (28, 36),
                        gap: 12,
                        align: AlignItems::Center
                    ) {
                        Text (
                            "此刻便是起点",
                            font_size: 18,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label()
                        )
                        Text (
                            "点击上方任意位置直接写作。使用 [[页面名]] 连接人物、主题或未来日期（如 [[2026-12-31]]），所有反向链接会自动汇总。",
                            font_size: 14,
                            text_color: ColorToken::OnSurfaceVariant,
                            paragraph: BODY_PARAGRAPH
                        )
                        Button (text: "载入示例笔记体验完整功能", style: PRIMARY_BTN) on Tap {
                            bus.send(CoreCmd::SeedDemoData);
                        }
                    }
                }

                if ${ state.has_more_older() } {
                    Row (width: Dimension::FULL, justify: JustifyContent::Center, padding: (0, 12)) {
                        Button (text: "加载更早的日期", style: SUBTLE_BTN) on Tap {
                            if let Some(day) = state.oldest_journal_day() {
                                bus.send(CoreCmd::LoadMoreOlderDays {
                                    before_day: day,
                                    limit_days: 14,
                                });
                            }
                        }
                    }
                }

                View (width: Dimension::FULL, height: 64, shrink: 0)
            }
        }
    }
}

#[compose]
#[allow(clippy::too_many_arguments)]
fn journal_day_section(
    page_id: i64,
    today: i32,
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let meta = state.journal_day_meta(page_id);
    let (page_name, journal_day) = meta
        .as_ref()
        .map(|(n, d, _, _)| (n.clone(), *d))
        .unwrap_or_default();
    let is_today = journal_day == Some(today);
    let heading = format_page_heading(&page_name, journal_day);
    let ghost_page_name = page_name.clone();

    ui! {
        Column (width: Dimension::FULL, gap: 10, shrink: 0) {
            // Daily Page Header (aligned to prose column past the 28px block grip gutter)
            Column (
                width: Dimension::FULL,
                padding: Padding {
                    top: Dimension::px(0),
                    right: Dimension::px(0),
                    bottom: Dimension::px(0),
                    left: Dimension::px(28),
                },
                gap: 6,
                shrink: 0
            ) {
                Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, align: AlignItems::Center) {
                    Button (
                        text: heading,
                        padding: (0, 2),
                        justify: JustifyContent::FlexStart,
                        font_size: if is_today { 24 } else { 20 },
                        size: ButtonSize::Custom,
                        normal_color: tokens::CANVAS,
                        pressed_color: tokens::CARD_BG,
                        text_color: ColorToken::OnSurface
                    ) on Tap {
                        open_page(&bus, &nav, &editor, &suggest, page_name.clone());
                    }
                    if is_today {
                        View (
                            padding: (9, 3),
                            bg_color: tokens::LINK_BG,
                            border_radius: 10
                        ) {
                            Text (
                                "今天",
                                font_size: 11,
                                text_color: tokens::LINK_FG,
                                paragraph: ParagraphStyle::label()
                            )
                        }
                    }
                }
                Divider (color: tokens::HAIRLINE)
            }

            // Continuous block-editor flow: each block is independently keyed so editing one
            // block never recreates or jitters any sibling block.
            Column (width: Dimension::FULL, gap: 6, shrink: 0) {
                walk ${
                    state
                        .journal_days()
                        .into_iter()
                        .find(|d| d.page.id == page_id)
                        .map(|d| d.blocks)
                        .unwrap_or_default()
                } with blk by (blk.id, if editor.editing_block_id() == Some(blk.id) { 0 } else { blk.updated_at }) {
                    block_row(
                        bus.clone(),
                        state.clone(),
                        blk,
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                        false,
                    )
                }

                block_ghost_line(
                    bus.clone(),
                    editor.clone(),
                    suggest.clone(),
                    ghost_page_name,
                    state
                        .journal_days()
                        .into_iter()
                        .find(|d| d.page.id == page_id)
                        .and_then(|d| d.blocks.last().map(|b| b.id)),
                    if is_today {
                        "点击此处继续写作…  输入 [[ 链接页面，输入 # 添加标签"
                    } else {
                        "点击此处补充内容…"
                    },
                )
            }

            // Incoming Backlinks referencing this date (aligned to prose column)
            if ${
                state
                    .journal_days()
                    .into_iter()
                    .find(|d| d.page.id == page_id)
                    .is_some_and(|d| !d.backlinks.is_empty())
            } {
                View (
                    width: Dimension::FULL,
                    padding: Padding {
                        top: Dimension::px(4),
                        right: Dimension::px(0),
                        bottom: Dimension::px(0),
                        left: Dimension::px(28),
                    },
                    shrink: 0
                ) {
                    Column (
                        width: Dimension::FULL,
                        padding: (14, 12),
                        gap: 10,
                        bg_color: tokens::CARD_BG,
                        border: (tokens::HAIRLINE, 1),
                        border_radius: 10,
                        shrink: 0
                    ) {
                        Text (
                            text: ${
                                let count = state
                                    .journal_days()
                                    .into_iter()
                                    .find(|d| d.page.id == page_id)
                                    .map(|d| d.backlinks.len())
                                    .unwrap_or(0);
                                format!("反向链接 · {count}")
                            },
                            style: SECTION_LABEL
                        )
                        Column (width: Dimension::FULL, gap: 10, shrink: 0) {
                            walk ${
                                state
                                    .journal_days()
                                    .into_iter()
                                    .find(|d| d.page.id == page_id)
                                    .map(|d| d.backlinks)
                                    .unwrap_or_default()
                            } with bl by (bl.id, bl.updated_at) {
                                block_row(
                                    bus.clone(),
                                    state.clone(),
                                    bl,
                                    editor.clone(),
                                    suggest.clone(),
                                    prefs.clone(),
                                    nav.clone(),
                                    true,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}
