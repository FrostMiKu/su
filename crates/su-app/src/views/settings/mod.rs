mod appearance;
mod data;
mod shortcuts;
mod workspace;

use mirui::prelude::*;
use mirui::ui::widgets::tabbar::SelectionChanged as TabSelectionChanged;
use mirui::ui::widgets::{ParagraphStyle, Scrollbar, TabBar, TabContent};

use crate::bridge::CoreBus;
use crate::models::{AppState, UiPrefs};
use crate::theme::tokens;
use crate::views::settings::appearance::appearance_settings_tab;
use crate::views::settings::data::data_settings_tab;
use crate::views::settings::shortcuts::shortcuts_settings_tab;
use crate::views::settings::workspace::workspace_settings_tab;

/// Dedicated application Settings page organized into four focused tabs
/// (`外观与排版`, `工作区`, `数据与导出`, `快捷键`) using native MirUI `TabBar` + `TabContent`.
#[compose]
pub fn settings_page(
    bus: model!(CoreBus),
    state: model!(AppState),
    prefs: model!(UiPrefs),
) -> Entity {
    ui! {
        Column (
            grow: 1.0,
            width: Dimension::FULL,
            align: AlignItems::Center,
            padding: (32, 16),
            bg_color: tokens::CANVAS
        ) {
            Column (
                width: Dimension::FULL,
                max_width: ${ Dimension::px(prefs.content_max_width()) },
                grow: 1.0,
                gap: 16
            ) {
                // Page Title Header
                Column (width: Dimension::FULL, gap: 6, shrink: 0) {
                    Text (
                        "设置",
                        font_size: 24,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Text (
                        "个性化外观排版、工作区布局与本地数据导出",
                        font_size: 12,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }

                // Category TabBar
                Column (width: Dimension::FULL, gap: 0, shrink: 0) {
                    TabBar (
                        id: "su_settings_tabs",
                        width: Dimension::FULL,
                        height: 34,
                        count: 4,
                        selected: ${ state.settings_tab() },
                        indicator_color: ColorToken::Primary,
                        indicator_height: Fixed::from_int(2),
                        shrink: 0
                    ) {
                        Text (
                            "外观与排版",
                            grow: 1,
                            font_size: 13,
                            text_color: ${
                                if state.settings_tab() == 0 {
                                    ColorToken::Primary
                                } else {
                                    ColorToken::OnSurfaceVariant
                                }
                            },
                            paragraph: ParagraphStyle::label()
                        )
                        Text (
                            "工作区",
                            grow: 1,
                            font_size: 13,
                            text_color: ${
                                if state.settings_tab() == 1 {
                                    ColorToken::Primary
                                } else {
                                    ColorToken::OnSurfaceVariant
                                }
                            },
                            paragraph: ParagraphStyle::label()
                        )
                        Text (
                            "数据与导出",
                            grow: 1,
                            font_size: 13,
                            text_color: ${
                                if state.settings_tab() == 2 {
                                    ColorToken::Primary
                                } else {
                                    ColorToken::OnSurfaceVariant
                                }
                            },
                            paragraph: ParagraphStyle::label()
                        )
                        Text (
                            "快捷键",
                            grow: 1,
                            font_size: 13,
                            text_color: ${
                                if state.settings_tab() == 3 {
                                    ColorToken::Primary
                                } else {
                                    ColorToken::OnSurfaceVariant
                                }
                            },
                            paragraph: ParagraphStyle::label()
                        )
                    } on TabBar::SelectionChanged(|ev: event!(TabSelectionChanged)| {
                        state.set_settings_tab(ev.new);
                    })
                    Divider (color: tokens::HAIRLINE)
                }

                // Persistent Tab Content Stack
                Stack (width: Dimension::FULL, grow: 1.0) {
                    Scroll (
                        style: StylePreset::FILL,
                        padding: (0, 6)
                    ) [
                        TabContent { tab_bar: id("su_settings_tabs"), index: 0 },
                        Scrollbar::vertical(),
                    ] {
                        appearance_settings_tab(prefs.clone())
                    }

                    Scroll (
                        style: StylePreset::FILL,
                        padding: (0, 6)
                    ) [
                        TabContent { tab_bar: id("su_settings_tabs"), index: 1 },
                        Scrollbar::vertical(),
                    ] {
                        workspace_settings_tab(bus.clone(), state.clone(), prefs.clone())
                    }

                    Scroll (
                        style: StylePreset::FILL,
                        padding: (0, 6)
                    ) [
                        TabContent { tab_bar: id("su_settings_tabs"), index: 2 },
                        Scrollbar::vertical(),
                    ] {
                        data_settings_tab(bus.clone(), state.clone())
                    }

                    Scroll (
                        style: StylePreset::FILL,
                        padding: (0, 6)
                    ) [
                        TabContent { tab_bar: id("su_settings_tabs"), index: 3 },
                        Scrollbar::vertical(),
                    ] {
                        shortcuts_settings_tab()
                    }
                }
            }
        }
    }
}

/// Shared section title block inside a settings card.
#[compose]
pub(super) fn settings_card_header(title: &'static str, subtitle: &'static str) -> Entity {
    ui! {
        Column (width: Dimension::FULL, gap: 3, shrink: 0) {
            Text (
                title,
                font_size: 15,
                text_color: ColorToken::OnSurface,
                paragraph: ParagraphStyle::label_start()
            )
            Text (
                subtitle,
                font_size: 12,
                text_color: tokens::TEXT_FAINT,
                paragraph: ParagraphStyle::label_start()
            )
        }
    }
}

/// Shared two-line setting item description column (title + helper caption).
#[compose]
pub(super) fn setting_label_pair(title: &'static str, description: &'static str) -> Entity {
    ui! {
        Column (grow: 1.0, gap: 2, shrink: 1) {
            Text (
                title,
                font_size: 13,
                text_color: ColorToken::OnSurface,
                paragraph: ParagraphStyle::label_start()
            )
            Text (
                description,
                font_size: 11,
                text_color: tokens::TEXT_FAINT,
                paragraph: ParagraphStyle::label_start()
            )
        }
    }
}
