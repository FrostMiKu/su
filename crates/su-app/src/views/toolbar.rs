use mirui::input::event::focus::FocusChanged;
use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::popover::{Placement, Popover};
use mirui::ui::widgets::{
    Button, ButtonSize, ParagraphStyle, Placeholder, TextDocument, TextEditing, TextOverflow,
};
use su_core::model::CoreCmd;

use super::{
    graph::{graph_panel, graph_toolbar},
    search::submit_new_page_input,
};
use crate::bridge::{CoreBus, navigate_back, navigate_home, open_page, open_workspace_route};
use crate::models::{
    ActiveEditor, AppState, LinkSuggest, Route, ToolbarMenu, UiPrefs, page_leaf_heading,
    page_parent_breadcrumbs,
};
use crate::theme::tokens;
use crate::widgets::block_editor::on_single_line_key;
use crate::widgets::lucide::{Lucide, LucideIcon};
use crate::window::{TOOLBAR_HEIGHT, ToolbarControl};

/// NavigationStack keeps previous documents mounted. Depth identifies the
/// scroll view that belongs to the active route, with the journal at depth zero.
#[mirui::component]
#[derive(Clone, Copy)]
pub struct DocumentScroll(pub usize);

#[mirui::component]
#[derive(Clone, Copy)]
struct ToolbarSearch {
    directory: bool,
}

const ICON: StylePreset<Button> = style!(
    frame: 32, shrink: 0, padding: 0, border_radius: 8,
    align: AlignItems::Center, justify: JustifyContent::Center,
    normal_color: ThemedColor::Token(tokens::CANVAS), pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE)
);

const MENU_ITEM: StylePreset<Button> = style!(
    width: Dimension::FULL, height: 30, padding: (10, 4), border_radius: 6,
    justify: JustifyContent::FlexStart, align: AlignItems::Center,
    normal_color: ThemedColor::Token(tokens::CANVAS), pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE)
);

