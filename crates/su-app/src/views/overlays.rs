use mirui::prelude::*;
use mirui::ui::widgets::popover::{AnchorTarget, DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};
use su_core::model::CoreCmd;

use crate::bridge::{CoreBus, accept_suggest_candidate};
use crate::models::{ActiveEditor, AppState, LinkSuggest};
use crate::theme::tokens;
use crate::views::styles::{BODY_PARAGRAPH, DANGER_BTN, PRIMARY_BTN, SUBTLE_BTN};

/// Dual-mode WikiLink (`[[`/`【【`) & Hashtag (`#`/`＃`) autocomplete popover card.
///
/// Annotated with `[PointerFocus::Preserve]` so clicking a candidate never steals focus
/// from the active `TextInput` or interrupts an active CJK IME session.
#[compose]
pub fn suggest_popover_card(editor: model!(ActiveEditor), suggest: model!(LinkSuggest)) -> Entity {
    let anchor = match editor.focused_editor_entity() {
        Some(target) => AnchorTarget::Caret(target),
        None => AnchorTarget::Point(Point {
            x: Fixed::from_int(284),
            y: Fixed::from_int(220),
        }),
    };
    let popover = Popover::new(anchor)
        .with_placement(Placement::BottomStart)
        .with_dismiss(DismissPolicy::PassThrough);

    ui! {
        View (
            width: 320,
            padding: (12, 10),
            bg_color: tokens::CANVAS,
            border: (ColorToken::Primary, 1),
            border_radius: 10
        ) [PointerFocus::Preserve, popover] on Popover::Dismissed {
            suggest.close();
        } {
            Column (width: Dimension::FULL, gap: 6) [PointerFocus::Preserve] {
                Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, align: AlignItems::Center) [PointerFocus::Preserve] {
                    Text (
                        text: ${
                            if suggest.mode_is_hashtag() {
                                format!("# 标签补全 · {}", suggest.query())
                            } else {
                                format!("[[ 双链补全 · {}", suggest.query())
                            }
                        },
                        font_size: 12,
                        text_color: ColorToken::Primary,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Button (text: "关闭", style: SUBTLE_BTN, size: ButtonSize::Compact) [PointerFocus::Preserve] on Tap {
                        suggest.close();
                    }
                }

                if ${ suggest.items().is_empty() } {
                    Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, align: AlignItems::Center) [PointerFocus::Preserve] {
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
                                    accept_suggest_candidate(&editor, &suggest, &q);
                                }
                            }
                        }
                    }
                } else {
                    Column (width: Dimension::FULL, gap: 3) [PointerFocus::Preserve] {
                        walk ${ suggest.items().into_iter().enumerate().collect::<Vec<_>>() } with pair {
                            Button (
                                text: {
                                    let alias_hint = pair
                                        .1
                                        .matched_alias
                                        .as_ref()
                                        .map(|a| format!(" (别名: {a})"))
                                        .unwrap_or_default();
                                    let prefix = if suggest.mode_is_hashtag() { "# " } else { "· " };
                                    format!(
                                        "{prefix}{}{alias_hint}  · {}",
                                        pair.1.page_name,
                                        pair.1.backlink_count
                                    )
                                },
                                width: Dimension::FULL,
                                height: 30,
                                border_radius: 6,
                                font_size: 13,
                                size: ButtonSize::Compact,
                                normal_color: if pair.0 == suggest.selected_idx() {
                                    ColorToken::Primary
                                } else {
                                    tokens::CARD_BG
                                },
                                text_color: if pair.0 == suggest.selected_idx() {
                                    ColorToken::OnPrimary
                                } else {
                                    ColorToken::OnSurface
                                }
                            ) [PointerFocus::Preserve] on Tap {
                                accept_suggest_candidate(&editor, &suggest, &pair.1.page_name);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Global Refactor Preview Confirmation Dialog overlay.
#[compose]
pub fn refactor_modal_card(bus: model!(CoreBus), state: model!(AppState)) -> Entity {
    ui! {
        View (
            style: [StylePreset::OVERLAY, StylePreset::CENTER],
            bg_color: Color::rgba(15, 23, 42, 130)
        ) {
            Column (
                width: 440,
                padding: (22, 20),
                gap: 14,
                bg_color: tokens::CANVAS,
                border: (tokens::HAIRLINE, 1),
                border_radius: 12
            ) {
                Text (
                    "确认全局重构",
                    font_size: 18,
                    text_color: ColorToken::OnSurface,
                    paragraph: ParagraphStyle::label_start()
                )
                Text (
                    text: ${
                        state
                            .pending_refactor()
                            .map(|(_, p)| p.summary)
                            .unwrap_or_default()
                    },
                    width: Dimension::FULL,
                    font_size: 14,
                    text_color: ColorToken::OnSurface,
                    paragraph: BODY_PARAGRAPH
                )
                if ${
                    state
                        .pending_refactor()
                        .is_some_and(|(_, p)| p.is_collision)
                } {
                    Text (
                        "检测到同名目标页面：确认后将自动执行合并、迁移正文块与引用，并合并别名。",
                        width: Dimension::FULL,
                        font_size: 13,
                        text_color: ColorToken::Tertiary,
                        paragraph: BODY_PARAGRAPH
                    )
                }
                if ${
                    state
                        .pending_refactor()
                        .is_some_and(|(_, p)| !p.affected_children.is_empty())
                } {
                    Text (
                        text: ${
                            state
                                .pending_refactor()
                                .map(|(_, p)| format!("同步级联子标签：{}", p.affected_children.join("、")))
                                .unwrap_or_default()
                        },
                        width: Dimension::FULL,
                        font_size: 12,
                        text_color: ColorToken::OnSurfaceVariant,
                        paragraph: BODY_PARAGRAPH
                    )
                }

                Text (
                    "执行后可在底部提示条一键撤销全部改动。",
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_start()
                )

                Row (width: Dimension::FULL, justify: JustifyContent::FlexEnd, gap: 8) {
                    Button (text: "取消", style: SUBTLE_BTN) on Tap {
                        state.clear_pending_refactor();
                    }
                    Button (text: "确认执行", style: DANGER_BTN) on Tap {
                        if let Some((action, _)) = state.pending_refactor() {
                            state.clear_pending_refactor();
                            bus.send(CoreCmd::ExecuteRefactor { action });
                        }
                    }
                }
            }
        }
    }
}

/// 5-second Bottom Toast bar with explicit width & centered bottom placement (fixes collapsed text).
#[compose]
pub fn toast_banner(bus: model!(CoreBus), state: model!(AppState)) -> Entity {
    ui! {
        Row (
            position: Position::Absolute,
            left: @width { ((width - Fixed::from_int(360)) / 2).max(Fixed::from_int(16)) },
            top: @height { (height - Fixed::from_int(58)).max(Fixed::from_int(60)) },
            width: 360,
            height: 40,
            padding: (14, 6),
            gap: 10,
            justify: JustifyContent::SpaceBetween,
            align: AlignItems::Center,
            bg_color: ColorToken::OnSurface,
            border_radius: 10
        ) [PointerFocus::Preserve] {
            Text (
                text: ${ state.toast_message() },
                grow: 1.0,
                font_size: 13,
                text_color: tokens::CANVAS,
                paragraph: ParagraphStyle::label_start()
            )
            Row (gap: 6, align: AlignItems::Center, shrink: 0) [PointerFocus::Preserve] {
                if ${ state.toast_undo_log_id().is_some() } {
                    Button (
                        text: "撤销",
                        style: PRIMARY_BTN,
                        height: 26,
                        size: ButtonSize::Compact
                    ) [PointerFocus::Preserve] on Tap {
                        let log_id = state.toast_undo_log_id();
                        state.dismiss_toast();
                        bus.send(CoreCmd::UndoRefactor { log_id });
                    }
                }
                Button (
                    text: "×",
                    height: 24,
                    padding: (6, 2),
                    border_radius: 6,
                    font_size: 12,
                    size: ButtonSize::Compact,
                    normal_color: ColorToken::OnSurface,
                    text_color: tokens::CANVAS
                ) [PointerFocus::Preserve] on Tap {
                    state.dismiss_toast();
                }
            }
        }
    }
}
