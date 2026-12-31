use mirui::input::event::input::{PointerButton, PointerDown};
use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, TextOverflow};

use crate::bridge::{CoreBus, open_page};
use crate::models::{
    ActiveEditor, AppState, EditorSuggestion, PageContextSource, Route, SidebarPageEntry, UiPrefs,
};
use crate::theme::tokens;
use crate::views::page::page_icon;
use crate::views::styles::SIDEBAR_ROW_BTN;
use crate::widgets::lucide::{Lucide, LucideIcon};

#[derive(Clone, Copy)]
enum SidebarEntryIcon {
    Star,
    Page,
}

/// Collapsible **置顶页面** (Favorites) section.
#[compose]
pub fn favorites_section(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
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
                    LucideIcon (
                        frame: 11,
                        shrink: 0,
                        icon: ${
                            if prefs.sidebar_pinned_expanded() {
                                Lucide::ChevronDown
                            } else {
                                Lucide::ChevronRight
                            }
                        },
                        color: ThemedColor::from(tokens::TEXT_FAINT)
                    )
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
                        sidebar_section_hint("点击页面右上角的星标即可置顶")
                    } else {
                        Column (width: Dimension::FULL, gap: 1, shrink: 0) {
                            walk ${ state.pinned_pages() } with entry by entry.page_name.clone() {
                                sidebar_page_row(
                                    entry,
                                    SidebarEntryIcon::Star,
                                    PageContextSource::SidebarPinned,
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

/// Collapsible **最近访问** (Recent) section.
#[compose]
pub fn recent_section(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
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
                    LucideIcon (
                        frame: 11,
                        shrink: 0,
                        icon: ${
                            if prefs.sidebar_recent_expanded() {
                                Lucide::ChevronDown
                            } else {
                                Lucide::ChevronRight
                            }
                        },
                        color: ThemedColor::from(tokens::TEXT_FAINT)
                    )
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
                                    SidebarEntryIcon::Page,
                                    PageContextSource::SidebarRecent,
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
    context_source: PageContextSource,
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let target_name = entry.page_name.clone();
    let context_name = entry.page_name.clone();
    let display_name = entry.page_name.clone();
    let bg_target = target_name.clone();
    let border_target = target_name.clone();
    let icon_target = target_name.clone();
    let fg_target = target_name.clone();

    ui! {
        Button (
            style: SIDEBAR_ROW_BTN,
            padding: (11, 1),
            justify: JustifyContent::FlexStart,
            size: ButtonSize::Custom,
            border_width: 1,
            border_color: ${
                if state
                    .page_context_menu()
                    .is_some_and(|m| m.targets(context_source, &border_target))
                {
                    ThemedColor::Token(ColorToken::Primary)
                } else {
                    ThemedColor::from(Color::rgba(0, 0, 0, 0))
                }
            },
            normal_color: ${
                if state
                    .page_context_menu()
                    .is_some_and(|m| m.targets(context_source, &bg_target))
                {
                    tokens::LINK_BG
                } else if nav.top().as_ref().and_then(Route::page_name) == Some(bg_target.as_str()) {
                    tokens::NAV_ACTIVE
                } else {
                    tokens::SIDEBAR
                }
            }
        ) {
            Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center) {
                LucideIcon (
                    frame: 13,
                    shrink: 0,
                    icon: ${
                        match icon_mode {
                            SidebarEntryIcon::Star => Lucide::Star,
                            SidebarEntryIcon::Page => {
                                page_icon(&state, &entry.page_name, entry.is_journal_day)
                            }
                        }
                    },
                    color: ${
                        let ctx_active = state
                            .page_context_menu()
                            .is_some_and(|m| m.targets(context_source, &icon_target));
                        match icon_mode {
                            SidebarEntryIcon::Star => ThemedColor::from(ColorToken::Tertiary),
                            SidebarEntryIcon::Page if ctx_active => {
                                ThemedColor::from(ColorToken::Primary)
                            }
                            SidebarEntryIcon::Page => ThemedColor::from(tokens::TEXT_FAINT),
                        }
                    }
                )
                Text (
                    display_name,
                    grow: 1,
                    font_size: 13,
                    text_color: ${
                        let ctx_active = state
                            .page_context_menu()
                            .is_some_and(|m| m.targets(context_source, &fg_target));
                        let route_active = nav.top().as_ref().and_then(Route::page_name)
                            == Some(fg_target.as_str());
                        if ctx_active || route_active {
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
                state.open_page_context_menu(context_name.clone(), ev.x, ev.y, context_source);
                true
            } else {
                false
            }
        })
    }
}
