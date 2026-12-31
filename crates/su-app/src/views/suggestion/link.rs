use crate::bridge::accept_suggest_candidate;
use crate::models::{ActiveEditor, EditorSuggestion, SuggestionMenu};
use crate::theme::tokens;
use crate::views::styles::{PRIMARY_BTN, SUBTLE_BTN};
use crate::widgets::lucide::{Lucide, LucideIcon};
use mirui::prelude::*;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};
use su_core::model::SuggestMode;

#[compose]
pub fn link_list(editor: model!(ActiveEditor), suggest: model!(EditorSuggestion)) -> Entity {
    ui! {
        Column (width: Dimension::FULL, gap: 6) [PointerFocus::Preserve] {
            Row (
                width: Dimension::FULL,
                justify: JustifyContent::SpaceBetween,
                align: AlignItems::Center
            ) [PointerFocus::Preserve] {
                Text (
                    text: ${
                        if suggest.menu() == SuggestionMenu::Link(SuggestMode::Hashtag) {
                            format!("# 标签补全 · {}", suggest.query())
                        } else {
                            format!("[[ 双链补全 · {}", suggest.query())
                        }
                    },
                    font_size: 12,
                    text_color: ColorToken::Primary,
                    paragraph: ParagraphStyle::label_start()
                )
                Button (
                    style: SUBTLE_BTN,
                    height: 22,
                    padding: (6, 2),
                    size: ButtonSize::Compact
                ) [PointerFocus::Preserve] on Tap {
                    suggest.close();
                } {
                    View (frame: 12, shrink: 0) [
                        LucideIcon::new(Lucide::X, ColorToken::OnSurfaceVariant)
                    ]
                }
            }

            Divider (color: tokens::HAIRLINE)

            if ${ suggest.items().is_empty() } {
                Row (
                    width: Dimension::FULL,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    Text (
                        "暂无已有页面，可直接创建：",
                        font_size: 12,
                        text_color: ColorToken::OnSurfaceVariant,
                        paragraph: ParagraphStyle::label_start()
                    )
                    if ${ !suggest.query().trim().is_empty() } {
                        Button (
                            text: ${ format!("插入「{}」", suggest.query().trim()) },
                            style: PRIMARY_BTN,
                            size: ButtonSize::Compact
                        ) [PointerFocus::Preserve] on Tap {
                            let q = suggest.query().trim().to_string();
                            if !q.is_empty() {
                                let _ = accept_suggest_candidate(&editor, &suggest, &q);
                            }
                        }
                    }
                }
            } else {
                Column (width: Dimension::FULL, gap: 3) [PointerFocus::Preserve] {
                    walk ${ suggest.items().into_iter().enumerate().collect::<Vec<_>>() } with pair {
                        suggest_candidate_row(
                            pair.0,
                            pair.1,
                            editor.clone(),
                            suggest.clone(),
                        )
                    }
                }
            }
        }
    }
}

#[compose]
fn suggest_candidate_row(
    idx: usize,
    item: su_core::model::SuggestItem,
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
) -> Entity {
    let alias_hint = item
        .matched_alias
        .as_ref()
        .map(|a| format!(" ({a})"))
        .unwrap_or_default();
    let prefix = if suggest.menu() == SuggestionMenu::Link(SuggestMode::Hashtag) {
        "# "
    } else {
        ""
    };
    let label = format!("{prefix}{}{alias_hint}", item.page_name);
    let count_label = format!("{}", item.backlink_count);
    let target_name = item.page_name;

    ui! {
        Button (
            width: Dimension::FULL,
            height: 30,
            padding: (10, 4),
            justify: JustifyContent::SpaceBetween,
            align: AlignItems::Center,
            border_radius: 6,
            size: ButtonSize::Custom,
            normal_color: ${
                if idx == suggest.selected_idx() {
                    ColorToken::Primary
                } else {
                    tokens::CARD_BG
                }
            }
        ) [PointerFocus::Preserve] {
            Text (
                label,
                font_size: 13,
                text_color: ${
                    if idx == suggest.selected_idx() {
                        ColorToken::OnPrimary
                    } else {
                        ColorToken::OnSurface
                    }
                },
                paragraph: ParagraphStyle::label_start()
            )
            Text (
                count_label,
                font: FontToken::Mono,
                font_size: 11,
                text_color: ${
                    if idx == suggest.selected_idx() {
                        ColorToken::OnPrimary
                    } else {
                        tokens::TEXT_FAINT
                    }
                },
                paragraph: ParagraphStyle::label_end()
            )
        } on Tap {
            let _ = accept_suggest_candidate(&editor, &suggest, &target_name);
        }
    }
}
