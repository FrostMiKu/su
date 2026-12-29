pub mod journal;
pub mod markdown;
pub mod overlays;
pub mod page;
pub mod rich_text;
pub mod search;
pub mod sidebar;
pub mod styles;

use std::path::PathBuf;

use mirui::anim::SMOOTH;
use mirui::prelude::*;
use mirui::ui::widgets::navigation::{CreatePage, NavigationPath, PageTransition};
use mirui::ui::widgets::{ButtonSize, SplitDirection};
use su_core::model::{CoreCmd, today_journal_day};

use crate::bridge::{CoreBus, flush_and_exit_editor};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::journal::journal_page;
use crate::views::overlays::{refactor_modal_card, suggest_popover_card, toast_banner};
use crate::views::page::page_detail_view;
use crate::views::search::{all_pages_page, search_page};
use crate::views::sidebar::sidebar_panel;
use crate::views::styles::{CANVAS_HEADER, GHOST_BTN};

/// Root Logseq-inspired workspace shell:
/// Left navigation & index rail (`@width >= 820`) + pure centered writing canvas (`NavigationStack`).
#[compose]
pub fn app_shell(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    export_dir: PathBuf,
) {
    ui! {
        View (
            style: StylePreset::FILL,
            bg_color: tokens::CANVAS,
            container: true
        ) {
            SplitPane (
                id: "su_workspace_split",
                style: StylePreset::FILL,
                orientation: SplitDirection::Horizontal,
                ratio: Fixed::from_f32(0.22),
                default_ratio: Fixed::from_f32(0.22),
                min_first: 200,
                min_second: 420
            ) {
                View (
                    grow: 1.0,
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
                        export_dir.clone(),
                    )
                }

                Column (grow: 1.0, height: Dimension::FULL, bg_color: tokens::CANVAS) {
                    canvas_top_strip(
                        bus.clone(),
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                    )

                    NavigationStack (
                        path: nav.clone(),
                        grow: 1.0,
                        width: Dimension::FULL,
                        transition: PageTransition::slide(SMOOTH)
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
            }

            if ${ suggest.open() } {
                suggest_popover_card(editor.clone(), suggest.clone())
            }
            if ${ state.pending_refactor().is_some() } {
                refactor_modal_card(bus.clone(), state.clone())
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
            ui! { search_page(bus, state, editor, suggest, nav) }
        }
        Route::AllPages => {
            ui! { all_pages_page(bus, state, editor, suggest, nav) }
        }
    }
}

/// Minimal, whisper-quiet workspace strip above the writing canvas.
#[compose]
fn canvas_top_strip(
    bus: model!(CoreBus),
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
            Row (gap: 6, align: AlignItems::Center) [PointerFocus::Preserve] {
                Button (
                    text: ${ if prefs.sidebar_open() { "≡" } else { "≡ 侧栏" } },
                    style: GHOST_BTN,
                    size: ButtonSize::Compact
                ) on Tap {
                    prefs.toggle_sidebar();
                }

                if ${ !nav.is_empty() } {
                    Button (
                        text: "← 返回",
                        style: GHOST_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        let _ = nav.pop();
                    }
                }
            }

            if ${ !nav.is_empty() } {
                Button (
                    text: "回到今日",
                    style: GHOST_BTN,
                    size: ButtonSize::Compact
                ) [PointerFocus::Preserve] on Tap {
                    flush_and_exit_editor(&bus, &editor, &suggest);
                    let _ = nav.clear();
                    bus.send(CoreCmd::LoadJournalStream { limit_days: 14 });
                    bus.send(CoreCmd::LoadSidebarData {
                        focus_day: today_journal_day(),
                    });
                }
            }
        }
    }
}
