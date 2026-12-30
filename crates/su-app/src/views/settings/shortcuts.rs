use mirui::prelude::*;
use mirui::ui::widgets::ParagraphStyle;

use crate::theme::tokens;
use crate::views::styles::{
    KBD_BADGE, SETTINGS_CARD, search_shortcut_label, settings_shortcut_label,
    sidebar_shortcut_label,
};
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Keyboard Shortcuts reference tab:
/// Clean grouped reference of active global navigation and block-editing shortcuts.
#[compose]
pub fn shortcuts_settings_tab() -> Entity {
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
                shortcut_row("插入页面双链", "[[ 或 【【")
                shortcut_row("插入多级标签", "# 或 ＃")
                shortcut_row("创建下一个笔记块", "Enter")
                shortcut_row("在当前笔记块内换行", "Shift+Enter")
                shortcut_row("跨笔记块移动光标", "↑ / ↓")
                shortcut_row("列表缩进与取消缩进", "Tab / Shift+Tab")
                shortcut_row("撤销与重做当前编辑", if cfg!(target_os = "macos") { "Cmd+Z / Cmd+Shift+Z" } else { "Ctrl+Z / Ctrl+Shift+Z" })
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
