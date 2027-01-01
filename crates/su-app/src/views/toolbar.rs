use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::popover::{Placement, Popover};
use mirui::ui::widgets::{
    Button, ButtonSize, DividerOrientation, ParagraphStyle, TextOverflow,
};
use su_core::model::CoreCmd;

use super::graph::{graph_panel, graph_toolbar};
use crate::bridge::{CoreBus, navigate_back, navigate_home, open_page, open_workspace_route};
use crate::models::{
    ActiveEditor, AppState, EditorSuggestion, Route, ToolbarMenu, UiPrefs, page_leaf_heading,
    page_parent_breadcrumbs,
};
use crate::theme::tokens;
use crate::widgets::lucide::{Lucide, LucideIcon};
use crate::window::{TOOLBAR_HEIGHT, toolbar_tooltip};

/// NavigationStack keeps previous documents mounted. Depth identifies the
/// scroll view that belongs to the active route, with the journal at depth zero.
#[mirui::component]
#[derive(Clone, Copy)]
pub struct DocumentScroll(pub usize);

pub(super) const ICON_BTN: StylePreset<Button> = style!(
    frame: 30,
    shrink: 0,
    padding: 0,
    border_radius: 7,
    align: AlignItems::Center,
    justify: JustifyContent::Center,
    normal_color: ThemedColor::Token(tokens::CANVAS),
    pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE)
);

const PILL_BTN: StylePreset<Button> = style!(
    height: 28,
    padding: (10, 0),
    border_radius: 7,
    shrink: 0,
    align: AlignItems::Center,
    justify: JustifyContent::Center,
    normal_color: ThemedColor::Token(tokens::CARD_BG),
    pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE)
);

const MENU_ITEM: StylePreset<Button> = style!(
    width: Dimension::FULL,
    height: 30,
    padding: (10, 4),
    border_radius: 6,
    justify: JustifyContent::FlexStart,
    align: AlignItems::Center,
    normal_color: ThemedColor::Token(tokens::CANVAS),
    pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE)
);

/// Shared sidebar toggle button placed in the sidebar header when open
/// and in the leading toolbar zone when collapsed.
#[compose]
pub fn sidebar_toggle(prefs: model!(UiPrefs), open: bool) -> Entity {
    let label = if open { "收起侧边栏" } else { "展开侧边栏" };
    ui! {
        Button (
            style: ICON_BTN,
            size: ButtonSize::Custom,
            normal_color: if open { tokens::SIDEBAR } else { tokens::CANVAS }
        ) [
            toolbar_tooltip(label, Some(super::styles::sidebar_shortcut_label())),
            PointerFocus::Preserve
        ] on Tap {
            prefs.toggle_sidebar();
        } {
            View (frame: 17) [LucideIcon::new(Lucide::PanelLeft, ColorToken::OnSurfaceVariant)]
        }
    }
}

#[compose]
pub(super) fn toolbar_divider() -> Entity {
    ui! {
        View (
            padding: (4, 0),
            shrink: 0,
            align: AlignItems::Center,
            justify: JustifyContent::Center
        ) {
            Divider (
                orientation: DividerOrientation::Vertical,
                height: 14,
                color: tokens::HAIRLINE
            )
        }
    }
}

#[compose]
pub(super) fn menu_button(
    state: model!(AppState),
    menu: ToolbarMenu,
    icon: Lucide,
    label: &'static str,
) -> Entity {
    ui! {
        Button (
            style: ICON_BTN,
            size: ButtonSize::Custom,
            normal_color: ${
                if state.toolbar_menu().is_some_and(|(m, _)| m == menu) {
                    tokens::NAV_ACTIVE
                } else {
                    tokens::CANVAS
                }
            }
        ) [toolbar_tooltip(label, None), PointerFocus::Preserve] {
            LucideIcon (
                frame: 17,
                icon: icon,
                color: ${
                    let filter_active = menu == ToolbarMenu::Filters && {
                        let _ = state.graph_query().revision();
                        !state.graph_journals()
                            || !state.graph_isolated()
                            || state.graph_query().read(|s| !s.trim().is_empty())
                    };
                    if filter_active {
                        ThemedColor::from(ColorToken::Primary)
                    } else {
                        ThemedColor::from(ColorToken::OnSurfaceVariant)
                    }
                }
            )
        } on Tap(|node: entity!()| {
            if state.toolbar_menu().is_some_and(|(m, _)| m == menu) {
                state.set_toolbar_menu(None);
            } else {
                state.set_toolbar_menu(Some((menu, node)));
            }
        })
    }
}

