mod panels;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Scrollbar};
use su_core::model::{CoreCmd, format_journal_day, format_page_heading};

use crate::bridge::{CoreBus, open_page};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::journal::{block_card, ghost_append_line};
use crate::views::page::panels::{
    page_aliases_panel, page_refactor_panel, parse_aliases_csv, unlinked_mentions_panel,
};
use crate::views::styles::{GHOST_BTN, HASHTAG_PILL, PANEL_CARD, SECTION_LABEL, SUBTLE_BTN};

/// Unified Notion-style Page View for both standalone topic pages and calendar date pages.
#[compose]
pub fn page_detail_view(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    requested_name: String,
) -> Entity {
    let title_fallback = requested_name.clone();
    let ghost_fallback = requested_name.clone();
    ui! {
        Scroll (
            grow: 1.0,
            width: Dimension::FULL,
            align: AlignItems::Center,
            padding: (32, 16),
            bg_color: tokens::CANVAS
        ) [Scrollbar::vertical()] {
            Column (width: Dimension::FULL, max_width: 720, gap: 20, shrink: 0) {
                // Unified Page Header
                Column (width: Dimension::FULL, gap: 8, shrink: 0) {
                    Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, align: AlignItems::Center) {
                        Column (gap: 2, shrink: 1) {
                            Text (
                                text: ${
                                    state
                                        .active_page()
                                        .map(|d| format_page_heading(&d.page.name, d.page.journal_day))
                                        .unwrap_or_else(|| title_fallback.clone())
                                },
                                font_size: 24,
                                text_color: ColorToken::OnSurface,
                                paragraph: ParagraphStyle::label_start()
                            )
                            Text (
                                text: ${
                                    state
                                        .active_page()
                                        .map(|d| {
                                            format!(
                                                "{} 条正文  ·  {} 条反向链接",
                                                d.blocks.len(),
                                                d.backlinks.len()
                                            )
                                        })
                                        .unwrap_or_default()
                                },
                                font_size: 12,
                                text_color: tokens::TEXT_FAINT,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }

                        Row (gap: 6, align: AlignItems::Center) [PointerFocus::Preserve] {
                            Button (
                                text: ${
                                    if state.active_page().is_some_and(|d| d.page.pinned) {
                                        "★ 已置顶"
                                    } else {
                                        "☆ 置顶"
                                    }
                                },
                                style: SUBTLE_BTN,
                                size: ButtonSize::Compact
                            ) on Tap {
                                if let Some(view) = state.active_page() {
                                    if view.page.id > 0 {
                                        let aliases = parse_aliases_csv(
                                            &state.page_aliases_doc().read(|s| s.to_string()),
                                        );
                                        bus.send(CoreCmd::UpdatePageMeta {
                                            page_id: view.page.id,
                                            pinned: !view.page.pinned,
                                            aliases,
                                        });
                                    } else {
                                        bus.send(CoreCmd::CreatePage {
                                            page_name: view.page.name,
                                        });
                                    }
                                }
                            }

                            if ${ state.active_page().is_some_and(|d| d.page.id > 0) } {
                                Button (
                                    text: ${
                                        if state.page_settings_open() {
                                            "收起管理"
                                        } else {
                                            "页面管理"
                                        }
                                    },
                                    style: GHOST_BTN,
                                    size: ButtonSize::Compact
                                ) on Tap {
                                    state.toggle_page_settings();
                                }
                            }
                        }
                    }
                    Divider (color: tokens::HAIRLINE)
                }

                // Collapsible Page Management (Aliases + Global Rename / Merge / Delete Links)
                if ${ state.page_settings_open() && state.active_page().is_some_and(|d| d.page.id > 0) } {
                    Column (width: Dimension::FULL, gap: 12, shrink: 0) {
                        page_aliases_panel(bus.clone(), state.clone())
                        page_refactor_panel(bus.clone(), state.clone(), editor.clone(), suggest.clone())
                    }
                }

                // Continuous Notion-style own blocks + ghost writer line
                Column (width: Dimension::FULL, gap: 6, shrink: 0) {
                    walk ${
                        state
                            .active_page()
                            .map(|d| d.blocks)
                            .unwrap_or_default()
                    } with blk by (blk.id, if editor.editing_block_id() == Some(blk.id) { 0 } else { blk.updated_at }) {
                        block_card(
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

                    ghost_append_line(
                        bus.clone(),
                        editor.clone(),
                        suggest.clone(),
                        state
                            .active_page()
                            .map(|d| d.page.name)
                            .unwrap_or_else(|| ghost_fallback.clone()),
                        state
                            .active_page()
                            .and_then(|d| d.blocks.last().map(|b| b.id)),
                        "点击此处继续写作…  输入 [[ 链接页面，输入 # 添加标签",
                    )
                }

                // Sub-path pages (e.g. 工作/架构 under 工作)
                if ${ state.active_page().is_some_and(|d| !d.child_pages.is_empty()) } {
                    Column (style: PANEL_CARD, gap: 8) {
                        Text ("子层级页面", style: SECTION_LABEL)
                        Row (width: Dimension::FULL, wrap: FlexWrap::Wrap, gap: 6) {
                            walk ${
                                state
                                    .active_page()
                                    .map(|d| d.child_pages)
                                    .unwrap_or_default()
                            } with child {
                                Button (
                                    text: format!("#{} ({})", child.name, child.backlink_count),
                                    style: HASHTAG_PILL,
                                    size: ButtonSize::Compact
                                ) on Tap {
                                    open_page(&bus, &nav, &editor, &suggest, child.name.clone());
                                }
                            }
                        }
                    }
                }

                // Backlinks (Linked References)
                Column (width: Dimension::FULL, gap: 10, shrink: 0) {
                    Text (
                        text: ${
                            let count = state.active_page().map(|d| d.backlinks.len()).unwrap_or(0);
                            format!("反向链接 · {count}")
                        },
                        style: SECTION_LABEL
                    )
                    if ${ state.active_page().is_none_or(|d| d.backlinks.is_empty()) } {
                        View (style: PANEL_CARD) {
                            Text (
                                "暂无其他页面链接到此页面。",
                                font_size: 13,
                                text_color: tokens::TEXT_FAINT,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                    } else {
                        Column (
                            width: Dimension::FULL,
                            padding: (14, 12),
                            gap: 12,
                            bg_color: tokens::CARD_BG,
                            border: (tokens::HAIRLINE, 1),
                            border_radius: 10,
                            shrink: 0
                        ) {
                            walk ${
                                state
                                    .active_page()
                                    .map(|d| d.backlinks)
                                    .unwrap_or_default()
                            } with bl {
                                block_card(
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

                // Backlink Activity Heatmap
                if ${ state.active_page().is_some_and(|d| !d.heatmap.is_empty()) } {
                    Column (style: PANEL_CARD, gap: 8) {
                        Text ("引用日期分布", style: SECTION_LABEL)
                        Row (width: Dimension::FULL, wrap: FlexWrap::Wrap, gap: 6) {
                            walk ${
                                state
                                    .active_page()
                                    .map(|d| d.heatmap)
                                    .unwrap_or_default()
                            } with cell {
                                Button (
                                    text: format!("{} · {}", format_journal_day(cell.journal_day), cell.count),
                                    height: 24,
                                    padding: (8, 2),
                                    border_radius: 5,
                                    font_size: 11,
                                    size: ButtonSize::Compact,
                                    normal_color: if cell.count >= 3 {
                                        ColorToken::Primary
                                    } else if cell.count == 2 {
                                        tokens::TAG_BG
                                    } else {
                                        tokens::LINK_BG
                                    },
                                    text_color: if cell.count >= 3 {
                                        ColorToken::OnPrimary
                                    } else if cell.count == 2 {
                                        tokens::TAG_FG
                                    } else {
                                        tokens::LINK_FG
                                    }
                                ) on Tap {
                                    open_page(
                                        &bus,
                                        &nav,
                                        &editor,
                                        &suggest,
                                        format_journal_day(cell.journal_day),
                                    );
                                }
                            }
                        }
                    }
                }

                // Unlinked Mentions
                if ${ state.active_page().is_some_and(|d| !d.unlinked_mentions.is_empty()) } {
                    unlinked_mentions_panel(bus.clone(), state.clone())
                }

                View (width: Dimension::FULL, height: 64, shrink: 0)
            }
        }
    }
}
