pub mod journal;
pub mod markdown;
pub mod overlays;
pub mod page;
pub mod rich_text;
pub mod search;
pub mod settings;
pub mod sidebar;
pub mod styles;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::{CreatePage, NavigationPath, PageTransition};
use mirui::ui::widgets::split_pane::resolve_split;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, SplitDirection, SplitRatioChanged};

use crate::bridge::{
    CoreBus, navigate_back, navigate_home, open_workspace_route,
};
use crate::fonts::{FontHost, FontRole};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::journal::journal_page;
use crate::views::overlays::{
    danger_confirm_modal, page_context_menu_popover, refactor_modal_card,
    suggest_popover_card, toast_banner,
};
use crate::views::page::page_detail_view;
use crate::views::search::{all_pages_page, search_page};
use crate::views::settings::{font_picker_popover, settings_page};
use crate::views::sidebar::sidebar_panel;
use crate::views::styles::{CANVAS_HEADER, GHOST_BTN, KBD_BADGE, search_shortcut_label};
use crate::widgets::block_editor::block_action_menu_popover;
use crate::widgets::lucide::{Lucide, LucideIcon};

const SIDEBAR_DEFAULT_RATIO: f32 = 0.21;
const SIDEBAR_MIN_FIRST: i32 = 210;
const SIDEBAR_MIN_SECOND: i32 = 420;
const SIDEBAR_HANDLE_SIZE: i32 = 1;

/// Compute the exact first-pane width produced by MirUI's `SplitPane` solver so
/// standard flexbox matches `SplitPane` geometry on pass 0 without triggering
/// `SplitPane`'s fallback full-subtree re-layout and visual invalidation.
fn resolved_sidebar_pane_width(split_width: Fixed, ratio: Fixed) -> Dimension {
    if split_width <= Fixed::ZERO {
        return Dimension::px(SIDEBAR_MIN_FIRST);
    }
    let geom = resolve_split(
        Rect::new(Fixed::ZERO, Fixed::ZERO, split_width, Fixed::from_int(1)),
        SplitDirection::Horizontal,
        ratio,
        Fixed::from_int(SIDEBAR_MIN_FIRST),
        Fixed::from_int(SIDEBAR_MIN_SECOND),
        Fixed::from_int(SIDEBAR_HANDLE_SIZE),
        true,
        true,
        false,
    );
    Dimension::Px(geom.first.w)
}

/// Root workspace shell:
/// Persistent resizable `SplitPane` (left navigation & index rail + centered editorial canvas)
/// with native `NavigationStack` and contextual top strip.
#[compose]
pub fn app_shell(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) {
    let split_width = Signal::new(Fixed::from_int(1160));
    let split_width_for_pane = split_width.clone();
    ui! {
        Stack (
            style: StylePreset::FILL,
            bg_color: tokens::CANVAS,
            font_stack: prefs.ui_font_family().stack(FontRole::Ui),
            container: true
        ) [FontHost(FontRole::Ui)] {
            SplitPane (
                id: "su_workspace_split",
                style: StylePreset::FILL,
                orientation: SplitDirection::Horizontal,
                ratio: ${ prefs.sidebar_ratio() },
                default_ratio: Fixed::from_f32(SIDEBAR_DEFAULT_RATIO),
                min_first: SIDEBAR_MIN_FIRST,
                min_second: SIDEBAR_MIN_SECOND,
                handle_size: SIDEBAR_HANDLE_SIZE,
                handle_color: tokens::HAIRLINE,
                active_handle_color: ColorToken::Primary
            ) {
                View (
                    width: ${ resolved_sidebar_pane_width(split_width_for_pane.get(), prefs.sidebar_ratio()) },
                    shrink: 0,
                    height: Dimension::FULL,
                    visible: ${ prefs.sidebar_open() },
                    clip_children: true
                ) {
                    sidebar_panel(
                        bus.clone(),
                        state.clone(),
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                    )
                }

                Column (
                    grow: 1,
                    height: Dimension::FULL,
                    bg_color: tokens::CANVAS,
                    clip_children: true
                ) {
                    canvas_top_strip(
                        bus.clone(),
                        state.clone(),
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                    )

                    NavigationStack (
                        path: nav.clone(),
                        grow: 1,
                        width: Dimension::FULL,
                        transition: PageTransition::None
                    ) {
                        journal_page(
                            bus.clone(),
                            state.clone(),
                            editor.clone(),
                            suggest.clone(),
                            prefs.clone(),
                            nav.clone(),
                        )
                    } on CreatePage(create_route_page::callback(
                        bus.clone(),
                        state.clone(),
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                    ))
                }
            } on SizeChanged(|ev: event!(SizeChanged)| {
                split_width.set(ev.new.width);
            }) on SplitPane::RatioChanged(|ev: event!(SplitRatioChanged)| {
                prefs.set_sidebar_ratio(ev.new);
            })

            walk ${
                suggest
                    .open()
                    .then(|| editor.focused_editor_entity())
                    .into_iter()
                    .collect::<Vec<_>>()
            } with target by target.map(|e| (e.id, e.generation)) {
                suggest_popover_card(target, editor.clone(), suggest.clone())
            }
            walk ${ editor.block_menu_target().into_iter().collect::<Vec<_>>() } with target by target.0 {
                block_action_menu_popover(
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                )
            }
            walk ${ state.page_context_menu().into_iter().collect::<Vec<_>>() } with menu by menu.menu_seq {
                page_context_menu_popover(
                    menu,
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                    nav.clone(),
                )
            }
            walk ${ state.font_picker_target().into_iter().collect::<Vec<_>>() } with target by (target.0, target.1.id, target.1.generation) {
                font_picker_popover(target.0, target.1, state.clone(), prefs.clone())
            }
            if ${ state.pending_refactor().is_some() } {
                refactor_modal_card(bus.clone(), state.clone())
            }
            if ${ state.pending_danger().is_some() } {
                danger_confirm_modal(
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                )
            }
            if ${ state.toast_visible() } {
                toast_banner(bus.clone(), state.clone())
            }
        }
    };
}