/// Three-zone unified workspace topbar:
/// 1. Leading: window chrome (collapsed sidebar toggle) + stack back navigation
/// 2. Context: route location (breadcrumbs, scroll-aware title, graph focus) + drag area
/// 3. Trailing: contextual actions for the current view + collapsed-sidebar search trigger
#[compose]
pub(super) fn workspace_toolbar(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    chrome: WindowChromeInsetsSignal,
) -> Entity {
    ui! {
        Column (
            width: Dimension::FULL,
            height: TOOLBAR_HEIGHT,
            shrink: 0,
            bg_color: tokens::CANVAS
        ) {
            Row (
                width: Dimension::FULL,
                grow: 1,
                padding: (12, 0),
                gap: 4,
                align: AlignItems::Center
            ) [WindowDragRegion::new()] {
                leading_zone(
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                    prefs.clone(),
                    nav.clone(),
                    chrome,
                )
                context_zone(
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                    nav.clone(),
                )
                actions_zone(
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                    prefs.clone(),
                    nav.clone(),
                )
            }

            // Quiet bottom rule appears only when scrolled past a heading or framing the full-bleed graph canvas.
            View (
                width: Dimension::FULL,
                height: 1,
                shrink: 0,
                bg_color: ${
                    if state.toolbar_title_alpha() > 0 || matches!(nav.top(), Some(Route::Graph)) {
                        ThemedColor::Token(tokens::HAIRLINE)
                    } else {
                        ThemedColor::from(Color::rgba(0, 0, 0, 0))
                    }
                }
            )
        }
    }
}

#[compose]
fn leading_zone(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    chrome: WindowChromeInsetsSignal,
) -> Entity {
    let chrome_width = chrome.clone();
    ui! {
        Row (gap: 4, align: AlignItems::Center, shrink: 0) [PointerFocus::Preserve] {
            if ${ !prefs.sidebar_open() } {
                Row (gap: 4, align: AlignItems::Center, shrink: 0) {
                    if ${ chrome.get().leading > Fixed::from_int(16) } {
                        View (
                            width: ${ Dimension::Px((chrome_width.get().leading - Fixed::from_int(16)).max(Fixed::ZERO)) },
                            shrink: 0
                        )
                    }
                    sidebar_toggle(prefs.clone(), false)
                    if ${ !nav.is_empty() || state.toolbar_title_alpha() > 0 } {
                        toolbar_divider()
                    }
                }
            }
            if ${ !nav.is_empty() } {
                Button (style: ICON_BTN, size: ButtonSize::Custom)
                [toolbar_tooltip("返回", None), PointerFocus::Preserve] on Tap {
                    navigate_back(&bus, &state, &nav, &editor, &suggest, &prefs);
                } {
                    View (frame: 18) [LucideIcon::new(Lucide::ChevronLeft, ColorToken::OnSurfaceVariant)]
                }
            }
        }
    }
}

