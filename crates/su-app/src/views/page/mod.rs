mod panels;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Scrollbar};
use su_core::model::{CoreCmd, PageViewData, format_page_heading};

use crate::bridge::{CoreBus, navigate_back, open_page};
use crate::models::{ActiveEditor, AppState, AppStateRef, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::page::panels::{
    page_aliases_panel, page_refactor_panel, parse_aliases_csv, unlinked_mentions_panel,
};
use crate::views::styles::{
    BODY_PARAGRAPH, GHOST_BTN, HASHTAG_PILL, PANEL_CARD, PRIMARY_BTN, SECTION_LABEL, SUBTLE_BTN,
};
use crate::widgets::block_editor::{
    block_row, trailing_hit_area, trailing_node, trailing_node_slot,
};
use crate::widgets::lucide::{Lucide, LucideIcon};

fn active_page_for(state: &AppStateRef, requested_name: &str) -> Option<PageViewData> {
    state
        .active_page()
        .filter(|d| state.view_matches_expected_page(d, requested_name))
}

fn is_missing_page(state: &AppStateRef, requested_name: &str) -> bool {
    state.missing_page_name().as_deref() == Some(requested_name.trim())
}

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
    let title_req = requested_name.clone();
    let count_req = requested_name.clone();
    let pin_tap_req = requested_name.clone();
    let pin_icon_req = requested_name.clone();
    let pin_text_req = requested_name.clone();
    let manage_btn_req = requested_name.clone();
    let settings_req = requested_name.clone();
    let blocks_req = requested_name.clone();
    let ghost_req = requested_name.clone();
    let hit_area_req = requested_name.clone();
    let children_vis_req = requested_name.clone();
    let children_req = requested_name.clone();
    let bl_count_req = requested_name.clone();
    let bl_empty_req = requested_name.clone();
    let bl_list_req = requested_name.clone();
    let mention_req = requested_name.clone();
    let missing_hdr_req = requested_name.clone();
    let missing_body_req = requested_name.clone();
    let missing_create_req = requested_name.clone();
    let missing_label_req = requested_name.clone();
    ui! {
        Scroll (
            grow: 1.0,
            width: Dimension::FULL,
            align: AlignItems::Center,
            padding: (36, 16),
            bg_color: tokens::CANVAS
        ) [Scrollbar::vertical()] {
            Column (
                width: Dimension::FULL,
                max_width: ${ Dimension::px(prefs.content_max_width()) },
                gap: 20,
                shrink: 0
            ) {
                // Unified Page Header
                Column (width: Dimension::FULL, gap: 8, shrink: 0) {
                    Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, align: AlignItems::Center) {
                        Column (gap: 2, shrink: 1) {
                            Text (
                                text: ${
                                    active_page_for(&state, &title_req)
                                        .map(|d| format_page_heading(&d.page.name, d.page.journal_day))
                                        .unwrap_or_else(|| title_req.clone())
                                },
                                font_size: 24,
                                text_color: ColorToken::OnSurface,
                                paragraph: ParagraphStyle::label_start()
                            )
                            Text (
                                text: ${
                                    active_page_for(&state, &count_req)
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

                        if ${ !is_missing_page(&state, &missing_hdr_req) } {
                            Row (gap: 6, align: AlignItems::Center) [PointerFocus::Preserve] {
                                Button (
                                    style: SUBTLE_BTN,
                                    size: ButtonSize::Compact
                                ) on Tap {
                                    if let Some(view) = active_page_for(&state, &pin_tap_req) {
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
                                } {
                                    Row (gap: 5, align: AlignItems::Center) {
                                        if ${ active_page_for(&state, &pin_icon_req).is_some_and(|d| d.page.pinned) } {
                                            View (frame: 13, shrink: 0) [
                                                LucideIcon::new(Lucide::Star, ColorToken::Tertiary)
                                            ]
                                        } else {
                                            View (frame: 13, shrink: 0) [
                                                LucideIcon::new(Lucide::Star, ColorToken::OnSurfaceVariant)
                                            ]
                                        }
                                        Text (
                                            text: ${
                                                if active_page_for(&state, &pin_text_req).is_some_and(|d| d.page.pinned) {
                                                    "已置顶"
                                                } else {
                                                    "置顶"
                                                }
                                            },
                                            font_size: 12,
                                            text_color: ColorToken::OnSurface,
                                            paragraph: ParagraphStyle::label_start()
                                        )
                                    }
                                }

                                if ${ active_page_for(&state, &manage_btn_req).is_some_and(|d| d.page.id > 0) } {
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
                    }
                    Divider (color: tokens::HAIRLINE)
                }

                if ${ is_missing_page(&state, &missing_body_req) } {
                    Column (style: PANEL_CARD, padding: (24, 20), gap: 12, shrink: 0) {
                        Text (
                            format!("页面「{}」当前为空白，可立即创建或返回上一页。", missing_label_req),
                            width: Dimension::FULL,
                            font_size: 14,
                            text_color: ColorToken::OnSurfaceVariant,
                            paragraph: BODY_PARAGRAPH
                        )
                        Row (gap: 8, align: AlignItems::Center) {
                            Button (text: "新建此页面", style: PRIMARY_BTN, size: ButtonSize::Compact) on Tap {
                                bus.send(CoreCmd::CreatePage {
                                    page_name: missing_create_req.clone(),
                                });
                            }
                            Button (text: "返回上一页", style: SUBTLE_BTN, size: ButtonSize::Compact) on Tap {
                                navigate_back(&bus, &state, &nav, &editor, &suggest, &prefs);
                            }
                        }
                    }
                } else {
                    Column (width: Dimension::FULL, gap: 20, shrink: 0) {
                        // Collapsible Page Management (Aliases + Global Rename / Merge / Delete Links)
                    if ${ state.page_settings_open() && active_page_for(&state, &settings_req).is_some_and(|d| d.page.id > 0) } {
                        Column (width: Dimension::FULL, gap: 12, shrink: 0) {
                            page_aliases_panel(bus.clone(), state.clone())
                            page_refactor_panel(bus.clone(), state.clone(), editor.clone(), suggest.clone())
                        }
                    }

                    // Continuous Notion-style own blocks + ghost writer line
                    Column (width: Dimension::FULL, gap: 6, shrink: 0) {
                        walk ${
                            active_page_for(&state, &blocks_req)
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

                        walk ${
                            active_page_for(&state, &ghost_req)
                                .and_then(|d| {
                                    trailing_node_slot(&d.blocks, &editor)
                                        .map(|slot| (d.page.name, slot))
                                })
                                .into_iter()
                                .collect::<Vec<_>>()
                        } with item by item.clone() {
                            trailing_node(
                                bus.clone(),
                                state.clone(),
                                editor.clone(),
                                suggest.clone(),
                                prefs.clone(),
                                item.0,
                                item.1,
                            )
                        }

                        walk ${
                            active_page_for(&state, &hit_area_req)
                                .map(|d| d.page.name)
                                .into_iter()
                                .collect::<Vec<_>>()
                        } with pname by pname.clone() {
                            trailing_hit_area(
                                bus.clone(),
                                state.clone(),
                                editor.clone(),
                                suggest.clone(),
                                pname,
                                72,
                            )
                        }
                    }

                    // Sub-path pages (e.g. 工作/架构 under 工作)
                    if ${ active_page_for(&state, &children_vis_req).is_some_and(|d| !d.child_pages.is_empty()) } {
                        Column (style: PANEL_CARD, gap: 8) {
                            Text ("子层级页面", style: SECTION_LABEL)
                            Row (width: Dimension::FULL, wrap: FlexWrap::Wrap, gap: 6) {
                                walk ${
                                    active_page_for(&state, &children_req)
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
                                let count = active_page_for(&state, &bl_count_req)
                                    .map(|d| d.backlinks.len())
                                    .unwrap_or(0);
                                format!("反向链接 · {count}")
                            },
                            style: SECTION_LABEL
                        )
                        if ${ active_page_for(&state, &bl_empty_req).is_none_or(|d| d.backlinks.is_empty()) } {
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
                                    active_page_for(&state, &bl_list_req)
                                        .map(|d| d.backlinks)
                                        .unwrap_or_default()
                                } with bl {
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

                    // Unlinked Mentions
                    if ${ active_page_for(&state, &mention_req).is_some_and(|d| !d.unlinked_mentions.is_empty()) } {
                        unlinked_mentions_panel(bus.clone(), state.clone())
                    }
                    }
                }

                View (width: Dimension::FULL, height: 64, shrink: 0)
            }
        }
    }
}
