mod tabs;

use std::path::PathBuf;

use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::slider::ValueChanged as SliderValueChanged;
use mirui::ui::widgets::tabbar::SelectionChanged as TabSelectionChanged;
use mirui::ui::widgets::{
    ButtonSize, ParagraphStyle, Slider, Switch, TabBar, TabContent,
};
use su_core::model::{CoreCmd, today_journal_day};

use crate::bridge::{CoreBus, flush_and_exit_editor};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::sidebar::tabs::{
    calendar_days_tab, on_this_day_tab, tag_tree_tab, today_pages_tab,
};
use crate::views::styles::{
    KBD_BADGE, SIDEBAR_FOOTER_BTN, SIDEBAR_NAV_BTN, SIDEBAR_SEARCH_BTN, search_shortcut_label,
};
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Left navigation & index rail:
/// Editorial brand mark, left-aligned search trigger with shortcut badge,
/// icon-led primary navigation, persistent `TabBar + TabContent` index views,
/// and a calm two-row utility footer with native `Slider` and `Switch`.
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
            // Editorial Brand Header
            Row (
                width: Dimension::FULL,
                justify: JustifyContent::SpaceBetween,
                align: AlignItems::Center,
                padding: (4, 2),
                shrink: 0
            ) {
                Row (gap: 8, align: AlignItems::Center) {
                    View (
                        frame: (26, 26),
                        justify: JustifyContent::Center,
                        align: AlignItems::Center,
                        bg_color: ColorToken::Primary,
                        border_radius: 7,
                        shrink: 0
                    ) {
                        Text (
                            "溯",
                            font_size: 15,
                            text_color: ColorToken::OnPrimary,
                            paragraph: ParagraphStyle::label()
                        )
                    }
                    Column (gap: 0) {
                        Text (
                            "Su",
                            font_size: 14,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            "双链笔记",
                            font_size: 10,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
            }

            // Left-aligned Search Trigger with Lucide Search icon & shortcut badge
            Button (
                style: SIDEBAR_SEARCH_BTN,
                size: ButtonSize::Custom
            ) on Tap {
                flush_and_exit_editor(&bus, &editor, &suggest);
                let _ = nav.push(Route::Search);
            } {
                Row (gap: 7, align: AlignItems::Center) {
                    View (frame: 13, shrink: 0) [
                        LucideIcon::new(Lucide::Search, tokens::TEXT_FAINT)
                    ]
                    Text (
                        "搜索页面、笔记块…",
                        font_size: 12,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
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

            // Primary Workspace Navigation (left-aligned Lucide Icon + Label + Count)
            Column (width: Dimension::FULL, gap: 3, shrink: 0) {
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
                    flush_and_exit_editor(&bus, &editor, &suggest);
                    let _ = nav.clear();
                    bus.send(CoreCmd::LoadJournalStream { limit_days: 14 });
                    bus.send(CoreCmd::LoadSidebarData {
                        focus_day: today_journal_day(),
                    });
                } {
                    Row (width: Dimension::FULL, gap: 9, align: AlignItems::Center) {
                        if ${ nav.is_empty() } {
                            View (frame: 15, shrink: 0) [
                                LucideIcon::new(Lucide::Calendar, ColorToken::Primary)
                            ]
                        } else {
                            View (frame: 15, shrink: 0) [
                                LucideIcon::new(Lucide::Calendar, ColorToken::OnSurfaceVariant)
                            ]
                        }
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
                        if matches!(nav.top(), Some(Route::AllPages)) {
                            tokens::NAV_ACTIVE
                        } else {
                            tokens::SIDEBAR
                        }
                    }
                ) on Tap {
                    flush_and_exit_editor(&bus, &editor, &suggest);
                    let _ = nav.push(Route::AllPages);
                } {
                    Row (width: Dimension::FULL, gap: 9, align: AlignItems::Center) {
                        if ${ matches!(nav.top(), Some(Route::AllPages)) } {
                            View (frame: 15, shrink: 0) [
                                LucideIcon::new(Lucide::Files, ColorToken::Primary)
                            ]
                        } else {
                            View (frame: 15, shrink: 0) [
                                LucideIcon::new(Lucide::Files, ColorToken::OnSurfaceVariant)
                            ]
                        }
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

                if ${ !state.recent_refactors().is_empty() } {
                    Button (
                        style: SIDEBAR_NAV_BTN,
                        height: 30,
                        size: ButtonSize::Custom
                    ) on Tap {
                        bus.send(CoreCmd::UndoRefactor { log_id: None });
                    } {
                        Row (width: Dimension::FULL, gap: 9, align: AlignItems::Center) {
                            View (frame: 14, shrink: 0) [
                                LucideIcon::new(Lucide::Undo2, ColorToken::Tertiary)
                            ]
                            Text (
                                "撤销上次重构",
                                grow: 1,
                                font_size: 12,
                                text_color: ColorToken::Tertiary,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                    }
                }
            }

            Divider (color: tokens::HAIRLINE)

            // Native animated TabBar paired with persistent TabContent pages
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
                Text (
                    "标签",
                    grow: 1,
                    font_size: 12,
                    text_color: ${
                        if prefs.sidebar_tab() == 0 {
                            ColorToken::Primary
                        } else {
                            ColorToken::OnSurfaceVariant
                        }
                    },
                    paragraph: ParagraphStyle::label()
                )
                Text (
                    "今日",
                    grow: 1,
                    font_size: 12,
                    text_color: ${
                        if prefs.sidebar_tab() == 1 {
                            ColorToken::Primary
                        } else {
                            ColorToken::OnSurfaceVariant
                        }
                    },
                    paragraph: ParagraphStyle::label()
                )
                Text (
                    "往年",
                    grow: 1,
                    font_size: 12,
                    text_color: ${
                        if prefs.sidebar_tab() == 2 {
                            ColorToken::Primary
                        } else {
                            ColorToken::OnSurfaceVariant
                        }
                    },
                    paragraph: ParagraphStyle::label()
                )
                Text (
                    "日历",
                    grow: 1,
                    font_size: 12,
                    text_color: ${
                        if prefs.sidebar_tab() == 3 {
                            ColorToken::Primary
                        } else {
                            ColorToken::OnSurfaceVariant
                        }
                    },
                    paragraph: ParagraphStyle::label()
                )
            } on TabBar::SelectionChanged(|ev: event!(TabSelectionChanged)| {
                prefs.set_sidebar_tab(ev.new);
            })

            Stack (width: Dimension::FULL, grow: 1) {
                View (style: StylePreset::FILL) [TabContent { tab_bar: id("su_sidebar_tabs"), index: 0 }] {
                    tag_tree_tab(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone())
                }
                View (style: StylePreset::FILL) [TabContent { tab_bar: id("su_sidebar_tabs"), index: 1 }] {
                    today_pages_tab(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone())
                }
                View (style: StylePreset::FILL) [TabContent { tab_bar: id("su_sidebar_tabs"), index: 2 }] {
                    on_this_day_tab(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone())
                }
                View (style: StylePreset::FILL) [TabContent { tab_bar: id("su_sidebar_tabs"), index: 3 }] {
                    calendar_days_tab(bus.clone(), state.clone(), editor.clone(), suggest.clone(), nav.clone())
                }
            }

            // Quiet Two-Row Utility Footer (Typography Slider + Export / Theme Switch)
            Divider (color: tokens::HAIRLINE)
            Column (width: Dimension::FULL, gap: 8, shrink: 0) [PointerFocus::Preserve] {
                Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center) [PointerFocus::Preserve] {
                    Text (
                        "字号",
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Slider (
                        min: 12,
                        max: 20,
                        value: ${ Fixed::from_int(i32::from(prefs.body_font_size())) },
                        grow: 1,
                        height: 12,
                        track_color: tokens::THREAD,
                        fill_color: ColorToken::Primary,
                        thumb_color: tokens::CANVAS
                    ) on Slider::ValueChanged(|ev: event!(SliderValueChanged)| {
                        prefs.set_body_font_size(ev.new.round().to_int().clamp(12, 20) as u16);
                    })
                    Text (
                        text: ${ format!("{}", prefs.body_font_size()) },
                        width: 18,
                        font: FontToken::Mono,
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_end()
                    )
                }

                Row (
                    width: Dimension::FULL,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    Button (
                        style: SIDEBAR_FOOTER_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        bus.send(CoreCmd::ExportMarkdown {
                            output_dir: export_dir.clone(),
                        });
                    } {
                        Row (gap: 5, align: AlignItems::Center) {
                            View (frame: 13, shrink: 0) [
                                LucideIcon::new(Lucide::Download, ColorToken::OnSurfaceVariant)
                            ]
                            Text (
                                "导出",
                                font_size: 12,
                                text_color: ColorToken::OnSurfaceVariant,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                    }

                    Row (gap: 6, align: AlignItems::Center) [PointerFocus::Preserve] {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::Moon, ColorToken::OnSurfaceVariant)
                        ]
                        Text (
                            "夜砚",
                            font_size: 11,
                            text_color: ColorToken::OnSurfaceVariant,
                            paragraph: ParagraphStyle::label()
                        )
                        Switch (
                            frame: (34, 20),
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
}
