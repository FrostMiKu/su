mod panels;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Scrollbar, TextOverflow};
use su_core::model::{CoreCmd, PageViewData};

use crate::bridge::{CoreBus, navigate_back, open_page};
use crate::fonts::{FontHost, FontRole};
use crate::models::{
    ActiveEditor, AppState, AppStateRef, LinkSuggest, Route, UiPrefs, page_leaf_heading,
    page_parent_breadcrumbs, relative_subpage_label,
};
use crate::theme::tokens;
use crate::views::page::panels::{
    active_page_unlinked_mentions, page_aliases_panel, page_refactor_panel, parse_aliases_csv,
    subpage_creator_panel, unlinked_mentions_panel,
};
use crate::views::styles::{
    BODY_PARAGRAPH, GHOST_BTN, HEADING_LABEL, PANEL_CARD, PRIMARY_BTN, SECTION_LABEL, SUBTLE_BTN,
};
use crate::widgets::block_editor::{
    block_row, trailing_node, trailing_node_slot,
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
    let crumbs_vis_req = requested_name.clone();
    let crumbs_req = requested_name.clone();
    let title_req = requested_name.clone();
    let count_req = requested_name.clone();
    let pin_tap_req = requested_name.clone();
    let pin_icon_req = requested_name.clone();
    let pin_text_req = requested_name.clone();
    let subpage_btn_req = requested_name.clone();
    let subpage_panel_req = requested_name.clone();
    let manage_btn_req = requested_name.clone();
    let settings_req = requested_name.clone();
    let blocks_req = requested_name.clone();
    let ghost_req = requested_name.clone();
    let children_vis_req = requested_name.clone();
    let children_count_req = requested_name.clone();
    let children_req = requested_name.clone();
    let ref_div_req = requested_name.clone();
    let bl_vis_req = requested_name.clone();
    let bl_count_req = requested_name.clone();
    let bl_list_req = requested_name.clone();
    let mention_req = requested_name.clone();
    let mention_panel_req = requested_name.clone();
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
                            if ${
                                let name = active_page_for(&state, &crumbs_vis_req)
                                    .map(|d| d.page.name)
                                    .unwrap_or_else(|| crumbs_vis_req.clone());
                                !page_parent_breadcrumbs(&name).is_empty()
                            } {
                                Row (gap: 2, align: AlignItems::Center, wrap: FlexWrap::Wrap) [PointerFocus::Preserve] {
                                    walk ${
                                        let name = active_page_for(&state, &crumbs_req)
                                            .map(|d| d.page.name)
                                            .unwrap_or_else(|| crumbs_req.clone());
                                        page_parent_breadcrumbs(&name)
                                    } with crumb by crumb.1.clone() {
                                        Row (gap: 2, align: AlignItems::Center, shrink: 0) {
                                            Button (
                                                height: 22,
                                                padding: (5, 1),
                                                border_radius: 5,
                                                size: ButtonSize::Custom,
                                                normal_color: tokens::CANVAS,
                                                pressed_color: tokens::NAV_ACTIVE
                                            ) on Tap {
                                                open_page(&bus, &nav, &editor, &suggest, crumb.1.clone());
                                            } {
                                                Text (
                                                    crumb.0.clone(),
                                                    font_size: 12,
                                                    text_color: ColorToken::Primary,
                                                    paragraph: ParagraphStyle::label_start()
                                                )
                                            }
                                            Text (
                                                "/",
                                                font_size: 12,
                                                text_color: tokens::TEXT_FAINT,
                                                paragraph: ParagraphStyle::label_start()
                                            )
                                        }
                                    }
                                }
                            }
                            Text (
                                text: ${
                                    active_page_for(&state, &title_req)
                                        .map(|d| page_leaf_heading(&d.page.name, d.page.journal_day))
                                        .unwrap_or_else(|| page_leaf_heading(&title_req, None))
                                },
                                font_stack: prefs.heading_font_family().stack(FontRole::Heading),
                                font_size: 24,
                                text_color: ColorToken::OnSurface,
                                paragraph: HEADING_LABEL
                            ) [FontHost(FontRole::Heading)]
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

                                if ${ active_page_for(&state, &subpage_btn_req).is_some() } {
                                    Button (
                                        style: GHOST_BTN,
                                        size: ButtonSize::Compact
                                    ) on Tap {
                                        state.toggle_subpage_creator();
                                    } {
                                        Row (gap: 4, align: AlignItems::Center) {
                                            View (frame: 12, shrink: 0) [
                                                LucideIcon::new(Lucide::Plus, ColorToken::OnSurfaceVariant)
                                            ]
                                            Text (
                                                "子页面",
                                                font_size: 12,
                                                text_color: ColorToken::OnSurfaceVariant,
                                                paragraph: ParagraphStyle::label_start()
                                            )
                                        }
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
                    // Inline Sub-page Creator
                    if ${ state.subpage_creator_open() && active_page_for(&state, &subpage_panel_req).is_some() } {
                        subpage_creator_panel(
                            bus.clone(),
                            state.clone(),
                            editor.clone(),
                            suggest.clone(),
                            nav.clone(),
                        )
                    }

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
                    }

                    // Sub-path pages (e.g. 项目/产品发布 under 项目)
                    if ${ active_page_for(&state, &children_vis_req).is_some_and(|d| !d.child_pages.is_empty()) } {
                        Column (style: PANEL_CARD, gap: 10) {
                            Row (
                                width: Dimension::FULL,
                                justify: JustifyContent::SpaceBetween,
                                align: AlignItems::Center
                            ) [PointerFocus::Preserve] {
                                Text (
                                    text: ${
                                        let count = active_page_for(&state, &children_count_req)
                                            .map(|d| d.child_pages.len())
                                            .unwrap_or(0);
                                        format!("子层级页面 · {count}")
                                    },
                                    style: SECTION_LABEL
                                )
                                Button (
                                    style: GHOST_BTN,
                                    height: 24,
                                    padding: (7, 2),
                                    size: ButtonSize::Compact
                                ) on Tap {
                                    state.toggle_subpage_creator();
                                } {
                                    Row (gap: 4, align: AlignItems::Center) {
                                        View (frame: 11, shrink: 0) [
                                            LucideIcon::new(Lucide::Plus, ColorToken::OnSurfaceVariant)
                                        ]
                                        Text (
                                            "新建",
                                            font_size: 11,
                                            text_color: ColorToken::OnSurfaceVariant,
                                            paragraph: ParagraphStyle::label_start()
                                        )
                                    }
                                }
                            }
                            Column (width: Dimension::FULL, gap: 6, shrink: 0) {
                                walk ${
                                    active_page_for(&state, &children_req)
                                        .map(|d| {
                                            let parent = d.page.name;
                                            d.child_pages
                                                .into_iter()
                                                .map(|c| (parent.clone(), c))
                                                .collect::<Vec<_>>()
                                        })
                                        .unwrap_or_default()
                                } with pair by pair.1.name.clone() {
                                    child_page_row(
                                        pair.0,
                                        pair.1,
                                        bus.clone(),
                                        editor.clone(),
                                        suggest.clone(),
                                        nav.clone(),
                                    )
                                }
                            }
                        }
                    }

                    // Subtle hairline separator above Logseq-style borderless references
                    if ${
                        active_page_for(&state, &ref_div_req)
                            .is_some_and(|d| !d.backlinks.is_empty())
                            || active_page_unlinked_mentions(&state, &ref_div_req).is_some()
                    } {
                        Divider (color: tokens::HAIRLINE)
                    }

                    // Backlinks (Linked References) — borderless Logseq-style collapsible section
                    if ${ active_page_for(&state, &bl_vis_req).is_some_and(|d| !d.backlinks.is_empty()) } {
                        Column (width: Dimension::FULL, gap: 10, shrink: 0) {
                            Row (width: Dimension::FULL, align: AlignItems::Center) {
                                Button (
                                    padding: (4, 3),
                                    border_radius: 6,
                                    size: ButtonSize::Custom,
                                    normal_color: tokens::CANVAS,
                                    pressed_color: tokens::NAV_ACTIVE
                                ) [PointerFocus::Preserve] on Tap {
                                    state.toggle_backlinks();
                                } {
                                    Row (gap: 6, align: AlignItems::Center) {
                                        if ${ state.backlinks_open() } {
                                            View (frame: 13, shrink: 0) [
                                                LucideIcon::new(Lucide::ChevronDown, tokens::TEXT_FAINT)
                                            ]
                                        } else {
                                            View (frame: 13, shrink: 0) [
                                                LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)
                                            ]
                                        }
                                        Text (
                                            text: ${
                                                let count = active_page_for(&state, &bl_count_req)
                                                    .map(|d| d.backlinks.len())
                                                    .unwrap_or(0);
                                                format!("反向链接 · {count}")
                                            },
                                            font_size: 13,
                                            text_color: tokens::TEXT_FAINT,
                                            paragraph: ParagraphStyle::label_start()
                                        )
                                    }
                                }
                            }

                            if ${ state.backlinks_open() } {
                                Column (
                                    width: Dimension::FULL,
                                    padding: Padding {
                                        top: Dimension::px(2),
                                        right: Dimension::px(0),
                                        bottom: Dimension::px(2),
                                        left: Dimension::px(4),
                                    },
                                    gap: 16,
                                    shrink: 0
                                ) {
                                    walk ${
                                        active_page_for(&state, &bl_list_req)
                                            .map(|d| group_backlinks_by_page(d.backlinks))
                                            .unwrap_or_default()
                                    } with group by (
                                        group.0.clone(),
                                        group
                                            .1
                                            .iter()
                                            .map(|b| {
                                                if editor.editing_block_id() == Some(b.id) {
                                                    (b.id, 0, String::new())
                                                } else {
                                                    (b.id, b.updated_at, b.content.clone())
                                                }
                                            })
                                            .collect::<Vec<_>>()
                                    ) {
                                        backlink_page_group(
                                            group.0,
                                            group.1,
                                            bus.clone(),
                                            state.clone(),
                                            editor.clone(),
                                            suggest.clone(),
                                            prefs.clone(),
                                            nav.clone(),
                                        )
                                    }
                                }
                            }
                        }
                    }

                    // Unlinked Mentions — hidden when empty, collapsed by default when present
                    if ${ active_page_unlinked_mentions(&state, &mention_req).is_some() } {
                        unlinked_mentions_panel(
                            bus.clone(),
                            state.clone(),
                            editor.clone(),
                            suggest.clone(),
                            nav.clone(),
                            mention_panel_req.clone(),
                        )
                    }
                    }
                }

                View (width: Dimension::FULL, height: 64, shrink: 0)
            }
        }
    }
}