#[event]
fn create_route_page(
    event: event!(CreatePage<Route>),
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    match event.route().clone() {
        Route::Page(name) => {
            ui! { page_detail_view(bus, state, editor, suggest, prefs, nav, name) }
        }
        Route::Search => {
            ui! { search_page(bus, state, editor, suggest, prefs, nav) }
        }
        Route::AllPages => {
            ui! { all_pages_page(bus, state, editor, suggest, prefs, nav) }
        }
        Route::Settings => {
            ui! { settings_page(bus, state, prefs) }
        }
    }
}

/// Quiet contextual workspace header with route breadcrumb and collapsed-sidebar quick actions.
#[compose]
fn canvas_top_strip(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Row (
            style: CANVAS_HEADER,
            justify: JustifyContent::SpaceBetween,
            align: AlignItems::Center
        ) {
            Row (gap: 8, align: AlignItems::Center) [PointerFocus::Preserve] {
                if ${ !prefs.sidebar_open() } {
                    Button (
                        style: GHOST_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        prefs.toggle_sidebar();
                    } {
                        Row (gap: 6, align: AlignItems::Center) {
                            View (frame: 15, shrink: 0) [
                                LucideIcon::new(Lucide::PanelLeft, ColorToken::OnSurfaceVariant)
                            ]
                            Text (
                                "展开侧栏",
                                font_size: 12,
                                text_color: ColorToken::OnSurfaceVariant,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                    }
                }

                if ${ !nav.is_empty() } {
                    Button (
                        style: GHOST_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        navigate_back(&bus, &state, &nav, &editor, &suggest, &prefs);
                    } {
                        Row (gap: 5, align: AlignItems::Center) {
                            View (frame: 14, shrink: 0) [
                                LucideIcon::new(Lucide::ArrowLeft, ColorToken::OnSurfaceVariant)
                            ]
                            Text (
                                "返回",
                                font_size: 12,
                                text_color: ColorToken::OnSurfaceVariant,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                    }
                }

                Text (
                    text: ${
                        match nav.top() {
                            None => "日记".to_string(),
                            Some(Route::Search) => "搜索".to_string(),
                            Some(Route::AllPages) => "全部页面".to_string(),
                            Some(Route::Settings) => "设置".to_string(),
                            Some(Route::Page(name)) => format!("页面 / {name}"),
                        }
                    },
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_start()
                )
            }

            Row (gap: 6, align: AlignItems::Center) [PointerFocus::Preserve] {
                if ${ !prefs.sidebar_open() } {
                    Button (
                        style: GHOST_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        open_workspace_route(&bus, &nav, &editor, &suggest, Route::Search);
                    } {
                        Row (gap: 6, align: AlignItems::Center) {
                            View (frame: 13, shrink: 0) [
                                LucideIcon::new(Lucide::Search, ColorToken::OnSurfaceVariant)
                            ]
                            Text (
                                "搜索",
                                font_size: 12,
                                text_color: ColorToken::OnSurfaceVariant,
                                paragraph: ParagraphStyle::label_start()
                            )
                            View (style: KBD_BADGE) {
                                Text (
                                    search_shortcut_label(),
                                    font: FontToken::Mono,
                                    font_size: 10,
                                    text_color: tokens::TEXT_FAINT,
                                    paragraph: ParagraphStyle::label()
                                )
                            }
                        }
                    }
                }

                if ${ !prefs.sidebar_open() && !matches!(nav.top(), Some(Route::Settings)) } {
                    Button (
                        style: GHOST_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        open_workspace_route(&bus, &nav, &editor, &suggest, Route::Settings);
                    } {
                        View (frame: 14, shrink: 0) [
                            LucideIcon::new(Lucide::Settings, ColorToken::OnSurfaceVariant)
                        ]
                    }
                }

                if ${ !nav.is_empty() } {
                    Button (
                        style: GHOST_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        navigate_home(&bus, &state, &nav, &editor, &suggest, &prefs);
                    } {
                        Row (gap: 5, align: AlignItems::Center) {
                            View (frame: 14, shrink: 0) [
                                LucideIcon::new(Lucide::Home, ColorToken::Primary)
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
            }
        }
    }
}
