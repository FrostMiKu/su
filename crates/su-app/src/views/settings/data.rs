use mirui::prelude::*;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, TextOverflow};
use su_core::model::CoreCmd;

use crate::bridge::CoreBus;
use crate::models::AppState;
use crate::theme::tokens;
use crate::views::settings::{setting_label_pair, settings_card_header};
use crate::views::styles::{DANGER_BTN, PRIMARY_BTN, SETTINGS_CARD, SUBTLE_BTN};
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Data & Export tab:
/// Workspace statistics summary, Markdown export trigger with destination path,
/// local storage directory overview, and sample notes seeding.
#[compose]
pub fn data_settings_tab(
    bus: model!(CoreBus),
    state: model!(AppState),
) -> Entity {
    let export_dir_for_cmd = bus.export_dir();
    let export_dir_display = export_dir_for_cmd.display().to_string();
    let data_dir_display = bus.data_dir().display().to_string();

    ui! {
        Column (width: Dimension::FULL, gap: 16, padding: (0, 6), shrink: 0) {
            // Card 1: Workspace Overview Metrics
            Column (style: SETTINGS_CARD, gap: 12) {
                settings_card_header("笔记概览", "当前本地工作区中的页面与日记统计")

                Row (width: Dimension::FULL, gap: 10) {
                    metric_tile(
                        "全部页面",
                        state.clone(),
                        MetricKind::Pages,
                    )
                    metric_tile(
                        "置顶页面",
                        state.clone(),
                        MetricKind::Pinned,
                    )
                    metric_tile(
                        "日期页面",
                        state.clone(),
                        MetricKind::Days,
                    )
                }
            }

            // Card 2: Markdown Export
            Column (style: SETTINGS_CARD, gap: 12) {
                Row (
                    width: Dimension::FULL,
                    gap: 14,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    setting_label_pair(
                        "导出 Markdown",
                        "将全部页面与笔记块按顺序导出为独立 Markdown 文件，便于归档与迁移"
                    )
                    Button (
                        style: PRIMARY_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        bus.send(CoreCmd::ExportMarkdown {
                            output_dir: export_dir_for_cmd.clone(),
                        });
                    } {
                        Row (gap: 6, align: AlignItems::Center) {
                            View (frame: 13, shrink: 0) [
                                LucideIcon::new(Lucide::Download, ColorToken::OnPrimary)
                            ]
                            Text (
                                "立即导出",
                                font_size: 12,
                                text_color: ColorToken::OnPrimary,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                    }
                }

                path_display_row("导出目录", export_dir_display)
            }

            // Card 3: Local Storage & Sample Notes
            Column (style: SETTINGS_CARD, gap: 14) {
                settings_card_header("本地存储与入门示例", "你的全部笔记始终保存在当前设备中")

                path_display_row("数据目录", data_dir_display)

                Divider (color: tokens::HAIRLINE)

                Row (
                    width: Dimension::FULL,
                    gap: 14,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    setting_label_pair(
                        "载入入门示例",
                        "创建一组包含 #TODO 项目管理、跨日期日程提醒与使用技巧的交互式教程笔记"
                    )
                    Button (
                        text: "载入示例",
                        style: SUBTLE_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        bus.send(CoreCmd::SeedDemoData);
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
                        "清空全部数据",
                        "清空入门示例与当前工作区中的全部页面和正文块，回到空白状态正式开始记录"
                    )
                    Button (
                        text: "清空全部数据",
                        style: DANGER_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
                        state.request_clear_all_data();
                    }
                }
            }

            View (width: Dimension::FULL, height: 24, shrink: 0)
        }
    }
}

#[derive(Clone, Copy)]
enum MetricKind {
    Pages,
    Pinned,
    Days,
}

#[compose]
fn metric_tile(label: &'static str, state: model!(AppState), kind: MetricKind) -> Entity {
    ui! {
        Column (
            grow: 1.0,
            padding: (14, 12),
            gap: 4,
            bg_color: tokens::CANVAS,
            border: (tokens::HAIRLINE, 1),
            border_radius: 9
        ) {
            Text (
                text: ${
                    match kind {
                        MetricKind::Pages => format!("{}", state.all_pages_len()),
                        MetricKind::Pinned => format!("{}", state.pinned_pages().len()),
                        MetricKind::Days => format!("{}", state.active_days_len()),
                    }
                },
                font: FontToken::Mono,
                font_size: 20,
                text_color: ColorToken::Primary,
                paragraph: ParagraphStyle::label_start()
            )
            Text (
                label,
                font_size: 11,
                text_color: tokens::TEXT_FAINT,
                paragraph: ParagraphStyle::label_start()
            )
        }
    }
}

#[compose]
fn path_display_row(label: &'static str, path_text: String) -> Entity {
    ui! {
        Row (
            width: Dimension::FULL,
            padding: (10, 8),
            gap: 8,
            align: AlignItems::Center,
            bg_color: tokens::CANVAS,
            border: (tokens::HAIRLINE, 1),
            border_radius: 8
        ) {
            View (frame: 13, shrink: 0) [
                LucideIcon::new(Lucide::Folder, tokens::TEXT_FAINT)
            ]
            Text (
                label,
                font_size: 11,
                text_color: tokens::TEXT_FAINT,
                paragraph: ParagraphStyle::label_start()
            )
            Text (
                path_text,
                grow: 1.0,
                font: FontToken::Mono,
                font_size: 11,
                text_color: ColorToken::OnSurfaceVariant,
                paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis)
            )
        }
    }
}
