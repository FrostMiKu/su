mod sections;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Scrollbar};

use crate::bridge::{CoreBus, navigate_home, open_workspace_route};
use crate::models::{ActiveEditor, AppState, EditorSuggestion, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::sidebar::sections::{favorites_section, recent_section};
use crate::views::toolbar::sidebar_toggle;
use crate::window::action_tooltip;
use crate::views::styles::{
    SIDEBAR_ICON_BTN, SIDEBAR_NAV_BTN, search_shortcut_label, settings_shortcut_label,
};
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Logseq-inspired calm vertical left navigation rail:
/// Workspace header with collapse control, flat core navigation,
/// a single scrollable body with collapsible `置顶页面` and `最近访问` sections,
/// and a quiet bottom utility bar for Settings and quick theme switching.
#[compose]
pub fn sidebar_panel(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (
            width: Dimension::FULL,
            height: Dimension::FULL,
            padding: Padding { left: Dimension::px(10), right: Dimension::px(10), bottom: Dimension::px(10), ..Default::default() },
            gap: 6,
            bg_color: tokens::SIDEBAR
        ) {
            Row (width: Dimension::FULL, height: crate::window::TOOLBAR_HEIGHT, shrink: 0,
                align: AlignItems::Center, justify: JustifyContent::FlexEnd
            ) [WindowDragRegion::new(), PointerFocus::Preserve] {
                sidebar_toggle(prefs.clone(), true)
            }

            // 2. Flat Core Navigation
            Column (width: Dimension::FULL, gap: 2, shrink: 0) [PointerFocus::Preserve] {
                Button (
                    style: SIDEBAR_NAV_BTN,
                    size: ButtonSize::Custom,
                    normal_color: ${
                        if nav.is_empty() {
                            tokens::NAV_ACTIVE
                        } else {
                            tokens::SIDEBAR
                        }
                    }
                ) on Tap {
                    navigate_home(&bus, &state, &nav, &editor, &suggest, &prefs);
                } {
                    Row (width: Dimension::FULL, gap: 9, align: AlignItems::Center) {
                        LucideIcon (
                            frame: 15,
                            shrink: 0,
                            icon: Lucide::Calendar,
                            color: ${
                                if nav.is_empty() {
                                    ThemedColor::from(ColorToken::Primary)
                                } else {
                                    ThemedColor::from(ColorToken::OnSurfaceVariant)
                                }
                            }
                        )
                        Text (
                            "日记",
                            grow: 1,
                            font_size: 13,
                            text_color: ${
                                if nav.is_empty() {
                                    ColorToken::Primary
                                } else {
                                    ColorToken::OnSurface
                                }
                            },
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }

                workspace_button(
                    bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone(),
                    &Route::Search, Lucide::Search,
                )
                workspace_button(
                    bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone(),
                    &Route::Graph, Lucide::Share2,
                )
                workspace_button(
                    bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone(),
                    &Route::AllPages, Lucide::Files,
                )
            }

            Divider (color: tokens::HAIRLINE)

            // 3. Single Unified Scrollable Body (Favorites -> Recent)
            Scroll (
                width: Dimension::FULL,
                grow: 1.0,
                padding: (0, 2)
            ) [Scrollbar::vertical()] {
                Column (width: Dimension::FULL, gap: 14, padding: (0, 4), shrink: 0) {
                    if ${ prefs.show_pinned_in_sidebar() } {
                        favorites_section(
                            bus.clone(),
                            state.clone(),
                            editor.clone(),
                            suggest.clone(),
                            prefs.clone(),
                            nav.clone(),
                        )
                    }

                    if ${ prefs.show_recent_in_sidebar() } {
                        recent_section(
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

            // 4. Quiet Single-Row Footer (Settings + Quick Theme Toggle)
            Divider (color: tokens::HAIRLINE)
            Row (
                width: Dimension::FULL,
                gap: 4,
                align: AlignItems::Center,
                shrink: 0
            ) [PointerFocus::Preserve] {
                Button (
                    style: SIDEBAR_NAV_BTN,
                    width: Dimension::Auto,
                    grow: 1,
                    size: ButtonSize::Custom,
                    normal_color: ${
                        if matches!(nav.top(), Some(Route::Settings)) {
                            tokens::NAV_ACTIVE
                        } else {
                            tokens::SIDEBAR
                        }
                    }
                ) on Tap {
                    open_workspace_route(&bus, &nav, &editor, &suggest, Route::Settings);
                } {
                    Row (
                        width: Dimension::FULL,
                        justify: JustifyContent::SpaceBetween,
                        align: AlignItems::Center
                    ) {
                        Row (gap: 8, align: AlignItems::Center) {
                            LucideIcon (
                                frame: 15,
                                shrink: 0,
                                icon: Lucide::Settings,
                                color: ${
                                    if matches!(nav.top(), Some(Route::Settings)) {
                                        ThemedColor::from(ColorToken::Primary)
                                    } else {
                                        ThemedColor::from(ColorToken::OnSurfaceVariant)
                                    }
                                }
                            )
                            Text (
                                "设置",
                                font_size: 13,
                                text_color: ${
                                    if matches!(nav.top(), Some(Route::Settings)) {
                                        ColorToken::Primary
                                    } else {
                                        ColorToken::OnSurface
                                    }
                                },
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                        Text (
                            settings_shortcut_label(),
                            font: FontToken::Mono,
                            font_size: 10,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_end()
                        )
                    }
                }

                Button (
                    style: SIDEBAR_ICON_BTN,
                    size: ButtonSize::Custom
                ) [action_tooltip("切换主题", None)] on Tap {
                    prefs.toggle_theme();
                } {
                    LucideIcon (
                        frame: 15,
                        shrink: 0,
                        icon: ${ if prefs.dark_mode() { Lucide::Sun } else { Lucide::Moon } },
                        color: ${
                            if prefs.dark_mode() {
                                ThemedColor::from(ColorToken::Tertiary)
                            } else {
                                ThemedColor::from(ColorToken::OnSurfaceVariant)
                            }
                        }
                    )
                }
            }
        }
    }
}

#[compose]
fn workspace_button(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    nav: model!(NavigationPath<Route>),
    route: &'static Route,
    icon: Lucide,
) -> Entity {
    ui! {
        Button (
            style: SIDEBAR_NAV_BTN,
            size: ButtonSize::Custom,
            normal_color: ${
                if nav.top().as_ref() == Some(route) {
                    tokens::NAV_ACTIVE
                } else {
                    tokens::SIDEBAR
                }
            }
        ) on Tap {
            open_workspace_route(&bus, &nav, &editor, &suggest, route.clone());
        } {
            Row (width: Dimension::FULL, gap: 9, align: AlignItems::Center) {
                LucideIcon (
                    frame: 15,
                    shrink: 0,
                    icon: icon,
                    color: ${
                        if nav.top().as_ref() == Some(route) {
                            ThemedColor::from(ColorToken::Primary)
                        } else {
                            ThemedColor::from(ColorToken::OnSurfaceVariant)
                        }
                    }
                )
                Text (
                    route.title(),
                    grow: 1,
                    font_size: 13,
                    text_color: ${
                        if nav.top().as_ref() == Some(route) {
                            ColorToken::Primary
                        } else {
                            ColorToken::OnSurface
                        }
                    },
                    paragraph: ParagraphStyle::label_start()
                )
                if *route == Route::AllPages {
                    Text (
                        text: ${ state.all_pages_len().to_string() },
                        font: FontToken::Mono,
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_end()
                    )
                }
                if *route == Route::Search {
                    Text (
                        search_shortcut_label(),
                        font: FontToken::Mono,
                        font_size: 10,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_end()
                    )
                }
            }
        }
    }
}
