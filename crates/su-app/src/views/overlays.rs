use mirui::prelude::*;
use mirui::ui::widgets::popover::{AnchorTarget, DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ButtonSize, DropShadow, ParagraphStyle};
use su_core::model::CoreCmd;

use crate::bridge::{CoreBus, accept_suggest_candidate};
use crate::models::{ActiveEditor, AppState, LinkSuggest};
use crate::theme::tokens;
use crate::views::styles::{BODY_PARAGRAPH, DANGER_BTN, PRIMARY_BTN, SUBTLE_BTN};
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Dual-mode WikiLink (`[[`/`【【`) & Hashtag (`#`/`＃`) autocomplete popover card.
///
/// Annotated with `[PointerFocus::Preserve]` so clicking a candidate never steals focus
/// from the active `TextInput` or interrupts an active CJK IME session.
#[compose]
pub fn suggest_popover_card(
    anchor_entity: Option<Entity>,
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
) -> Entity {
    let anchor = match anchor_entity {
        Some(target) => AnchorTarget::Caret(target),
        None => AnchorTarget::Point(Point {
            x: Fixed::from_int(284),
            y: Fixed::from_int(220),
        }),
    };
    let popover = Popover::new(anchor)
        .with_placement(Placement::BottomStart)
        .with_offset(Fixed::from_int(4))
        .with_dismiss(DismissPolicy::PassThrough);

    ui! {
        Stack (width: 332) [PointerFocus::Preserve, popover] on Popover::Dismissed {
            suggest.close();
        } {
            View [
                DropShadow::new(id("su_suggest_card"))
                    .with_blur_radius(14)
                    .with_offset(0, 6)
                    .with_opacity(72)
            ]

            View (
                id: "su_suggest_card",
                width: Dimension::FULL,
                padding: (12, 10),
                bg_color: tokens::CANVAS,
                border: (tokens::HAIRLINE, 1),
                border_radius: 10
            ) [PointerFocus::Preserve] {
                Column (width: Dimension::FULL, gap: 6) [PointerFocus::Preserve] {
                    Row (
                        width: Dimension::FULL,
                        justify: JustifyContent::SpaceBetween,
                        align: AlignItems::Center
                    ) [PointerFocus::Preserve] {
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
    }
}

#[compose]
fn suggest_candidate_row(
    idx: usize,
    item: su_core::model::SuggestItem,
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
) -> Entity {
    let alias_hint = item
        .matched_alias
        .as_ref()
        .map(|a| format!(" ({a})"))
        .unwrap_or_default();
    let prefix = if suggest.mode_is_hashtag() { "# " } else { "" };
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

/// Global Refactor Preview Confirmation Dialog overlay with `DropShadow` elevation.
#[compose]
pub fn refactor_modal_card(bus: model!(CoreBus), state: model!(AppState)) -> Entity {
    ui! {
        View (
            style: [StylePreset::OVERLAY, StylePreset::CENTER],
            bg_color: Color::rgba(15, 20, 28, 128)
        ) {
            Stack (width: 452) {
                View [
                    DropShadow::new(id("su_refactor_dialog"))
                        .with_blur_radius(20)
                        .with_offset(0, 8)
                        .with_opacity(95)
                ]

                Column (
                    id: "su_refactor_dialog",
                    width: Dimension::FULL,
                    padding: (22, 20),
                    gap: 14,
                    bg_color: tokens::CANVAS,
                    border: (tokens::HAIRLINE, 1),
                    border_radius: 12
                ) {
                    Text (
                        "确认批量修改引用",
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
                        View (
                            width: Dimension::FULL,
                            padding: (12, 10),
                            bg_color: tokens::WARN_BG,
                            border: (ColorToken::Tertiary, 1),
                            border_radius: 8
                        ) {
                            Text (
                                "检测到同名目标页面：确认后将自动执行合并、迁移正文块与引用，并合并别名。",
                                width: Dimension::FULL,
                                font_size: 13,
                                text_color: ColorToken::Tertiary,
                                paragraph: BODY_PARAGRAPH
                            )
                        }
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
                                    .map(|(_, p)| format!("同时同步子页面标签：{}", p.affected_children.join("、")))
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
}

/// Elevated bottom Toast bar styled with MirUI's native `ToastTone` and `DropShadow`.
#[compose]
pub fn toast_banner(bus: model!(CoreBus), state: model!(AppState)) -> Entity {
    ui! {
        Stack (
            position: Position::Absolute,
            left: @width { ((width - Fixed::from_int(380)) / 2).max(Fixed::from_int(16)) },
            top: @height { (height - Fixed::from_int(76)).max(Fixed::from_int(60)) },
            width: 380,
            height: 42
        ) [PointerFocus::Preserve] {
            View [
                DropShadow::new(id("su_toast_surface"))
                    .with_blur_radius(14)
                    .with_offset(0, 5)
                    .with_opacity(84)
            ]

            Row (
                id: "su_toast_surface",
                width: Dimension::FULL,
                height: Dimension::FULL,
                padding: (14, 6),
                gap: 10,
                justify: JustifyContent::SpaceBetween,
                align: AlignItems::Center,
                bg_color: ColorToken::OnSurface,
                border_radius: 10
            ) [PointerFocus::Preserve] {
                Row (grow: 1, gap: 8, align: AlignItems::Center) {
                    View (
                        frame: (8, 8),
                        border_radius: 4,
                        bg_color: ${ state.toast_tone().accent_color() },
                        shrink: 0
                    )
                    Text (
                        text: ${ state.toast_message() },
                        grow: 1,
                        font_size: 13,
                        text_color: tokens::CANVAS,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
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
                        frame: (24, 24),
                        border_radius: 6,
                        size: ButtonSize::Custom,
                        justify: JustifyContent::Center,
                        align: AlignItems::Center,
                        normal_color: ColorToken::OnSurface,
                        pressed_color: ColorToken::OnSurfaceVariant
                    ) [PointerFocus::Preserve] on Tap {
                        state.dismiss_toast();
                    } {
                        View (frame: 12, shrink: 0) [
                            LucideIcon::new(Lucide::X, tokens::CANVAS)
                        ]
                    }
                }
            }
        }
    }
}