#[compose]
pub fn sidebar_toggle(prefs: model!(UiPrefs), open: bool) -> Entity {
    ui! {
        Button (style: ICON, size: ButtonSize::Custom,
            normal_color: if open { tokens::SIDEBAR } else { tokens::CANVAS }
        ) [ToolbarControl::new("切换侧栏").shortcut(super::styles::sidebar_shortcut_label()), PointerFocus::Preserve] on Tap {
            prefs.toggle_sidebar();
        } {
            View (frame: 21) [LucideIcon::new(Lucide::PanelLeft, ColorToken::OnSurfaceVariant)]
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
        Button (style: ICON, size: ButtonSize::Custom,
            normal_color: ${ if state.toolbar_menu().is_some_and(|(m, _)| m == menu) { tokens::NAV_ACTIVE } else { tokens::CANVAS } }
        ) [ToolbarControl::new(label), PointerFocus::Preserve] {
            LucideIcon (frame: 20, icon: icon, color: ${
                if menu == ToolbarMenu::Filters && (!state.graph_journals() || !state.graph_isolated()) {
                    ThemedColor::from(ColorToken::Primary)
                } else {
                    ThemedColor::from(ColorToken::OnSurfaceVariant)
                }
            })
        } on Tap(|node: entity!()| {
            state.set_toolbar_menu(Some((menu, node)));
        })
    }
}

#[compose]
pub(super) fn workspace_toolbar(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Row (width: Dimension::FULL, height: TOOLBAR_HEIGHT, padding: (12, 0), gap: 2,
            shrink: 0, align: AlignItems::Center, bg_color: tokens::CANVAS
        ) {
            if ${ !prefs.sidebar_open() } {
                if cfg!(target_os = "macos") { View (width: 76, shrink: 0) }
                sidebar_toggle(prefs.clone(), false)
                View (width: 1, height: 16, bg_color: tokens::HAIRLINE, shrink: 0)
            }
            if ${ !nav.is_empty() } {
                Button (style: ICON, size: ButtonSize::Custom)
                [ToolbarControl::new("返回"), PointerFocus::Preserve] on Tap {
                    navigate_back(&bus, &state, &nav, &editor, &suggest, &prefs);
                } {
                    View (frame: 21) [LucideIcon::new(Lucide::ChevronLeft, ColorToken::OnSurfaceVariant)]
                }
            }
            Button (style: ICON, size: ButtonSize::Custom)
            [ToolbarControl::new("回到今日"), PointerFocus::Preserve] on Tap {
                navigate_home(&bus, &state, &nav, &editor, &suggest, &prefs);
            } {
                View (frame: 19) [LucideIcon::new(Lucide::Calendar, ColorToken::OnSurfaceVariant)]
            }

            Row (grow: 1, gap: 2, padding: (6, 0), align: AlignItems::Center,
                clip_children: true
            ) [PointerFocus::Preserve] {
                if ${ matches!(nav.top(), Some(Route::Page(_))) } {
                    Row (grow: 1, align: AlignItems::Center, clip_children: true) {
                        walk ${
                            let name = state.active_page().map(|d| d.page.name)
                                .or_else(|| nav.top().map(|r| r.title().to_string())).unwrap_or_default();
                            page_parent_breadcrumbs(&name)
                        } with crumb by crumb.1.clone() {
                            Button (height: 28, padding: (5, 0), border_radius: 6, size: ButtonSize::Custom,
                                align: AlignItems::Center, justify: JustifyContent::Center,
                                normal_color: ThemedColor::Token(tokens::CANVAS), pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE)
                            ) [ToolbarControl::new("打开父页面")] on Tap {
                                open_page(&bus, &nav, &editor, &suggest, crumb.1.clone());
                            } {
                                Text (crumb.0.clone(), font_size: 13, text_color: ColorToken::OnSurfaceVariant,
                                    paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis))
                            }
                            View (frame: 12, shrink: 0) [LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)]
                        }
                        if ${ state.toolbar_title_color().a > 0 } {
                            Text (text: ${ state.active_page().map(|d| page_leaf_heading(&d.page.name, d.page.journal_day)).unwrap_or_default() },
                                grow: 1, font_size: 13, text_color: ${ state.toolbar_title_color() },
                                paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis))
                        }
                    }
                }
                if ${ matches!(nav.top(), Some(Route::Graph | Route::AllPages)) } {
                    Text (text: ${ nav.top().map(|r| r.title().to_string()).unwrap_or_default() },
                        font_size: 14, grow: 1, text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis))
                }
            }

            if ${ !prefs.sidebar_open() && !matches!(nav.top(), Some(Route::Search | Route::Graph | Route::AllPages)) } {
                Button (style: ICON, size: ButtonSize::Custom) [ToolbarControl::new("搜索").shortcut(super::styles::search_shortcut_label())]
                on Tap { open_workspace_route(&bus, &nav, &editor, &suggest, Route::Search); } {
                    View (frame: 18) [LucideIcon::new(Lucide::Search, ColorToken::OnSurfaceVariant)]
                }
            }
            if ${ nav.is_empty() } {
                menu_button(state.clone(), ToolbarMenu::Journal, Lucide::Ellipsis, "更多")
            }
            if ${ matches!(nav.top(), Some(Route::Page(_))) && state.active_page().is_some() } {
                Button (style: ICON, size: ButtonSize::Custom)
                [ToolbarControl::new("切换置顶"), PointerFocus::Preserve] on Tap {
                    if let Some(view) = state.active_page() {
                        bus.send(CoreCmd::TogglePagePin { page_name: view.page.name });
                    }
                } {
                    if ${ state.active_page().is_some_and(|d| d.page.pinned) } {
                        View (frame: 19) [LucideIcon::new(Lucide::StarFilled, ColorToken::Tertiary)]
                    } else {
                        View (frame: 19) [LucideIcon::new(Lucide::Star, ColorToken::OnSurfaceVariant)]
                    }
                }
                menu_button(state.clone(), ToolbarMenu::Page, Lucide::Ellipsis, "更多")
            }
            if ${ matches!(nav.top(), Some(Route::Graph)) && state.graph_focus().is_none() } {
                search_field(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone(), false)
            }
            if ${ matches!(nav.top(), Some(Route::Graph)) } {
                graph_toolbar(state.clone())
            }
            if ${ matches!(nav.top(), Some(Route::AllPages)) } {
                search_field(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone(), true)
            }
        }
    }
}

#[compose]
fn search_field(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
    directory: bool,
) -> Entity {
    let focused = Signal::new(false);
    let focus_border = focused.clone();
    let (doc, placeholder) = if directory {
        (state.new_page_input(), "搜索或新建页面")
    } else {
        (state.graph_query(), "搜索页面")
    };
    ui! {
        Row (gap: 4, align: AlignItems::Center) {
            Row (width: 210, height: 30, padding: (8, 1), gap: 6, align: AlignItems::Center,
                bg_color: ColorToken::SurfaceVariant, border_radius: 9,
                border_width: 1, border_color: ${ if focus_border.get() { ColorToken::Primary } else { ColorToken::SurfaceVariant } }
            ) [ToolbarControl::new(placeholder)] {
                View (frame: 15, shrink: 0) [LucideIcon::new(Lucide::Search, ColorToken::OnSurfaceVariant)]
                TextInput (grow: 1, height: 26, padding: (1, 2), font_size: 13,
                    bg_color: ColorToken::SurfaceVariant, focus_border_color: Color::rgba(0, 0, 0, 0))
                [ToolbarSearch { directory }, TextEditing::new(doc.clone()), TextInputCaret::new(), Placeholder::new(placeholder)]
                on FocusChanged(|ev: event!(FocusChanged)| { focused.set(ev.focused); })
                on Key(on_single_line_key::callback(doc.clone()))
                on TextEditing::Submitted {
                    if directory { submit_new_page_input(&bus, &state, &editor, &suggest, &nav); }
                }
                clear_search(doc.clone())
            }
            if directory {
                Button (style: ICON, size: ButtonSize::Custom) [ToolbarControl::new("新建或打开页面")] {
                    View (frame: 20) [LucideIcon::new(Lucide::Plus, ColorToken::OnSurfaceVariant)]
                } on Tap(|inputs: query!(Entity, ToolbarSearch), commands: commands!()| {
                    if state.new_page_input().read(|s| s.trim().is_empty()) {
                        if let Some((entity, _)) = inputs.into_iter().find(|(_, field)| field.directory) { commands.focus(entity); }
                    } else {
                        submit_new_page_input(&bus, &state, &editor, &suggest, &nav);
                    }
                })
            }
        }
    }
}

