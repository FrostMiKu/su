mod tabs;

use std::path::PathBuf;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::tabbar::SelectionChanged as TabSelectionChanged;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Switch, TabBar};
use su_core::model::{CoreCmd, today_journal_day};

use crate::bridge::{CoreBus, flush_and_exit_editor};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::sidebar::tabs::{
    calendar_days_tab, on_this_day_tab, tag_tree_tab, today_pages_tab,
};
use crate::views::styles::{SIDEBAR_FOOTER_BTN, SIDEBAR_NAV_BTN, SIDEBAR_SEARCH_BTN};

/// Logseq-style left navigation rail: brand, quick search, primary nav,
/// contextual index tabs (Tags / Today / On This Day / Calendar), and quiet footer tools.
#[compose]
pub fn sidebar_panel(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    export_dir: PathBuf,
) -> Entity {
    ui! {
        Column (
            width: Dimension::FULL,
            height: Dimension::FULL,
            padding: (14, 14),
            gap: 12,
            bg_color: tokens::SIDEBAR
        ) {
            // Brand header
            Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, align: AlignItems::Center, padding: (4, 2)) {
                Row (gap: 8, align: AlignItems::Center) {
                    Text (
                        "溯",
                        font_size: 20,
                        text_color: ColorToken::Primary,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Text (
                        "Su · 双链笔记",
                        font_size: 12,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
            }

            // Native Button Search Trigger (Cmd/Ctrl + K)
            Button (
                text: "搜索页面、笔记块…  ⌘K",
                style: SIDEBAR_SEARCH_BTN,
                size: ButtonSize::Custom
            ) on Tap {
                flush_and_exit_editor(&bus, &editor, &suggest);
                let _ = nav.push(Route::Search);
            }

            // Primary Workspace Navigation (native Buttons + StylePreset)
            Column (width: Dimension::FULL, gap: 2, shrink: 0) {
                Button (
                    text: "●  今日日记",
                    style: SIDEBAR_NAV_BTN,
                    size: ButtonSize::Custom,
                    normal_color: ${
                        if nav.is_empty() {
                            tokens::NAV_ACTIVE
                        } else {
                            tokens::SIDEBAR
                        }
                    },
                    text_color: ${
                        if nav.is_empty() {
                            ColorToken::Primary
                        } else {
                            ColorToken::OnSurface
                        }
                    }
                ) on Tap {
                    flush_and_exit_editor(&bus, &editor, &suggest);
                    let _ = nav.clear();
                    bus.send(CoreCmd::LoadJournalStream { limit_days: 14 });
                    bus.send(CoreCmd::LoadSidebarData {
                        focus_day: today_journal_day(),
                    });
                }

                Button (
                    text: ${ format!("○  全部页面 ({})", state.all_pages_len()) },
                    style: SIDEBAR_NAV_BTN,
                    size: ButtonSize::Custom
                ) on Tap {
                    flush_and_exit_editor(&bus, &editor, &suggest);
                    let _ = nav.push(Route::AllPages);
                }

                if ${ !state.recent_refactors().is_empty() } {
                    Button (
                        text: "↺  撤销上次重构",
                        style: SIDEBAR_NAV_BTN,
                        height: 30,
                        font_size: 12,
                        size: ButtonSize::Custom,
                        text_color: ColorToken::Tertiary
                    ) on Tap {
                        bus.send(CoreCmd::UndoRefactor { log_id: None });
                    }
                }
            }

            Divider (color: tokens::HAIRLINE)

            // Native animated TabBar (Tags / Today / On This Day / Calendar)
            TabBar (
                id: "su_sidebar_tabs",
                width: Dimension::FULL,
                height: 30,
                count: 4,
                selected: ${ prefs.sidebar_tab() },
                indicator_color: ColorToken::Primary,
                indicator_height: Fixed::from_int(2),
                shrink: 0
            ) {
                Text ("标签", grow: 1.0, font_size: 12, text_color: ColorToken::OnSurface, paragraph: ParagraphStyle::label())
                Text ("今日", grow: 1.0, font_size: 12, text_color: ColorToken::OnSurface, paragraph: ParagraphStyle::label())
                Text ("往年", grow: 1.0, font_size: 12, text_color: ColorToken::OnSurface, paragraph: ParagraphStyle::label())
                Text ("日历", grow: 1.0, font_size: 12, text_color: ColorToken::OnSurface, paragraph: ParagraphStyle::label())
            } on TabBar::SelectionChanged(|ev: event!(TabSelectionChanged)| {
                prefs.set_sidebar_tab(ev.new);
            })

            match ${ prefs.sidebar_tab() } {
                0 => {
                    tag_tree_tab(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone())
                }
                1 => {
                    today_pages_tab(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone())
                }
                2 => {
                    on_this_day_tab(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone())
                }
                _ => {
                    calendar_days_tab(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone())
                }
            }

            // Quiet Bottom Utility Footer
            Divider (color: tokens::HAIRLINE)
            Row (
                width: Dimension::FULL,
                justify: JustifyContent::SpaceBetween,
                align: AlignItems::Center,
                shrink: 0
            ) [PointerFocus::Preserve] {
                Button (
                    text: "导出",
                    style: SIDEBAR_FOOTER_BTN,
                    size: ButtonSize::Compact
                ) on Tap {
                    bus.send(CoreCmd::ExportMarkdown {
                        output_dir: export_dir.clone(),
                    });
                }

                Row (gap: 2, align: AlignItems::Center) [PointerFocus::Preserve] {
                    Button (
                        text: "A-",
                        style: SIDEBAR_FOOTER_BTN,
                        font_size: 11,
                        size: ButtonSize::Compact
                    ) on Tap {
                        prefs.decrease_font_size();
                    }
                    Text (
                        text: ${ format!("{}", prefs.body_font_size()) },
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label()
                    )
                    Button (
                        text: "A+",
                        style: SIDEBAR_FOOTER_BTN,
                        font_size: 11,
                        size: ButtonSize::Compact
                    ) on Tap {
                        prefs.increase_font_size();
                    }
                }

                Row (gap: 6, align: AlignItems::Center) [PointerFocus::Preserve] {
                    Text (
                        "夜间",
                        font_size: 11,
                        text_color: ColorToken::OnSurfaceVariant,
                        paragraph: ParagraphStyle::label()
                    )
                    Switch (
                        width: 34,
                        height: 20,
                        on: ${ prefs.dark_mode() },
                        on_color: ColorToken::Primary,
                        off_color: tokens::THREAD
                    ) on Switch::Toggled {
                        prefs.toggle_theme();
                    }
                }
            }
        }
    }
}