#[compose]
fn context_zone(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Row (
            grow: 1,
            shrink: 1,
            gap: 4,
            padding: (4, 0),
            align: AlignItems::Center,
            clip_children: true
        ) [PointerFocus::Preserve] {
            if ${ nav.is_empty() && state.toolbar_title_alpha() > 0 } {
                Text (
                    "日记",
                    font_size: 13,
                    text_color: ${ state.toolbar_title_color() },
                    paragraph: ParagraphStyle::label_start()
                )
            }

            if ${ matches!(nav.top(), Some(Route::Page(_))) } {
                Row (grow: 1, shrink: 1, gap: 2, align: AlignItems::Center, clip_children: true) {
                    walk ${
                        let name = state
                            .active_page()
                            .map(|d| d.page.name)
                            .or_else(|| nav.top().map(|r| r.title().to_string()))
                            .unwrap_or_default();
                        page_parent_breadcrumbs(&name)
                            .into_iter()
                            .enumerate()
                            .collect::<Vec<_>>()
                    } with pair by pair.1.1.clone() {
                        Row (gap: 2, align: AlignItems::Center, shrink: 0) {
                            if pair.0 > 0 {
                                View (frame: 12, shrink: 0) [
                                    LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)
                                ]
                            }
                            Button (
                                height: 26,
                                padding: (6, 0),
                                border_radius: 6,
                                size: ButtonSize::Custom,
                                align: AlignItems::Center,
                                justify: JustifyContent::Center,
                                normal_color: ThemedColor::Token(tokens::CANVAS),
                                pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE)
                            ) [toolbar_tooltip("打开父页面", None), PointerFocus::Preserve] on Tap {
                                open_page(&bus, &nav, &editor, &suggest, pair.1.1.clone());
                            } {
                                Text (
                                    pair.1.0.clone(),
                                    font_size: 13,
                                    text_color: ColorToken::OnSurfaceVariant,
                                    paragraph: ParagraphStyle::label_start()
                                        .with_overflow(TextOverflow::Ellipsis)
                                )
                            }
                        }
                    }

                    if ${ state.toolbar_title_alpha() > 0 } {
                        Row (grow: 1, shrink: 1, gap: 2, align: AlignItems::Center, clip_children: true) {
                            if ${
                                let name = state
                                    .active_page()
                                    .map(|d| d.page.name)
                                    .or_else(|| nav.top().map(|r| r.title().to_string()))
                                    .unwrap_or_default();
                                !page_parent_breadcrumbs(&name).is_empty()
                            } {
                                View (frame: 12, shrink: 0) [
                                    LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)
                                ]
                            }
                            Text (
                                text: ${
                                    state
                                        .active_page()
                                        .map(|d| page_leaf_heading(&d.page.name, d.page.journal_day))
                                        .unwrap_or_default()
                                },
                                grow: 1,
                                font_size: 13,
                                text_color: ${ state.toolbar_title_color() },
                                paragraph: ParagraphStyle::label_start()
                                    .with_overflow(TextOverflow::Ellipsis)
                            )
                        }
                    }
                }
            }

            if ${ matches!(nav.top(), Some(Route::Graph)) } {
                Row (grow: 1, shrink: 1, gap: 4, align: AlignItems::Center, clip_children: true) {
                    if ${ state.graph_focus().is_some() } {
                        Button (
                            height: 26,
                            padding: (6, 0),
                            border_radius: 6,
                            size: ButtonSize::Custom,
                            align: AlignItems::Center,
                            justify: JustifyContent::Center,
                            normal_color: ThemedColor::Token(tokens::CANVAS),
                            pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE)
                        ) [toolbar_tooltip("返回完整图谱", None), PointerFocus::Preserve] on Tap {
                            state.set_graph_focus(None);
                        } {
                            Text (
                                Route::Graph.title(),
                                font_size: 13,
                                text_color: ColorToken::OnSurfaceVariant,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                        View (frame: 12, shrink: 0) [
                            LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)
                        ]
                        Text (
                            text: ${ state.graph_focus_name().unwrap_or_default() },
                            grow: 1,
                            font_size: 13,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                                .with_overflow(TextOverflow::Ellipsis)
                        )
                    } else {
                        Text (
                            Route::Graph.title(),
                            font_size: 13,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                                .with_overflow(TextOverflow::Ellipsis)
                        )
                    }
                }
            }
        }
    }
}