fn group_backlinks_by_page(
    backlinks: Vec<su_core::model::Block>,
) -> Vec<(String, Vec<su_core::model::Block>)> {
    let mut groups: Vec<(String, Vec<su_core::model::Block>)> = Vec::new();
    for blk in backlinks {
        if let Some((_, list)) = groups.iter_mut().find(|(name, _)| *name == blk.page_name) {
            list.push(blk);
        } else {
            let name = blk.page_name.clone();
            groups.push((name, vec![blk]));
        }
    }
    groups
}

#[compose]
#[allow(clippy::too_many_arguments)]
fn backlink_page_group(
    source_page: String,
    blocks: Vec<su_core::model::Block>,
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let source_page_tap = source_page.clone();
    ui! {
        Column (width: Dimension::FULL, gap: 6, shrink: 0) {
            Row (width: Dimension::FULL, align: AlignItems::Center) {
                Button (
                    padding: (2, 2),
                    border_radius: 5,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::NAV_ACTIVE
                ) [PointerFocus::Preserve] on Tap {
                    open_page(&bus, &nav, &editor, &suggest, source_page_tap.clone());
                } {
                    Text (
                        source_page,
                        font_size: ${ prefs.body_font_size().saturating_add(2) },
                        text_color: tokens::LINK_FG,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
            }

            View (
                width: Dimension::FULL,
                padding: Padding {
                    top: Dimension::px(0),
                    right: Dimension::px(0),
                    bottom: Dimension::px(2),
                    left: Dimension::px(20),
                },
                shrink: 0
            ) {
                View (
                    position: Position::Absolute,
                    left: 6,
                    top: 2,
                    width: 2,
                    height: Dimension::FULL,
                    border_radius: 1,
                    bg_color: tokens::HAIRLINE
                )
                Column (width: Dimension::FULL, gap: 8, shrink: 0) {
                    walk blocks with bl {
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

#[compose]
fn child_page_row(
    parent_name: String,
    child: su_core::model::Page,
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let target_name = child.name.clone();
    let label = relative_subpage_label(&parent_name, &child.name).to_string();
    let meta_label = format!("{} 块 · {} 反链", child.block_count, child.backlink_count);
    let icon = if child.pinned {
        Lucide::Star
    } else {
        Lucide::FileText
    };
    let icon_color = if child.pinned {
        ThemedColor::from(ColorToken::Tertiary)
    } else {
        ThemedColor::from(tokens::TEXT_FAINT)
    };

    ui! {
        Button (
            width: Dimension::FULL,
            height: 34,
            padding: (10, 4),
            justify: JustifyContent::SpaceBetween,
            align: AlignItems::Center,
            border: (tokens::HAIRLINE, 1),
            border_radius: 7,
            size: ButtonSize::Custom,
            normal_color: tokens::CANVAS,
            pressed_color: tokens::NAV_ACTIVE
        ) on Tap {
            open_page(&bus, &nav, &editor, &suggest, target_name.clone());
        } {
            Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center) {
                Row (width: Dimension::Auto, grow: 1, gap: 7, align: AlignItems::Center) {
                    View (frame: 13, shrink: 0) [
                        LucideIcon::new(icon, icon_color)
                    ]
                    Text (
                        label,
                        width: Dimension::Auto,
                        grow: 1,
                        font_size: 13,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                            .with_overflow(TextOverflow::Ellipsis)
                    )
                }
                Text (
                    meta_label,
                    font: FontToken::Mono,
                    font_size: 11,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_end()
                )
            }
        }
    }
}
