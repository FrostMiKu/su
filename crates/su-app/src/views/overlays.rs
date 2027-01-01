use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::popover::{AnchorTarget, DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};
use su_core::model::CoreCmd;

use crate::bridge::{CoreBus, flush_and_exit_editor, open_page};
use crate::models::{
    ActiveEditor, AppState, EditorSuggestion, PageContextMenu, PageContextSource, PendingDangerAction,
    Route,
};
use crate::theme::tokens;
use crate::views::styles::{BODY_PARAGRAPH, DANGER_BTN, PRIMARY_BTN, SUBTLE_BTN};
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Global Refactor Preview Confirmation Dialog overlay.
#[compose]
pub fn refactor_modal_card(bus: model!(CoreBus), state: model!(AppState)) -> Entity {
    ui! {
        View (
            style: [StylePreset::OVERLAY, StylePreset::CENTER],
            bg_color: Color::rgba(15, 20, 28, 128)
        ) [HitTarget] {
            Column (
                width: 452,
                padding: (22, 20),
                gap: 14,
                bg_color: tokens::CANVAS,
                border: (ColorToken::Outline, 1),
                border_radius: 12
            ) [HitTarget, FocusScope::modal()] {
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
                                "已存在同名页面，确认后将合并正文、引用和别名。",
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
                                    .map(|(_, p)| format!("同时同步子页面：{}", p.affected_children.join("、")))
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

/// Elevated bottom Toast bar styled with MirUI's native `ToastTone`.
#[compose]
pub fn toast_banner(bus: model!(CoreBus), state: model!(AppState)) -> Entity {
    ui! {
        Row (
            position: Position::Absolute,
            left: @parent.width { ((parent.width - Fixed::from_int(380)) / 2).max(Fixed::from_int(16)) },
            bottom: 34,
            width: 380,
            height: 42,
            padding: (14, 6),
            gap: 10,
            justify: JustifyContent::SpaceBetween,
            align: AlignItems::Center,
            bg_color: ColorToken::OnSurface,
            border: (ColorToken::Outline, 1),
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

/// Anchored right-click context menu for sidebar and page directory items.
#[compose]
pub fn page_context_menu_popover(
    menu: PageContextMenu,
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let page_name = menu.page_name.clone();
    let meta = state.find_page_meta(&page_name);
    let is_pinned = meta.is_some_and(|(_, pinned)| pinned);
    let can_delete = meta.is_some();

    let pin_name = page_name.clone();
    let recent_name = page_name.clone();
    let subpage_name = page_name.clone();
    let manage_name = page_name.clone();
    let delete_name = page_name.clone();

    let popover = Popover::new(AnchorTarget::Point(Point {
        x: menu.anchor_x,
        y: menu.anchor_y,
    }))
    .with_placement(Placement::BottomStart)
    .with_offset(Fixed::from_int(2))
    .with_dismiss(DismissPolicy::ConsumeOutsideClick);

    ui! {
        Column (
            width: 196,
            padding: (6, 6),
            gap: 2,
            bg_color: tokens::CANVAS,
            border: (ColorToken::Outline, 1),
            border_radius: 9
        ) [PointerFocus::Preserve, popover] on Popover::Dismissed {
            state.close_page_context_menu();
        } {
            if can_delete {
                Button (
                    width: Dimension::FULL,
                    height: 30,
                    padding: (8, 4),
                    justify: JustifyContent::FlexStart,
                    align: AlignItems::Center,
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::CARD_BG
                ) [PointerFocus::Preserve] on Tap {
                    state.close_page_context_menu();
                    bus.send(CoreCmd::TogglePagePin { page_name: pin_name.clone() });
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(
                                Lucide::Star,
                                if is_pinned {
                                    ThemedColor::from(ColorToken::Tertiary)
                                } else {
                                    ThemedColor::from(ColorToken::OnSurfaceVariant)
                                },
                            )
                        ]
                        Text (
                            if is_pinned { "取消置顶" } else { "置顶页面" },
                            font_size: 12,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
            }

            if menu.source == PageContextSource::SidebarRecent {
                Button (
                    width: Dimension::FULL,
                    height: 30,
                    padding: (8, 4),
                    justify: JustifyContent::FlexStart,
                    align: AlignItems::Center,
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::CARD_BG
                ) [PointerFocus::Preserve] on Tap {
                    state.close_page_context_menu();
                    state.remove_recent_page(&recent_name);
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::X, ColorToken::OnSurfaceVariant)
                        ]
                        Text (
                            "从最近访问移除",
                            font_size: 12,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
            }

            if can_delete {
                Button (
                    width: Dimension::FULL,
                    height: 30,
                    padding: (8, 4),
                    justify: JustifyContent::FlexStart,
                    align: AlignItems::Center,
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::CARD_BG
                ) [PointerFocus::Preserve] on Tap {
                    state.close_page_context_menu();
                    state.open_subpage_creator_for(&subpage_name);
                    open_page(&bus, &nav, &editor, &suggest, subpage_name.clone());
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::Plus, ColorToken::OnSurfaceVariant)
                        ]
                        Text (
                            "新建子页面",
                            font_size: 12,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
            }

            if can_delete {
                Button (
                    width: Dimension::FULL,
                    height: 30,
                    padding: (8, 4),
                    justify: JustifyContent::FlexStart,
                    align: AlignItems::Center,
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::CARD_BG
                ) [PointerFocus::Preserve] on Tap {
                    state.close_page_context_menu();
                    state.open_page_settings_for(&manage_name);
                    open_page(&bus, &nav, &editor, &suggest, manage_name.clone());
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::Settings, ColorToken::OnSurfaceVariant)
                        ]
                        Text (
                            "页面管理",
                            font_size: 12,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
            }

            if can_delete {
                Divider (color: tokens::HAIRLINE)
            }

            if can_delete {
                Button (
                    width: Dimension::FULL,
                    height: 30,
                    padding: (8, 4),
                    justify: JustifyContent::FlexStart,
                    align: AlignItems::Center,
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::CARD_BG
                ) [PointerFocus::Preserve] on Tap {
                    state.request_delete_page(&delete_name);
                } {
                    Row (gap: 8, align: AlignItems::Center) {
                        View (frame: 13, shrink: 0) [
                            LucideIcon::new(Lucide::Trash2, ColorToken::Error)
                        ]
                        Text (
                            "删除页面",
                            font_size: 12,
                            text_color: ColorToken::Error,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
            }
        }
    }
}

/// Confirmation dialog for permanent workspace / page deletions (`DeletePage`, `ClearAllData`).
#[compose]
pub fn danger_confirm_modal(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
) -> Entity {
    ui! {
        View (
            style: [StylePreset::OVERLAY, StylePreset::CENTER],
            bg_color: Color::rgba(15, 20, 28, 128)
        ) [HitTarget] {
            Column (
                width: ${ match state.pending_danger() {
                    Some(PendingDangerAction::DeletePage { .. }) => Dimension::px(320),
                    _ => Dimension::px(440),
                } },
                padding: (22, 20),
                gap: 14,
                bg_color: tokens::CANVAS,
                border: (ColorToken::Outline, 1),
                border_radius: 12
            ) [HitTarget, FocusScope::modal()] {
                Text (
                    text: ${
                        match state.pending_danger() {
                            Some(PendingDangerAction::DeletePage { .. }) => "将删除此页面",
                            Some(PendingDangerAction::ClearAllData { .. }) => "清空全部笔记数据",
                            None => "",
                        }
                    },
                    font_size: 18,
                    text_color: ColorToken::OnSurface,
                    paragraph: ParagraphStyle::label_start()
                )

                if ${ matches!(state.pending_danger(), Some(PendingDangerAction::ClearAllData { .. })) } {
                    Text (
                        text: ${
                            match state.pending_danger() {
                                Some(PendingDangerAction::ClearAllData { page_count }) => format!(
                                    "将清空当前工作区中的全部 {page_count} 个页面、反向链接与历史记录。"
                                ),
                                _ => String::new(),
                            }
                        },
                        width: Dimension::FULL,
                        font_size: 14,
                        text_color: ColorToken::OnSurface,
                        paragraph: BODY_PARAGRAPH
                    )
                    Text (
                        "此操作立即生效。如需留存现有笔记，建议先点击「立即导出」备份 Markdown。",
                        width: Dimension::FULL,
                        font_size: 12,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: BODY_PARAGRAPH
                    )
                }

                Row (width: Dimension::FULL, justify: JustifyContent::FlexEnd, gap: 8) {
                    Button (text: "取消", style: SUBTLE_BTN) on Tap {
                        state.clear_pending_danger();
                    }
                    Button (
                        text: ${
                            match state.pending_danger() {
                                Some(PendingDangerAction::ClearAllData { .. }) => "确认清空",
                                _ => "确认删除",
                            }
                        },
                        style: DANGER_BTN
                    ) on Tap {
                        if let Some(action) = state.pending_danger() {
                            state.clear_pending_danger();
                            match action {
                                PendingDangerAction::DeletePage { page_id } => {
                                    flush_and_exit_editor(&bus, &editor, &suggest);
                                    bus.send(CoreCmd::DeletePage { page_id });
                                }
                                PendingDangerAction::ClearAllData { .. } => {
                                    editor.exit_inline_edit();
                                    suggest.close();
                                    bus.send(CoreCmd::ClearAllData);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