#[compose]
fn actions_zone(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Row (gap: 4, align: AlignItems::Center, shrink: 0) [PointerFocus::Preserve] {
            if ${ nav.is_empty() && state.toolbar_title_alpha() > 0 } {
                Button (style: PILL_BTN, size: ButtonSize::Custom)
                [toolbar_tooltip("回到今日", None), PointerFocus::Preserve] on Tap {
                    navigate_home(&bus, &state, &nav, &editor, &suggest, &prefs);
                } {
                    Row (gap: 5, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::Calendar, ColorToken::Primary)
                        ]
                        Text (
                            "回到今日",
                            font_size: 12,
                            text_color: ColorToken::Primary,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
            }

            if ${ matches!(nav.top(), Some(Route::Page(_))) && state.active_page().is_some() } {
                Row (gap: 4, align: AlignItems::Center, shrink: 0) {
                    if ${ state.active_page().is_some_and(|d| d.page.pinned) } {
                        Button (style: ICON_BTN, size: ButtonSize::Custom)
                        [toolbar_tooltip("取消置顶", None), PointerFocus::Preserve] on Tap {
                            if let Some(view) = state.active_page() {
                                bus.send(CoreCmd::TogglePagePin { page_name: view.page.name });
                            }
                        } {
                            View (frame: 17) [LucideIcon::new(Lucide::StarFilled, ColorToken::Tertiary)]
                        }
                    } else {
                        Button (style: ICON_BTN, size: ButtonSize::Custom)
                        [toolbar_tooltip("置顶页面", None), PointerFocus::Preserve] on Tap {
                            if let Some(view) = state.active_page() {
                                bus.send(CoreCmd::TogglePagePin { page_name: view.page.name });
                            }
                        } {
                            View (frame: 17) [LucideIcon::new(Lucide::Star, ColorToken::OnSurfaceVariant)]
                        }
                    }
                    menu_button(state.clone(), ToolbarMenu::Page, Lucide::Ellipsis, "更多")
                }
            }

            if ${ matches!(nav.top(), Some(Route::Graph)) } {
                graph_toolbar(state.clone())
            }

            if ${ !prefs.sidebar_open() && nav.top() != Some(Route::Search) } {
                Row (gap: 4, align: AlignItems::Center, shrink: 0) {
                    if ${
                        (nav.is_empty() && state.toolbar_title_alpha() > 0)
                            || (matches!(nav.top(), Some(Route::Page(_))) && state.active_page().is_some())
                            || matches!(nav.top(), Some(Route::Graph))
                    } {
                        toolbar_divider()
                    }
                    Button (style: ICON_BTN, size: ButtonSize::Custom)
                    [
                        toolbar_tooltip("搜索", Some(super::styles::search_shortcut_label())),
                        PointerFocus::Preserve
                    ] on Tap {
                        open_workspace_route(&bus, &nav, &editor, &suggest, Route::Search);
                    } {
                        View (frame: 17) [LucideIcon::new(Lucide::Search, ColorToken::OnSurfaceVariant)]
                    }
                }
            }
        }
    }
}

#[compose]
fn menu_label(icon: Lucide, title: &'static str, color: ColorToken) -> Entity {
    ui! {
        Row (width: Dimension::FULL, gap: 9, align: AlignItems::Center) {
            View (frame: 15, shrink: 0) [
                LucideIcon::new(
                    icon,
                    if color == ColorToken::Error {
                        ColorToken::Error
                    } else {
                        ColorToken::OnSurfaceVariant
                    }
                )
            ]
            Text (title, font_size: 13, text_color: color, paragraph: ParagraphStyle::label_start())
        }
    }
}

#[compose]
pub(super) fn toolbar_panel(
    menu: ToolbarMenu,
    anchor: Entity,
    state: model!(AppState),
) -> Entity {
    let popup = Popover::at_entity(anchor)
        .with_placement(Placement::BottomEnd)
        .with_offset(6);
    let width = match menu {
        ToolbarMenu::Page => 184,
        ToolbarMenu::Filters => 248,
        ToolbarMenu::Layout => 284,
    };
    ui! {
        Column (
            width: width,
            padding: (6, 6),
            gap: 2,
            bg_color: tokens::CANVAS,
            border: (tokens::HAIRLINE, 1),
            border_radius: 10
        ) [popup, HitTarget, PointerFocus::Preserve] on Popover::Dismissed {
            state.set_toolbar_menu(None);
        } {
            if menu == ToolbarMenu::Page {
                Column (width: Dimension::FULL, gap: 2) {
                    Button (style: MENU_ITEM, size: ButtonSize::Custom) on Tap {
                        state.set_toolbar_menu(None);
                        state.open_subpage_creator();
                    } {
                        menu_label(Lucide::Plus, "新建子页面", ColorToken::OnSurface)
                    }
                    if ${ state.can_manage_active_page() } {
                        Button (style: MENU_ITEM, size: ButtonSize::Custom) on Tap {
                            state.set_toolbar_menu(None);
                            state.open_page_settings();
                        } {
                            menu_label(Lucide::Settings, "页面管理", ColorToken::OnSurface)
                        }
                    }
                    if ${ state.active_page().is_some_and(|d| d.page.id > 0) } {
                        Divider (color: tokens::HAIRLINE)
                        Button (style: MENU_ITEM, size: ButtonSize::Custom) on Tap {
                            state.set_toolbar_menu(None);
                            if let Some(view) = state.active_page() {
                                state.request_delete_page(&view.page.name);
                            }
                        } {
                            menu_label(Lucide::Trash2, "删除页面", ColorToken::Error)
                        }
                    }
                }
            }
            if matches!(menu, ToolbarMenu::Filters | ToolbarMenu::Layout) {
                graph_panel(state.clone(), menu)
            }
        }
    }
}
