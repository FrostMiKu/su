use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::popover::{AnchorTarget, DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};
use su_core::model::CoreCmd;

use crate::bridge::{CoreBus, accept_suggest_candidate, flush_and_exit_editor, open_page};
use crate::models::{
    ActiveEditor, AppState, LinkSuggest, PageContextMenu, PageContextSource, PendingDangerAction,
    Route,
};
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
        View (
            width: 332,
            padding: (12, 10),
            bg_color: tokens::CANVAS,
            border: (ColorToken::Outline, 1),
            border_radius: 10
        ) [PointerFocus::Preserve, popover] on Popover::Dismissed {
            suggest.close();
        } {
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

/// Global Refactor Preview Confirmation Dialog overlay.
#[compose]
pub fn refactor_modal_card(bus: model!(CoreBus), state: model!(AppState)) -> Entity {
    ui! {
        View (
            style: [StylePreset::OVERLAY, StylePreset::CENTER],
            bg_color: Color::rgba(15, 20, 28, 128)
        ) {
            Column (
                width: 452,
                padding: (22, 20),
                gap: 14,
                bg_color: tokens::CANVAS,
                border: (ColorToken::Outline, 1),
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
            left: @width { ((width - Fixed::from_int(380)) / 2).max(Fixed::from_int(16)) },
            top: @height { (height - Fixed::from_int(76)).max(Fixed::from_int(60)) },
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
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let page_name = menu.page_name.clone();
    let meta = state.find_page_meta(&page_name);
    let is_pinned = meta.as_ref().is_some_and(|(_, pinned, _, _, _)| *pinned);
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
                    if let Some((page_id, pinned, aliases, _, _)) = state.find_page_meta(&pin_name) {
                        bus.send(CoreCmd::UpdatePageMeta {
                            page_id,
                            pinned: !pinned,
                            aliases,
                        });
                    }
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
                            "页面管理与重命名",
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
    suggest: model!(LinkSuggest),
) -> Entity {
    ui! {
        View (
            style: [StylePreset::OVERLAY, StylePreset::CENTER],
            bg_color: Color::rgba(15, 20, 28, 128)
        ) {
            Column (
                width: 440,
                padding: (22, 20),
                gap: 14,
                bg_color: tokens::CANVAS,
                border: (ColorToken::Outline, 1),
                border_radius: 12
            ) {
                Text (
                    text: ${
                        match state.pending_danger() {
                            Some(PendingDangerAction::DeletePage { page_name, .. }) => {
                                format!("删除页面「{page_name}」")
                            }
                            Some(PendingDangerAction::ClearAllData { .. }) => {
                                "清空全部笔记数据".to_string()
                            }
                            None => String::new(),
                        }
                    },
                    font_size: 18,
                    text_color: ColorToken::OnSurface,
                    paragraph: ParagraphStyle::label_start()
                )

                Text (
                    text: ${
                        match state.pending_danger() {
                            Some(PendingDangerAction::DeletePage {
                                page_name,
                                block_count,
                                backlink_count,
                                ..
                            }) => match (block_count, backlink_count) {
                                (0, 0) => format!("确认删除空白页面「{page_name}」？"),
                                (b, 0) => format!("将删除页面「{page_name}」及其中 {b} 条正文内容。"),
                                (0, l) => format!(
                                    "将删除页面「{page_name}」，并把其他页面中指向此页面的 {l} 处引用转为普通文字。"
                                ),
                                (b, l) => format!(
                                    "将删除页面「{page_name}」及其中 {b} 条正文，并把其他页面中指向此页面的 {l} 处引用转为普通文字。"
                                ),
                            },
                            Some(PendingDangerAction::ClearAllData { page_count }) => format!(
                                "将清空当前工作区中的全部 {page_count} 个页面、笔记块、反向链接与历史记录，还原为空白工作区以便正式开始记录。"
                            ),
                            None => String::new(),
                        }
                    },
                    width: Dimension::FULL,
                    font_size: 14,
                    text_color: ColorToken::OnSurface,
                    paragraph: BODY_PARAGRAPH
                )

                Text (
                    text: ${
                        match state.pending_danger() {
                            Some(PendingDangerAction::ClearAllData { .. }) => {
                                "此操作立即生效；如需留存现有笔记，建议先点击「立即导出」备份 Markdown。"
                            }
                            _ => "此操作将直接生效，删除后原页面内容会从工作区移除。",
                        }
                    },
                    width: Dimension::FULL,
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: BODY_PARAGRAPH
                )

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
                                PendingDangerAction::DeletePage { page_id, .. } => {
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
