mod sections;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Scrollbar};

use crate::bridge::{CoreBus, navigate_home, open_workspace_route};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::sidebar::sections::{favorites_section, recent_section, tags_section};
use crate::views::styles::{
    SIDEBAR_ICON_BTN, SIDEBAR_NAV_BTN, search_shortcut_label, settings_shortcut_label,
};
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Logseq-inspired calm vertical left navigation rail:
/// Workspace header with collapse control, flat core navigation (`今日日记`, `搜索`, `全部页面`),
/// a single scrollable body with collapsible `置顶页面`, `最近访问`, and `标签` sections,
/// and a quiet bottom utility bar for Settings and quick theme switching.
#[compose]
pub fn sidebar_panel(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (
            width: Dimension::FULL,
            height: Dimension::FULL,
            padding: (10, 10),
            gap: 8,
            bg_color: tokens::SIDEBAR
        ) {
            // 1. Quiet Workspace Header + Sidebar Collapse
            Row (
                width: Dimension::FULL,
                justify: JustifyContent::SpaceBetween,
                align: AlignItems::Center,
                padding: (4, 2),
                shrink: 0
            ) [PointerFocus::Preserve] {
                Row (gap: 8, align: AlignItems::Center) {
                    View (
                        frame: (22, 22),
                        justify: JustifyContent::Center,
                        align: AlignItems::Center,
                        bg_color: ColorToken::Primary,
                        border_radius: 6,
                        shrink: 0
                    ) {
                        Text (
                            "溯",
                            font_size: 12,
                            text_color: ColorToken::OnPrimary,
                            paragraph: ParagraphStyle::label()
                        )
                    }
                    Text (
                        "溯",
                        font_size: 14,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                }

                Button (
                    style: SIDEBAR_ICON_BTN,
                    size: ButtonSize::Custom
                ) on Tap {
                    prefs.toggle_sidebar();
                } {
                    View (frame: 15, shrink: 0) [
                        LucideIcon::new(Lucide::PanelLeft, ColorToken::OnSurfaceVariant)
                    ]
                }
            }

            // 2. Flat Core Navigation (Journals, Search, All Pages)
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
                            "今日日记",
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

                Button (
                    style: SIDEBAR_NAV_BTN,
                    size: ButtonSize::Custom,
                    normal_color: ${
                        if matches!(nav.top(), Some(Route::Search)) {
                            tokens::NAV_ACTIVE
                        } else {
                            tokens::SIDEBAR
                        }
                    }
                ) on Tap {
                    open_workspace_route(&bus, &nav, &editor, &suggest, Route::Search);
                } {
                    Row (width: Dimension::FULL, gap: 9, align: AlignItems::Center) {
                        LucideIcon (
                            frame: 15,
                            shrink: 0,
                            icon: Lucide::Search,
                            color: ${
                                if matches!(nav.top(), Some(Route::Search)) {
                                    ThemedColor::from(ColorToken::Primary)
                                } else {
                                    ThemedColor::from(ColorToken::OnSurfaceVariant)
                                }
                            }
                        )
                        Text (
                            "搜索",
                            grow: 1,
                            font_size: 13,
                            text_color: ${
                                if matches!(nav.top(), Some(Route::Search)) {
                                    ColorToken::Primary
                                } else {
                                    ColorToken::OnSurface
                                }
                            },
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            search_shortcut_label(),
                            font: FontToken::Mono,
                            font_size: 10,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_end()
                        )
                    }
                }

                Button (
                    style: SIDEBAR_NAV_BTN,
                    size: ButtonSize::Custom,
                    normal_color: ${
                        if matches!(nav.top(), Some(Route::AllPages)) {
                            tokens::NAV_ACTIVE
                        } else {
                            tokens::SIDEBAR
                        }
                    }
                ) on Tap {
                    open_workspace_route(&bus, &nav, &editor, &suggest, Route::AllPages);
                } {
                    Row (width: Dimension::FULL, gap: 9, align: AlignItems::Center) {
                        LucideIcon (
                            frame: 15,
                            shrink: 0,
                            icon: Lucide::Files,
                            color: ${
                                if matches!(nav.top(), Some(Route::AllPages)) {
                                    ThemedColor::from(ColorToken::Primary)
                                } else {
                                    ThemedColor::from(ColorToken::OnSurfaceVariant)
                                }
                            }
                        )
                        Text (
                            "全部页面",
                            grow: 1,
                            font_size: 13,
                            text_color: ${
                                if matches!(nav.top(), Some(Route::AllPages)) {
                                    ColorToken::Primary
                                } else {
                                    ColorToken::OnSurface
                                }
                            },
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            text: ${ format!("{}", state.all_pages_len()) },
                            font: FontToken::Mono,
                            font_size: 11,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_end()
                        )
                    }
                }
            }

            Divider (color: tokens::HAIRLINE)

            // 3. Single Unified Scrollable Body (Favorites -> Recent -> Tags)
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

                    if ${ prefs.show_tags_in_sidebar() } {
                        tags_section(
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
                ) on Tap {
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
