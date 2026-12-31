use mirui::prelude::*;
use mirui::ui::widgets::ParagraphStyle;

use crate::theme::tokens;
use crate::views::styles::{
    KBD_BADGE, SETTINGS_CARD, exit_code_shortcut_label, search_shortcut_label,
    settings_shortcut_label, sidebar_shortcut_label,
};
use crate::widgets::block_editor::format::TOOLS;
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Keyboard Shortcuts reference tab:
/// Clean grouped reference of active global navigation and block-editing shortcuts.
#[compose]
pub fn shortcuts_settings_tab() -> Entity {
    let formats: Vec<_> = TOOLS
        .iter()
        .filter_map(|t| Some((t.label, t.shortcut?.2)))
        .collect();
    ui! {
        Column (width: Dimension::FULL, gap: 16, padding: (0, 6), shrink: 0) {
            Column (style: SETTINGS_CARD, gap: 10) {
                Row (gap: 8, align: AlignItems::Center) {
                    View (frame: 15, shrink: 0) [
                        LucideIcon::new(Lucide::Keyboard, ColorToken::Primary)
                    ]
                    Column (grow: 1.0, gap: 2) {
                        Text (
                            "全局导航",
                            font_size: 15,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            "随时在任意页面触发的核心快捷键",
                            font_size: 12,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
                Divider (color: tokens::HAIRLINE)
                shortcut_row("打开搜索", search_shortcut_label())
                shortcut_row("显示或隐藏侧边栏", sidebar_shortcut_label())
                shortcut_row("打开设置", settings_shortcut_label())
            }

            Column (style: SETTINGS_CARD, gap: 10) {
                Row (gap: 8, align: AlignItems::Center) {
                    View (frame: 15, shrink: 0) [
                        LucideIcon::new(Lucide::FileText, ColorToken::Secondary)
                    ]
                    Column (grow: 1.0, gap: 2) {
                        Text (
                            "笔记写作",
                            font_size: 15,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            "在日记与页面中流畅组织笔记块、双链与标签",
                            font_size: 12,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
                Divider (color: tokens::HAIRLINE)
                shortcut_row("打开快捷命令", "/ 或 ／")
                shortcut_row("选择快捷命令", "↑ / ↓")
                shortcut_row("执行快捷命令", "Enter 或 Tab")
                shortcut_row("关闭快捷命令并保留原文", "Esc")
                shortcut_row("选择日记日期", "/日期 或 /date")
                shortcut_row("选择本周六或周日", "/周末 或 /weekend")
                shortcut_row("插入相对日期", "/+3d 或 /两周后")
                shortcut_row("插入当前日期和时间", "/datetime")
                shortcut_row("插入页面双链", "[[ 或 【【")
                shortcut_row("插入多级标签", "# 或 ＃")
                shortcut_row("分段或续写列表、引用与代码", "Enter")
                shortcut_row("退出代码块", exit_code_shortcut_label())
                shortcut_row("段内换行", "Shift+Enter")
                shortcut_row("上下移动光标", "↑ / ↓")
                shortcut_row("扩展选区", "Shift+方向键")
                walk formats with item {
                    shortcut_row(item.0, item.1)
                }
                shortcut_row("收起浮动工具条并保留选区", "Esc")
                shortcut_row("列表与代码缩进，或切换表格单元格", "Tab / Shift+Tab")
                shortcut_row("撤销与重做页面编辑", if cfg!(target_os = "macos") { "Cmd+Z / Cmd+Shift+Z" } else { "Ctrl+Z / Ctrl+Shift+Z" })
            }

            View (width: Dimension::FULL, height: 24, shrink: 0)
        }
    }
}

#[compose]
fn shortcut_row(action: &'static str, keys: &'static str) -> Entity {
    ui! {
        Row (
            width: Dimension::FULL,
            padding: (2, 4),
            justify: JustifyContent::SpaceBetween,
            align: AlignItems::Center
        ) {
            Text (
                action,
                font_size: 13,
                text_color: ColorToken::OnSurface,
                paragraph: ParagraphStyle::label_start()
            )
            View (style: KBD_BADGE) {
                Text (
                    keys,
                    font: FontToken::Mono,
                    font_size: 11,
                    text_color: ColorToken::OnSurfaceVariant,
                    paragraph: ParagraphStyle::label()
                )
            }
        }
    }
}
