pub mod graph;
pub mod journal;
pub mod overlays;
pub mod page;
pub mod rich_text;
pub mod search;
mod selection;
pub mod settings;
pub mod sidebar;
pub mod styles;
pub(crate) mod suggestion;
pub mod toolbar;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::{CreatePage, NavigationPath, PageTransition};
use mirui::ui::widgets::split_pane::resolve_split;
use mirui::ui::widgets::{SplitDirection, SplitRatioChanged};

use crate::bridge::CoreBus;
use crate::fonts::{FontHost, FontRole};
use crate::models::{ActiveEditor, AppState, EditorSuggestion, SuggestionMenu, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::graph::graph_page;
use crate::views::journal::journal_page;
use crate::views::overlays::{
    danger_confirm_modal, page_context_menu_popover, refactor_modal_card, toast_banner,
};
use crate::views::page::{page_detail_view, page_management_modal, subpage_creator_modal};
use crate::views::search::{all_pages_page, search_page};
use selection::{hyperlink_form, selection_toolbar};
use crate::views::settings::{font_picker_popover, settings_page};
use crate::views::sidebar::sidebar_panel;
use crate::widgets::block_editor::{block_action_menu_popover, block_preview};
use suggestion::suggest_popover_card;
use toolbar::{toolbar_panel, workspace_toolbar};

const SIDEBAR_DEFAULT_RATIO: f32 = 0.21;
const SIDEBAR_MIN_FIRST: i32 = 210;
const SIDEBAR_MIN_SECOND: i32 = 420;
pub(crate) const SIDEBAR_HANDLE_SIZE: i32 = 1;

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

/// Persistent sidebar and workspace toolbar above the navigation stack.
#[compose]
pub fn app_shell(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    chrome: WindowChromeInsetsSignal,
) {
    let split_width = Signal::new(Fixed::from_int(1160));
    let split_width_for_pane = split_width.clone();
    ui! {
        Stack (
            style: StylePreset::FILL,
            bg_color: tokens::CANVAS,
            font_stack: prefs.ui_font_family().stack(FontRole::Ui)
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
                    workspace_toolbar(
                        bus.clone(),
                        state.clone(),
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                        chrome,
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

            walk ${ state.toolbar_menu().into_iter().collect::<Vec<_>>() } with popup by (popup.0, popup.1.id, popup.1.generation) {
                toolbar_panel(popup.0, popup.1, state.clone())
            }
            walk ${
                let editing_link = editor.hyperlink_form().is_some();
                editor.selection_anchor().map(|anchor| (anchor, editing_link)).into_iter().collect::<Vec<_>>()
            } with entry by (entry.0.bar, entry.1) {
                if entry.1 {
                    hyperlink_form(entry.0, editor.clone())
                } else {
                    selection_toolbar(entry.0, editor.clone())
                }
            }
            walk ${
                let menu = suggest.menu();
                (menu != SuggestionMenu::Closed)
                    .then(|| (editor.focused_editor_entity(), menu))
                    .into_iter().collect::<Vec<_>>()
            } with target by (target.0.map(|e| (e.id, e.generation)), target.1 == SuggestionMenu::Slash, target.1.calendar_date().is_some()) {
                suggest_popover_card(target.0, target.1, editor.clone(), suggest.clone())
            }
            walk ${ editor.block_menu_target().into_iter().collect::<Vec<_>>() } with target by target.0 {
                block_action_menu_popover(editor.clone())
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
            if ${ state.page_settings_open() && state.active_page().is_some_and(|d| d.page.id > 0) } {
                page_management_modal(
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                )
            }
            if ${ state.subpage_creator_open() && state.active_page().is_some() } {
                subpage_creator_modal(
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                    nav.clone(),
                )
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
            block_preview()
        }
    };
}

#[event]
fn create_route_page(
    event: event!(CreatePage<Route>),
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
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
        Route::Graph => {
            ui! { graph_page(bus, state, editor, suggest, nav) }
        }
        Route::Settings => {
            ui! { settings_page(bus, state, prefs) }
        }
    }
}
