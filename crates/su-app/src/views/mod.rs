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
use mirui::ui::icons::{ICON_ARROW_LEFT, ICON_CHEVRON_LEFT, ICON_CHEVRON_RIGHT, ICON_HOME};
use mirui::ui::widgets::navigation::{CreatePage, NavigationPath, PageTransition};
use mirui::ui::widgets::{
    ButtonSize, ParagraphStyle, SplitDirection, SplitRatioChanged,
};
use su_core::model::{CoreCmd, today_journal_day};

use crate::bridge::{CoreBus, flush_and_exit_editor};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::journal::journal_page;
use crate::views::overlays::{refactor_modal_card, suggest_popover_card, toast_banner};
use crate::views::page::page_detail_view;
use crate::views::search::{all_pages_page, search_page};
use crate::views::sidebar::sidebar_panel;
use crate::views::styles::{CANVAS_HEADER, GHOST_BTN, KBD_BADGE, search_shortcut_label};
use crate::widgets::block_editor::block_action_menu_popover;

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
    export_dir: PathBuf,
) {
    ui! {
        Stack (
            style: StylePreset::FILL,
            bg_color: tokens::CANVAS,
            container: true
        ) {
            SplitPane (
                id: "su_workspace_split",
                style: StylePreset::FILL,
                orientation: SplitDirection::Horizontal,
                ratio: ${ prefs.sidebar_ratio() },
                default_ratio: Fixed::from_f32(0.22),
                min_first: 210,
                min_second: 420,
                handle_size: 1,
                handle_color: tokens::HAIRLINE,
                active_handle_color: ColorToken::Primary
            ) {
                View (
                    grow: 1,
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

                Column (grow: 1, height: Dimension::FULL, bg_color: tokens::CANVAS) {
                    canvas_top_strip(
                        bus.clone(),
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                    )

                    NavigationStack (
                        path: nav.clone(),
                        grow: 1,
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
            } on SplitPane::RatioChanged(|ev: event!(SplitRatioChanged)| {
                prefs.set_sidebar_ratio(ev.new);
            })

            if ${ suggest.open() } {
                suggest_popover_card(editor.clone(), suggest.clone())
            }
            walk ${ editor.block_menu_target().into_iter().collect::<Vec<_>>() } with target by target.0 {
                block_action_menu_popover(
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                )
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

/// Quiet contextual workspace header with native `Icon` navigation and route breadcrumb.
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
            Row (gap: 8, align: AlignItems::Center) [PointerFocus::Preserve] {
                Button (
                    style: GHOST_BTN,
                    size: ButtonSize::Compact
                ) on Tap {
                    prefs.toggle_sidebar();
                } {
                    Row (gap: 5, align: AlignItems::Center) {
                        Icon (
                            path: ${
                                if prefs.sidebar_open() {
                                    ICON_CHEVRON_LEFT.path().clone()
                                } else {
                                    ICON_CHEVRON_RIGHT.path().clone()
                                }
                            },
                            frame: 13,
                            color: ColorToken::OnSurfaceVariant
                        )
                        if ${ !prefs.sidebar_open() } {
                            Text (
                                "侧栏",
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
                        let _ = nav.pop();
                    } {
                        Row (gap: 5, align: AlignItems::Center) {
                            Icon (
                                ICON_ARROW_LEFT,
                                frame: 13,
                                color: ColorToken::OnSurfaceVariant
                            )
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
                            None => "今日日记".to_string(),
                            Some(Route::Search) => "全文搜索".to_string(),
                            Some(Route::AllPages) => "全部页面".to_string(),
                            Some(Route::Page(name)) => format!("页面 / {name}"),
                        }
                    },
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_start()
                )
            }

            Row (gap: 8, align: AlignItems::Center) [PointerFocus::Preserve] {
                if ${ !prefs.sidebar_open() } {
                    Button (
                        style: GHOST_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        flush_and_exit_editor(&bus, &editor, &suggest);
                        let _ = nav.push(Route::Search);
                    } {
                        Row (gap: 6, align: AlignItems::Center) {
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

                if ${ !nav.is_empty() } {
                    Button (
                        style: GHOST_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        flush_and_exit_editor(&bus, &editor, &suggest);
                        let _ = nav.clear();
                        bus.send(CoreCmd::LoadJournalStream { limit_days: 14 });
                        bus.send(CoreCmd::LoadSidebarData {
                            focus_day: today_journal_day(),
                        });
                    } {
                        Row (gap: 5, align: AlignItems::Center) {
                            Icon (
                                ICON_HOME,
                                frame: 13,
                                color: ColorToken::Primary
                            )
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
