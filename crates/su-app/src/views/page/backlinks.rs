use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mirui::core::reactive::Computed;
use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};
use su_core::model::{Block, PageViewData};

use crate::bridge::{CoreBus, append_backlink_to_page, open_page};
use crate::models::{ActiveEditor, AppState, DocumentKey, EditorSuggestion, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::styles::GHOST_BTN;
use crate::widgets::block_editor::page_editor;
use crate::widgets::lucide::{Lucide, LucideIcon};

use super::active_page_for;

/// Source order follows the backlink section query. Individual editors keep their
/// identity when another block in the same group appears, disappears, or toggles
/// between linked and retained states.
#[derive(Default)]
pub(super) struct BacklinkGroups {
    pub(super) target_page: String,
    pub(super) sources: Vec<String>,
    pub(super) blocks: HashMap<String, Vec<Block>>,
    retained_ids: HashSet<i64>,
    contents: HashMap<i64, String>,
}

impl BacklinkGroups {
    pub(super) fn from_page(view: Option<&PageViewData>) -> Self {
        let Some(view) = view else {
            return Self::default();
        };
        let mut groups = Self {
            target_page: view.page.name.clone(),
            ..Self::default()
        };
        for (block, linked) in view.backlink_section_items() {
            let blocks = groups.blocks.entry(block.page_name.clone()).or_default();
            if blocks.is_empty() {
                groups.sources.push(block.page_name.clone());
            }
            blocks.push(block.clone());
            groups.contents.insert(block.id, block.content.clone());
            if !linked {
                groups.retained_ids.insert(block.id);
            }
        }
        groups
    }

    fn is_retained(&self, block_id: i64) -> bool {
        self.retained_ids.contains(&block_id)
    }

    fn block_content(&self, block_id: i64) -> Option<String> {
        self.contents.get(&block_id).cloned()
    }
}

/// Borderless Logseq-style collapsible Backlinks section showing linked backlinks
/// alongside any blocks retained during the current page visit.
#[compose]
pub(super) fn backlinks_section(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    requested_name: String,
) -> Entity {
    let bl_count_req = requested_name.clone();
    let groups = {
        let state = state.clone();
        let name = requested_name;
        Computed::new(move || {
            let page = active_page_for(&state, &name);
            Rc::new(BacklinkGroups::from_page(page.as_ref()))
        })
    };
    let group_list = groups.clone();

    ui! {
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
                    walk ${ group_list.get().sources.clone() } with source by source.clone() {
                        backlink_page_group(
                            source,
                            groups.clone(),
                            bus.clone(),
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
}

#[compose]
fn backlink_page_group(
    source_page: String,
    groups: Computed<Rc<BacklinkGroups>>,
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let source_page_tap = source_page.clone();
    let source_for_blocks = source_page.clone();
    let groups_for_rows = groups.clone();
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
                    walk ${ groups_for_rows.get().blocks.get(&source_for_blocks).cloned().unwrap_or_default() } with bl by bl.id {
                        backlink_block_row(
                            bl,
                            groups.clone(),
                            bus.clone(),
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
}

#[compose]
fn backlink_block_row(
    bl: Block,
    groups: Computed<Rc<BacklinkGroups>>,
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let block_id = bl.id;
    let key = DocumentKey {
        page: bl.page_name,
        excerpt: Some(block_id),
    };
    let key_tap = key.clone();
    let initial_content = bl.content;
    let fallback_content = initial_content.clone();
    let groups_vis = groups.clone();
    let groups_tap = groups;

    ui! {
        Column (width: Dimension::FULL, gap: 4, shrink: 0) {
            page_editor(
                bus.clone(),
                editor.clone(),
                suggest.clone(),
                prefs.clone(),
                nav.clone(),
                key,
                initial_content,
            )

            if ${ groups_vis.get().is_retained(block_id) } {
                Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center, shrink: 0) {
                    Text (
                        "未链接到本页",
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Button (
                        text: "添加链接",
                        style: GHOST_BTN,
                        height: 22,
                        padding: (6, 2),
                        font_size: 11,
                        text_color: tokens::LINK_FG,
                        size: ButtonSize::Compact
                    ) [PointerFocus::Preserve] on Tap {
                        let current = groups_tap.get();
                        let target_page = current.target_page.clone();
                        let content = current
                            .block_content(block_id)
                            .unwrap_or_else(|| fallback_content.clone());
                        if !target_page.is_empty() {
                            append_backlink_to_page(
                                &bus,
                                &editor,
                                &suggest,
                                key_tap.clone(),
                                content,
                                target_page,
                            );
                        }
                    }
                }
            }
        }
    }
}
