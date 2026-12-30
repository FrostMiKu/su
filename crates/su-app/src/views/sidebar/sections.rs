use mirui::input::event::input::{PointerButton, PointerDown};
use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, TextOverflow};

use crate::bridge::{CoreBus, open_page};
use crate::models::{
    ActiveEditor, AppState, LinkSuggest, Route, SidebarPageEntry, TagTreeDisplayRow, UiPrefs,
};
use crate::theme::tokens;
use crate::views::styles::SIDEBAR_ROW_BTN;
use crate::widgets::lucide::{Lucide, LucideIcon};

const MAX_INLINE_TAGS: usize = 80;

#[derive(Clone, Copy)]
enum SidebarEntryIcon {
    Star,
    Semantic,
}

/// Logseq-style collapsible **置顶页面** (Favorites) section.
#[compose]
pub fn favorites_section(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (width: Dimension::FULL, gap: 2, shrink: 0) [PointerFocus::Preserve] {
            Button (
                width: Dimension::FULL,
                height: 24,
                padding: (6, 2),
                justify: JustifyContent::FlexStart,
                align: AlignItems::Center,
                border_radius: 6,
                size: ButtonSize::Custom,
                normal_color: tokens::SIDEBAR,
                pressed_color: tokens::NAV_ACTIVE
            ) on Tap {
                prefs.toggle_sidebar_pinned_expanded();
            } {
                Row (width: Dimension::FULL, gap: 5, align: AlignItems::Center) {
                    if ${ prefs.sidebar_pinned_expanded() } {
                        View (frame: 11, shrink: 0) [
                            LucideIcon::new(Lucide::ChevronDown, tokens::TEXT_FAINT)
                        ]
                    } else {
                        View (frame: 11, shrink: 0) [
                            LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)
                        ]
                    }
                    Text (
                        "置顶页面",
                        grow: 1,
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
            }

            if ${ prefs.sidebar_pinned_expanded() } {
                Column (width: Dimension::FULL, gap: 1, shrink: 0) {
                    if ${ state.pinned_pages().is_empty() } {
                        sidebar_section_hint("在页面右上角点击置顶即可固定")
                    } else {
                        Column (width: Dimension::FULL, gap: 1, shrink: 0) {
                            walk ${ state.pinned_pages() } with entry by entry.page_name.clone() {
                                sidebar_page_row(
                                    entry,
                                    SidebarEntryIcon::Star,
                                    false,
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
            }
        }
    }
}

/// Logseq-style collapsible **最近访问** (Recent) section.
#[compose]
pub fn recent_section(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (width: Dimension::FULL, gap: 2, shrink: 0) [PointerFocus::Preserve] {
            Button (
                width: Dimension::FULL,
                height: 24,
                padding: (6, 2),
                justify: JustifyContent::FlexStart,
                align: AlignItems::Center,
                border_radius: 6,
                size: ButtonSize::Custom,
                normal_color: tokens::SIDEBAR,
                pressed_color: tokens::NAV_ACTIVE
            ) on Tap {
                prefs.toggle_sidebar_recent_expanded();
            } {
                Row (width: Dimension::FULL, gap: 5, align: AlignItems::Center) {
                    if ${ prefs.sidebar_recent_expanded() } {
                        View (frame: 11, shrink: 0) [
                            LucideIcon::new(Lucide::ChevronDown, tokens::TEXT_FAINT)
                        ]
                    } else {
                        View (frame: 11, shrink: 0) [
                            LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)
                        ]
                    }
                    Text (
                        "最近访问",
                        grow: 1,
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
            }

            if ${ prefs.sidebar_recent_expanded() } {
                Column (width: Dimension::FULL, gap: 1, shrink: 0) {
                    if ${ state.recent_pages().is_empty() } {
                        sidebar_section_hint("浏览任意页面后会自动出现在这里")
                    } else {
                        Column (width: Dimension::FULL, gap: 1, shrink: 0) {
                            walk ${ state.recent_pages() } with entry by entry.page_name.clone() {
                                sidebar_page_row(
                                    entry,
                                    SidebarEntryIcon::Semantic,
                                    true,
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
            }
        }
    }
}

/// Clean collapsible **标签** (Tags) tree section inside the unified sidebar flow.
#[compose]
pub fn tags_section(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (width: Dimension::FULL, gap: 2, shrink: 0) [PointerFocus::Preserve] {
            Button (
                width: Dimension::FULL,
                height: 24,
                padding: (6, 2),
                justify: JustifyContent::FlexStart,
                align: AlignItems::Center,
                border_radius: 6,
                size: ButtonSize::Custom,
                normal_color: tokens::SIDEBAR,
                pressed_color: tokens::NAV_ACTIVE
            ) on Tap {
                prefs.toggle_sidebar_tags_expanded();
            } {
                Row (width: Dimension::FULL, gap: 5, align: AlignItems::Center) {
                    if ${ prefs.sidebar_tags_expanded() } {
                        View (frame: 11, shrink: 0) [
                            LucideIcon::new(Lucide::ChevronDown, tokens::TEXT_FAINT)
                        ]
                    } else {
                        View (frame: 11, shrink: 0) [
                            LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)
                        ]
                    }
                    Text (
                        "标签",
                        grow: 1,
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
            }

            if ${ prefs.sidebar_tags_expanded() } {
                Column (width: Dimension::FULL, gap: 1, shrink: 0) {
                    if ${ state.tag_tree_display().is_empty() } {
                        sidebar_section_hint("输入 #标签 或 #父级/子级 即可分类")
                    } else {
                        Column (width: Dimension::FULL, gap: 1, shrink: 0) {
                            walk ${
                                state
                                    .tag_tree_display()
                                    .into_iter()
                                    .take(MAX_INLINE_TAGS)
                                    .collect::<Vec<_>>()
                            } with row by (row.full_path.clone(), row.expanded, row.total_count) {
                                sidebar_tag_row(
                                    row,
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
            }
        }
    }
}

#[compose]
fn sidebar_section_hint(text: &'static str) -> Entity {
    ui! {
        View (width: Dimension::FULL, padding: (22, 4), shrink: 0) {
            Text (
                text,
                font_size: 11,
                text_color: tokens::TEXT_FAINT,
                paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis)
            )
        }
    }
}

#[compose]
#[allow(clippy::too_many_arguments)]
fn sidebar_page_row(
    entry: SidebarPageEntry,
    icon_mode: SidebarEntryIcon,
    from_recent: bool,
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let target_name = entry.page_name.clone();
    let context_name = entry.page_name.clone();
    let display_name = match icon_mode {
        SidebarEntryIcon::Star if entry.has_hashtag && !entry.has_wikilink => {
            format!("#{}", entry.page_name)
        }
        _ => entry.page_name.clone(),
    };
    let active_bg_target = target_name.clone();
    let active_fg_target = target_name.clone();

    let icon = match icon_mode {
        SidebarEntryIcon::Star => Lucide::Star,
        SidebarEntryIcon::Semantic => {
            if entry.is_journal_day {
                Lucide::Calendar
            } else if entry.has_hashtag && !entry.has_wikilink {
                Lucide::Hash
            } else {
                Lucide::FileText
            }
        }
    };
    let icon_color: ThemedColor = match icon_mode {
        SidebarEntryIcon::Star => ColorToken::Tertiary.into(),
        SidebarEntryIcon::Semantic => {
            if entry.has_hashtag && !entry.has_wikilink {
                ColorToken::Secondary.into()
            } else {
                tokens::TEXT_FAINT.into()
            }
        }
    };

    ui! {
        Button (
            style: SIDEBAR_ROW_BTN,
            padding: (12, 2),
            justify: JustifyContent::FlexStart,
            size: ButtonSize::Custom,
            normal_color: ${
                if nav.top().as_ref().and_then(Route::page_name) == Some(active_bg_target.as_str()) {
                    tokens::NAV_ACTIVE
                } else {
                    tokens::SIDEBAR
                }
            }
        ) {
            Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center) {
                View (frame: 13, shrink: 0) [
                    LucideIcon::new(icon, icon_color)
                ]
                Text (
                    display_name,
                    grow: 1,
                    font_size: 13,
                    text_color: ${
                        if nav.top().as_ref().and_then(Route::page_name) == Some(active_fg_target.as_str()) {
                            ColorToken::Primary
                        } else {
                            ColorToken::OnSurface
                        }
                    },
                    paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis)
                )
            }
        } on Tap {
            open_page(&bus, &nav, &editor, &suggest, target_name.clone());
        } on PointerDown(|ev: event!(PointerDown)| {
            if ev.button == PointerButton::Secondary {
                state.open_page_context_menu(context_name.clone(), ev.x, ev.y, from_recent);
                true
            } else {
                false
            }
        })
    }
}

#[compose]
fn sidebar_tag_row(
    row: TagTreeDisplayRow,
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let indent_px = i32::from(row.depth) * 14 + 6;
    let node_id = row.node_id;
    let has_children = row.has_children;
    let expanded = row.expanded;
    let full_path = row.full_path.clone();
    let context_path = row.full_path.clone();
    let active_bg_path = row.full_path.clone();
    let active_fg_path = row.full_path.clone();
    let label = format!("#{}", row.segment);
    let count_label = format!("{}", row.total_count);

    ui! {
        Row (
            width: Dimension::FULL,
            height: 28,
            gap: 2,
            align: AlignItems::Center,
            shrink: 0
        ) {
            View (width: indent_px, height: 1, shrink: 0)

            if has_children {
                Button (
                    frame: (18, 22),
                    justify: JustifyContent::Center,
                    align: AlignItems::Center,
                    border_radius: 5,
                    size: ButtonSize::Custom,
                    normal_color: tokens::SIDEBAR,
                    pressed_color: tokens::NAV_ACTIVE,
                    shrink: 0
                ) on Tap {
                    state.toggle_tag_node(node_id);
                } {
                    if expanded {
                        View (frame: 11, shrink: 0) [
                            LucideIcon::new(Lucide::ChevronDown, tokens::TEXT_FAINT)
                        ]
                    } else {
                        View (frame: 11, shrink: 0) [
                            LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)
                        ]
                    }
                }
            } else {
                View (width: 18, height: 1, shrink: 0)
            }

            Button (
                style: SIDEBAR_ROW_BTN,
                width: Dimension::Auto,
                grow: 1.0,
                padding: (6, 2),
                size: ButtonSize::Custom,
                normal_color: ${
                    if nav.top().as_ref().and_then(Route::page_name) == Some(active_bg_path.as_str()) {
                        tokens::NAV_ACTIVE
                    } else {
                        tokens::SIDEBAR
                    }
                }
            ) {
                Text (
                    label,
                    grow: 1,
                    font_size: 13,
                    text_color: ${
                        if nav.top().as_ref().and_then(Route::page_name) == Some(active_fg_path.as_str()) {
                            ColorToken::Primary
                        } else {
                            ColorToken::OnSurface
                        }
                    },
                    paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis)
                )
                Text (
                    count_label,
                    font: FontToken::Mono,
                    font_size: 11,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_end()
                )
            } on Tap {
                open_page(&bus, &nav, &editor, &suggest, full_path.clone());
            } on PointerDown(|ev: event!(PointerDown)| {
                if ev.button == PointerButton::Secondary {
                    state.open_page_context_menu(context_path.clone(), ev.x, ev.y, false);
                    true
                } else {
                    false
                }
            })
        }
    }
}
