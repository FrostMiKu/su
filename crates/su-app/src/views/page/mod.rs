mod backlinks;
mod management;
mod mentions;
pub(crate) mod outline;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Scrollbar, TextOverflow};
use outline::{PageOutline, heading_rail};
use std::{cell::Cell, rc::Rc};
use su_core::model::{CoreCmd, PageViewData};

use crate::bridge::{CoreBus, navigate_back, open_page};
use crate::fonts::{FontHost, FontRole};
use crate::models::DocumentKey;
use crate::models::{
    ActiveEditor, AppState, AppStateRef, EditorSuggestion, Route, UiPrefs, page_leaf_heading,
};
use crate::theme::tokens;
use crate::views::page::backlinks::backlinks_section;
pub use crate::views::page::management::{page_management_modal, subpage_creator_modal};
use crate::views::page::mentions::{active_page_unlinked_mentions, unlinked_mentions_panel};
use crate::views::styles::{
    BODY_PARAGRAPH, GHOST_BTN, HEADING_LABEL, PANEL_CARD, PRIMARY_BTN, SECTION_LABEL, SUBTLE_BTN,
};
use crate::widgets::block_editor::page_editor;
use crate::widgets::lucide::{Lucide, LucideIcon};
use su_core::parser::page_source;

const TOP_INSET: i32 = 16;
const TITLE_SIZE: i32 = 24;

pub(super) fn page_icon(state: &AppStateRef, name: &str, is_journal_day: bool) -> Lucide {
    if is_journal_day {
        Lucide::Calendar
    } else if state.parent_page_names().contains(name) {
        Lucide::Files
    } else {
        Lucide::FileText
    }
}

/// Fade in the compact title as the heading's baseline passes behind the toolbar.
pub(crate) fn title_opacity(scrolled: Fixed) -> u8 {
    let baseline = TOP_INSET as f32 + (TITLE_SIZE as f32 * 0.8);
    let progress = (scrolled.to_f32() - baseline) / (TITLE_SIZE as f32 * 0.7);
    (progress.clamp(0., 1.) * 255.).round() as u8
}

pub(super) fn active_page_for(state: &AppStateRef, requested_name: &str) -> Option<PageViewData> {
    state
        .active_page()
        .filter(|d| state.view_matches_expected_page(d, requested_name))
}

fn is_missing_page(state: &AppStateRef, requested_name: &str) -> bool {
    state.missing_page_name().as_deref() == Some(requested_name.trim())
}

/// The page owns the connection between its main editor and its scroll view.
/// Backlink editors and journal entries stay independent.
struct PageBody {
    name: String,
    editor: Rc<Cell<Option<Entity>>>,
}

/// Unified Notion-style Page View for both standalone topic pages and calendar date pages.
#[compose]
pub fn page_detail_view(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    requested_name: String,
) -> Entity {
    let body = PageBody {
        name: requested_name,
        editor: Rc::default(),
    };
    let outline = PageOutline::new(body.editor.clone());
    ui! {
        View (style: StylePreset::FILL) {
            Scroll (
                grow: 1.0,
                width: Dimension::FULL,
                align: AlignItems::Center,
                padding: outline.content_padding(),
                bg_color: tokens::CANVAS
            ) [Scrollbar::vertical(), crate::views::toolbar::DocumentScroll(nav.len()), outline.clone()] {
                page_content(bus, state, editor, suggest, prefs, nav, body)
            }
            heading_rail(outline)
        }
    }
}

#[compose]
fn page_content(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    body: PageBody,
) -> Entity {
    let requested_name = body.name;
    let title_req = requested_name.clone();
    let blocks_req = requested_name.clone();

    let children_vis_req = requested_name.clone();
    let children_count_req = requested_name.clone();
    let children_req = requested_name.clone();
    let ref_div_req = requested_name.clone();
    let bl_vis_req = requested_name.clone();
    let bl_section_req = requested_name.clone();
    let mention_req = requested_name.clone();
    let mention_panel_req = requested_name.clone();
    let missing_body_req = requested_name.clone();
    let missing_create_req = requested_name.clone();
    let missing_label_req = requested_name.clone();
    ui! {
        Column (
            width: Dimension::FULL,
            max_width: ${ Dimension::px(prefs.content_max_width()) },
            gap: 20,
            shrink: 0
        ) {
            // Unified Page Header
            Column (width: Dimension::FULL, gap: 8, shrink: 0) {
                Text (
                    text: ${
                        active_page_for(&state, &title_req)
                            .map(|d| page_leaf_heading(&d.page.name, d.page.journal_day))
                            .unwrap_or_else(|| page_leaf_heading(&title_req, None))
                    },
                    font_stack: prefs.heading_font_family().stack(FontRole::Heading),
                    font_size: TITLE_SIZE,
                    text_color: ColorToken::OnSurface,
                    paragraph: HEADING_LABEL
                ) [FontHost(FontRole::Heading)]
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
                    walk ${ active_page_for(&state, &blocks_req).into_iter().collect::<Vec<_>>() } with data by data.page.name.clone() {
                        body_editor(
                            bus.clone(), editor.clone(), suggest.clone(), prefs.clone(), nav.clone(),
                            data, body.editor.clone(),
                        )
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
                                        format!("子页面 · {count}")
                                    },
                                    style: SECTION_LABEL
                                )
                                Button (
                                    style: GHOST_BTN,
                                    height: 24,
                                    padding: (7, 2),
                                    size: ButtonSize::Compact
                                ) on Tap {
                                    state.open_subpage_creator();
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
                                        .map(|d| d.child_pages)
                                        .unwrap_or_default()
                                } with child by (child.name.clone(), child.pinned, child.backlink_count) {
                                    child_page_row(
                                        child,
                                        bus.clone(),
                                        state.clone(),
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
                            .is_some_and(|d| d.has_backlink_section())
                            || active_page_unlinked_mentions(&state, &ref_div_req).is_some()
                    } {
                        Divider (color: tokens::HAIRLINE)
                    }

                    // Backlinks (Linked References) — borderless Logseq-style collapsible section
                    if ${ active_page_for(&state, &bl_vis_req).is_some_and(|d| d.has_backlink_section()) } {
                        backlinks_section(
                            bus.clone(),
                            state.clone(),
                            editor.clone(),
                            suggest.clone(),
                            prefs.clone(),
                            nav.clone(),
                            bl_section_req.clone(),
                        )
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

#[compose]
fn body_editor(
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    data: PageViewData,
    target: Rc<Cell<Option<Entity>>>,
) -> Entity {
    let key = DocumentKey {
        page: data.page.name,
        excerpt: None,
    };
    let source = page_source(&data.blocks);
    let node = ui!(page_editor(bus, editor, suggest, prefs, nav, key, source));
    target.set(Some(node));
    node
}

#[compose]
fn child_page_row(
    child: su_core::model::Page,
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let target_name = child.name.clone();
    let label = page_leaf_heading(&child.name, child.journal_day);
    let meta_label = format!("{} 条反向链接", child.backlink_count);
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
                    LucideIcon (
                        frame: 13,
                        shrink: 0,
                        icon: ${
                            if child.pinned {
                                Lucide::Star
                            } else {
                                page_icon(&state, &child.name, child.journal_day.is_some())
                            }
                        },
                        color: icon_color
                    )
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
                    shrink: 0,
                    font_size: 11,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_end()
                )
            }
        }
    }
}
