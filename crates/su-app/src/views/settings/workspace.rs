use mirui::prelude::*;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Switch};
use su_core::model::CoreCmd;

use crate::bridge::CoreBus;
use crate::models::{AppState, JOURNAL_DAYS_PRESETS, UiPrefs};
use crate::theme::tokens;
use crate::views::settings::{setting_label_pair, settings_card_header};
use crate::views::styles::{SETTINGS_CARD, SUBTLE_BTN};
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Workspace & Sidebar tab:
/// Controls left sidebar sections (`置顶页面`, `最近访问`, `标签`),
/// sidebar width reset, initial journal stream days, and recent batch-edit undo history.
#[compose]
pub fn workspace_settings_tab(
    bus: model!(CoreBus),
    state: model!(AppState),
    prefs: model!(UiPrefs),
) -> Entity {
    ui! {
        Column (width: Dimension::FULL, gap: 16, padding: (0, 6), shrink: 0) {
            // Card 1: Sidebar Sections & Layout
            Column (style: SETTINGS_CARD, gap: 14) {
                settings_card_header("左侧边栏", "控制侧边栏显示的导航分区与默认宽度")

                Row (
                    width: Dimension::FULL,
                    gap: 14,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    setting_label_pair(
                        "显示置顶页面",
                        "集中展示已置顶的常用页面"
                    )
                    Switch (
                        frame: (38, 22),
                        on: ${ prefs.show_pinned_in_sidebar() },
                        on_color: ColorToken::Primary,
                        off_color: tokens::THREAD
                    ) on Switch::Toggled {
                        prefs.toggle_show_pinned_in_sidebar();
                    }
                }

                Divider (color: tokens::HAIRLINE)

                Row (
                    width: Dimension::FULL,
                    gap: 14,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    setting_label_pair(
                        "显示最近访问",
                        "自动记录并快速回到最近打开过的页面"
                    )
                    Switch (
                        frame: (38, 22),
                        on: ${ prefs.show_recent_in_sidebar() },
                        on_color: ColorToken::Primary,
                        off_color: tokens::THREAD
                    ) on Switch::Toggled {
                        prefs.toggle_show_recent_in_sidebar();
                    }
                }

                Divider (color: tokens::HAIRLINE)

                Row (
                    width: Dimension::FULL,
                    gap: 14,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    setting_label_pair(
                        "显示标签",
                        "在侧边栏展示可展开的多级标签目录"
                    )
                    Switch (
                        frame: (38, 22),
                        on: ${ prefs.show_tags_in_sidebar() },
                        on_color: ColorToken::Primary,
                        off_color: tokens::THREAD
                    ) on Switch::Toggled {
                        prefs.toggle_show_tags_in_sidebar();
                    }
                }

                Divider (color: tokens::HAIRLINE)

                Row (
                    width: Dimension::FULL,
                    gap: 14,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    Column (grow: 1.0, gap: 2, shrink: 1) {
                        Text (
                            "侧边栏宽度",
                            font_size: 13,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            text: ${
                                format!(
                                    "拖拽中间分割线可随时调整，当前宽度占比 {}%",
                                    prefs.sidebar_ratio_permille() / 10
                                )
                            },
                            font_size: 11,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }

                    Button (
                        style: SUBTLE_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        prefs.reset_sidebar_ratio();
                    } {
                        Row (gap: 5, align: AlignItems::Center) {
                            View (frame: 12, shrink: 0) [
                                LucideIcon::new(Lucide::RotateCcw, ColorToken::OnSurfaceVariant)
                            ]
                            Text (
                                "恢复默认",
                                font_size: 12,
                                text_color: ColorToken::OnSurface,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                    }
                }
            }

            // Card 2: Journal Stream Preferences
            Column (style: SETTINGS_CARD, gap: 14) {
                settings_card_header("今日日记流", "控制进入今日日记时默认展示的历史天数")

                Row (
                    width: Dimension::FULL,
                    gap: 14,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    setting_label_pair("默认加载天数", "随时可在日记流底部继续加载更早日期")

                    Row (
                        padding: (3, 3),
                        gap: 3,
                        bg_color: tokens::CANVAS,
                        border: (tokens::HAIRLINE, 1),
                        border_radius: 8,
                        shrink: 0
                    ) {
                        journal_days_btn(0, "7 天", bus.clone(), prefs.clone())
                        journal_days_btn(1, "14 天", bus.clone(), prefs.clone())
                        journal_days_btn(2, "30 天", bus.clone(), prefs.clone())
                    }
                }
            }

            // Card 3: Recent Batch Edit Undo History
            Column (style: SETTINGS_CARD, gap: 12) {
                settings_card_header("最近批量修改", "页面重命名、合并或批量移除引用后可在此一键撤销")

                if ${ state.recent_refactors().is_empty() } {
                    View (
                        width: Dimension::FULL,
                        padding: (12, 10),
                        bg_color: tokens::CANVAS,
                        border: (tokens::HAIRLINE, 1),
                        border_radius: 8
                    ) {
                        Text (
                            "当前暂无批量修改记录。",
                            font_size: 12,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                } else {
                    Column (width: Dimension::FULL, gap: 6) {
                        walk ${ state.recent_refactors() } with entry by entry.id {
                            Row (
                                width: Dimension::FULL,
                                padding: (12, 9),
                                gap: 10,
                                justify: JustifyContent::SpaceBetween,
                                align: AlignItems::Center,
                                bg_color: tokens::CANVAS,
                                border: (tokens::HAIRLINE, 1),
                                border_radius: 8
                            ) {
                                Row (grow: 1.0, gap: 8, align: AlignItems::Center) {
                                    View (frame: 14, shrink: 0) [
                                        LucideIcon::new(Lucide::Undo2, ColorToken::Tertiary)
                                    ]
                                    Text (
                                        entry.summary.clone(),
                                        grow: 1.0,
                                        font_size: 12,
                                        text_color: ColorToken::OnSurface,
                                        paragraph: ParagraphStyle::label_start()
                                    )
                                }
                                Button (
                                    text: "撤销",
                                    style: SUBTLE_BTN,
                                    size: ButtonSize::Compact
                                ) [PointerFocus::Preserve] on Tap {
                                    bus.send(CoreCmd::UndoRefactor {
                                        log_id: Some(entry.id),
                                    });
                                }
                            }
                        }
                    }
                }
            }

            View (width: Dimension::FULL, height: 24, shrink: 0)
        }
    }
}

#[compose]
fn journal_days_btn(
    preset_index: u8,
    label: &'static str,
    bus: model!(CoreBus),
    prefs: model!(UiPrefs),
) -> Entity {
    let target_days = JOURNAL_DAYS_PRESETS[usize::from(preset_index)];
    ui! {
        Button (
            text: label,
            height: 26,
            padding: (10, 2),
            border_radius: 6,
            font_size: 12,
            size: ButtonSize::Custom,
            normal_color: ${
                if prefs.journal_days_preset_index() == preset_index {
                    ColorToken::Primary.into()
                } else {
                    ThemedColor::Token(tokens::CANVAS)
                }
            },
            pressed_color: tokens::NAV_ACTIVE,
            text_color: ${
                if prefs.journal_days_preset_index() == preset_index {
                    ColorToken::OnPrimary
                } else {
                    ColorToken::OnSurfaceVariant
                }
            }
        ) on Tap {
            prefs.set_journal_days_preset(preset_index);
            bus.send(CoreCmd::LoadJournalStream {
                limit_days: usize::from(target_days),
            });
        }
    }
}