#[compose]
fn clear_search(doc: model!(TextDocument)) -> Entity {
    ui! {
        View (shrink: 0) {
            if ${ let _ = doc.revision(); doc.read(|s| !s.is_empty()) } {
                Button (frame: 20, size: ButtonSize::Custom, normal_color: ColorToken::SurfaceVariant,
                    padding: 0, align: AlignItems::Center, justify: JustifyContent::Center)
                [PointerFocus::Preserve] on Tap { let _ = doc.set_text(""); } {
                    View (frame: 12) [LucideIcon::new(Lucide::X, ColorToken::OnSurfaceVariant)]
                }
            }
        }
    }
}

#[compose]
fn menu_label(icon: Lucide, title: &'static str) -> Entity {
    ui! {
        Row (width: Dimension::FULL, gap: 9, align: AlignItems::Center) {
            View (frame: 15, shrink: 0) [LucideIcon::new(icon, ColorToken::OnSurfaceVariant)]
            Text (title, font_size: 13, text_color: ColorToken::OnSurface)
        }
    }
}

#[compose]
pub(super) fn toolbar_panel(
    menu: ToolbarMenu,
    anchor: Entity,
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let popup = Popover::at_entity(anchor)
        .with_placement(Placement::BottomEnd)
        .with_offset(6);
    ui! {
        Column (width: if menu == ToolbarMenu::Layout { 284 } else { 170 },
            padding: (6,6), gap: 2, bg_color: tokens::CANVAS,
            border: (tokens::HAIRLINE, 1), border_radius: 10
        ) [popup, HitTarget, PointerFocus::Preserve] on Popover::Dismissed {
            state.set_toolbar_menu(None);
        } {
            if menu == ToolbarMenu::Page {
                Column (width: Dimension::FULL, gap: 2) {
                    Button (style: MENU_ITEM, size: ButtonSize::Custom) on Tap {
                        state.set_toolbar_menu(None);
                        state.toggle_subpage_creator();
                        if state.subpage_creator_open() { state.set_scroll_to_top(true); }
                    } {
                        menu_label(Lucide::Plus, if state.subpage_creator_open() { "收起子页面创建" } else { "新建子页面" })
                    }
                    if ${ state.active_page().is_some_and(|d| d.page.id > 0) } {
                        Button (style: MENU_ITEM, size: ButtonSize::Custom) on Tap {
                            state.set_toolbar_menu(None);
                            state.toggle_page_settings();
                            if state.page_settings_open() { state.set_scroll_to_top(true); }
                        } {
                            menu_label(Lucide::Settings, if state.page_settings_open() { "收起管理" } else { "页面管理" })
                        }
                    }
                }
            }
            if menu == ToolbarMenu::Journal {
                Button (style: MENU_ITEM, size: ButtonSize::Custom) on Tap {
                    state.set_toolbar_menu(None);
                    open_workspace_route(&bus, &nav, &editor, &suggest, Route::Graph);
                } {
                    menu_label(Lucide::Share2, Route::Graph.title())
                }
                Button (style: MENU_ITEM, size: ButtonSize::Custom) on Tap {
                    state.set_toolbar_menu(None);
                    open_workspace_route(&bus, &nav, &editor, &suggest, Route::AllPages);
                } {
                    menu_label(Lucide::Files, Route::AllPages.title())
                }
                Divider (color: tokens::HAIRLINE)
                Button (style: MENU_ITEM, size: ButtonSize::Custom) on Tap {
                    state.set_toolbar_menu(None);
                    open_workspace_route(&bus, &nav, &editor, &suggest, Route::Settings);
                } {
                    menu_label(Lucide::Settings, Route::Settings.title())
                }
            }
            if matches!(menu, ToolbarMenu::Filters | ToolbarMenu::Layout) {
                graph_panel(state.clone(), menu)
            }
        }
    }
}
