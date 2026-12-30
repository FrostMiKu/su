use mirui::input::event::input::{Key, PhysicalKey};
use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, Checkbox, ParagraphStyle, Placeholder, TextEditing};
use su_core::model::{CoreCmd, DeleteMode, PageViewData, RefactorAction};

use crate::bridge::{CoreBus, flush_and_exit_editor, open_page};
use crate::models::{
    ActiveEditor, ActiveEditorRef, AppState, AppStateRef, CoreBusRef, LinkSuggest, LinkSuggestRef,
    NavPathRef, Route, compose_subpage_name,
};
use crate::theme::tokens;
use crate::views::styles::{
    DANGER_BTN, GHOST_BTN, PANEL_CARD, PRIMARY_BTN, SECTION_LABEL, SUBTLE_BTN, TWO_LINE_SNIPPET,
};
use crate::widgets::block_editor::on_single_line_key;
use crate::widgets::lucide::{Lucide, LucideIcon};

fn submit_subpage_creation(
    bus: &CoreBusRef,
    state: &AppStateRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    nav: &NavPathRef,
) {
    let Some(parent_name) = state.active_page().map(|v| v.page.name) else {
        return;
    };
    let raw_child = state.subpage_input_doc().read(|s| s.to_string());
    let Some(full_name) = compose_subpage_name(&parent_name, &raw_child) else {
        return;
    };
    let _ = state.subpage_input_doc().set_text("");
    state.close_subpage_creator();
    flush_and_exit_editor(bus, editor, suggest);
    bus.send(CoreCmd::CreatePage {
        page_name: full_name.clone(),
    });
    open_page(bus, nav, editor, suggest, full_name);
}

#[event]
fn on_subpage_input_key(
    ev: event!(Key),
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> bool {
    if !ev.pressed {
        return false;
    }
    let mods = ev.modifiers.unwrap_or_default();
    if mods != Default::default() {
        return false;
    }
    match ev.physical {
        Some(PhysicalKey::Enter | PhysicalKey::NumpadEnter) => {
            submit_subpage_creation(bus, state, editor, suggest, nav);
            true
        }
        Some(PhysicalKey::Escape) => {
            state.close_subpage_creator();
            true
        }
        _ => false,
    }
}

/// Inline sub-page creator showing `{parent}/` prefix, input field, and quick open action.
#[compose]
pub fn subpage_creator_panel(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (style: PANEL_CARD, gap: 8) {
            Text ("新建子页面", style: SECTION_LABEL)
            Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center) {
                View (
                    padding: (8, 6),
                    bg_color: tokens::CANVAS,
                    border: (tokens::HAIRLINE, 1),
                    border_radius: 7,
                    shrink: 0
                ) {
                    Text (
                        text: ${
                            state
                                .active_page()
                                .map(|v| format!("{}/", v.page.name))
                                .unwrap_or_default()
                        },
                        font: FontToken::Mono,
                        font_size: 12,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
                TextInput (
                    grow: 1.0,
                    height: 34,
                    padding: (10, 6),
                    bg_color: tokens::INPUT_BG,
                    border: (tokens::HAIRLINE, 1),
                    border_radius: 7,
                    font_size: 14
                ) [
                    TextEditing::new(state.subpage_input_doc()),
                    TextInputCaret::new(),
                    Placeholder::new("输入子页面名称…"),
                ] on Key(on_subpage_input_key::callback(
                    bus.clone(),
                    state.clone(),
                    editor.clone(),
                    suggest.clone(),
                    nav.clone(),
                ))
                Button (text: "创建并打开", style: PRIMARY_BTN, size: ButtonSize::Compact) on Tap {
                    submit_subpage_creation(&bus, &state, &editor, &suggest, &nav);
                }
                Button (text: "取消", style: GHOST_BTN, size: ButtonSize::Compact) on Tap {
                    state.close_subpage_creator();
                }
            }
        }
    }
}

/// Editable page alias metadata panel.
#[compose]
pub fn page_aliases_panel(bus: model!(CoreBus), state: model!(AppState)) -> Entity {
    ui! {
        Column (style: PANEL_CARD, gap: 8) {
            Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, align: AlignItems::Center) {
                Text ("页面别名", style: SECTION_LABEL)
                Button (text: "保存别名", style: PRIMARY_BTN, size: ButtonSize::Compact) on Tap {
                    if let Some(view) = state.active_page() {
                        let aliases =
                            parse_aliases_csv(&state.page_aliases_doc().read(|s| s.to_string()));
                        bus.send(CoreCmd::UpdatePageMeta {
                            page_id: view.page.id,
                            pinned: view.page.pinned,
                            aliases,
                        });
                    }
                }
            }
            TextInput (
                height: 34,
                width: Dimension::FULL,
                padding: (10, 6),
                bg_color: tokens::INPUT_BG,
                border: (tokens::HAIRLINE, 1),
                border_radius: 7,
                font_size: 13
            ) [
                TextEditing::new(state.page_aliases_doc()),
                TextInputCaret::new(),
                Placeholder::new("别名列表，用逗号分隔（如：发布计划，待办）"),
            ] on Key(on_single_line_key::callback(state.page_aliases_doc()))
        }
    }
}

/// Global refactor controls (Rename / Merge / Delete Links with preview & undo).
#[compose]
pub fn page_refactor_panel(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
) -> Entity {
    ui! {
        Column (style: PANEL_CARD, gap: 10) {
            Text ("批量修改引用（执行前预览，完成后支持一键撤销）", style: SECTION_LABEL)
            Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center) {
                TextInput (
                    grow: 1.0,
                    height: 34,
                    padding: (10, 6),
                    bg_color: tokens::INPUT_BG,
                    border: (tokens::HAIRLINE, 1),
                    border_radius: 7,
                    font_size: 14
                ) [
                    TextEditing::new(state.rename_input_doc()),
                    TextInputCaret::new(),
                    Placeholder::new("输入新页面名（重名时自动引导合并）"),
                ] on Key(on_single_line_key::callback(state.rename_input_doc()))
                Button (text: "重命名 / 合并", style: PRIMARY_BTN, size: ButtonSize::Compact) on Tap {
                    if let Some(view) = state.active_page() {
                        let new_name = state.rename_input_doc().read(|s| s.trim().to_string());
                        if !new_name.is_empty() && new_name != view.page.name {
                            flush_and_exit_editor(&bus, &editor, &suggest);
                            bus.send(CoreCmd::PreviewRefactor {
                                action: RefactorAction::Rename {
                                    page_id: view.page.id,
                                    new_name,
                                    cascade_children: state.cascade_children(),
                                    keep_old_as_alias: state.keep_old_as_alias(),
                                },
                            });
                        }
                    }
                }
            }

            Row (width: Dimension::FULL, wrap: FlexWrap::Wrap, gap: 10, align: AlignItems::Center) {
                Row (gap: 6, align: AlignItems::Center) {
                    Checkbox (
                        frame: (16, 16),
                        justify: JustifyContent::Center,
                        align: AlignItems::Center,
                        border: (tokens::THREAD, 1),
                        border_radius: 4,
                        checked: ${ state.cascade_children() },
                        checked_color: ColorToken::Primary,
                        unchecked_color: tokens::INPUT_BG
                    ) on Checkbox::Toggled {
                        state.toggle_cascade_children();
                    } {
                        if ${ state.cascade_children() } {
                            View (frame: 11, shrink: 0) [
                                LucideIcon::new(Lucide::Check, ColorToken::OnPrimary).with_stroke(2.4)
                            ]
                        }
                    }
                    Text (
                        "同时重命名子页面",
                        font_size: 12,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
                Row (gap: 6, align: AlignItems::Center) {
                    Checkbox (
                        frame: (16, 16),
                        justify: JustifyContent::Center,
                        align: AlignItems::Center,
                        border: (tokens::THREAD, 1),
                        border_radius: 4,
                        checked: ${ state.keep_old_as_alias() },
                        checked_color: ColorToken::Primary,
                        unchecked_color: tokens::INPUT_BG
                    ) on Checkbox::Toggled {
                        state.toggle_keep_old_as_alias();
                    } {
                        if ${ state.keep_old_as_alias() } {
                            View (frame: 11, shrink: 0) [
                                LucideIcon::new(Lucide::Check, ColorToken::OnPrimary).with_stroke(2.4)
                            ]
                        }
                    }
                    Text (
                        "保留原名称作为别名",
                        font_size: 12,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
                Button (text: "保留文字并移除链接", style: SUBTLE_BTN, size: ButtonSize::Compact) on Tap {
                    if let Some(view) = state.active_page() {
                        flush_and_exit_editor(&bus, &editor, &suggest);
                        bus.send(CoreCmd::PreviewRefactor {
                            action: RefactorAction::DeleteLinks {
                                page_id: view.page.id,
                                mode: DeleteMode::UnwrapText,
                            },
                        });
                    }
                }
                Button (text: "移除 # 标记引用", style: DANGER_BTN, size: ButtonSize::Compact) on Tap {
                    if let Some(view) = state.active_page() {
                        flush_and_exit_editor(&bus, &editor, &suggest);
                        bus.send(CoreCmd::PreviewRefactor {
                            action: RefactorAction::DeleteLinks {
                                page_id: view.page.id,
                                mode: DeleteMode::RemoveHashtagAndSpaces,
                            },
                        });
                    }
                }
            }

            Divider (color: tokens::HAIRLINE)

            Row (
                width: Dimension::FULL,
                justify: JustifyContent::SpaceBetween,
                align: AlignItems::Center,
                gap: 10
            ) {
                Text (
                    "删除此页面及其中全部正文块（其他页面的引用会转为普通文字）",
                    grow: 1.0,
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_start()
                )
                Button (text: "删除此页面", style: DANGER_BTN, size: ButtonSize::Compact) on Tap {
                    if let Some(view) = state.active_page() {
                        state.request_delete_page(&view.page.name);
                    }
                }
            }
        }
    }
}

/// Unlinked Mentions list with 1-click conversion into WikiLink.
#[compose]
pub fn unlinked_mentions_panel(bus: model!(CoreBus), state: model!(AppState)) -> Entity {
    ui! {
        Column (style: PANEL_CARD, gap: 10) {
            Text ("未链接提及", style: SECTION_LABEL)
            Column (width: Dimension::FULL, gap: 6) {
                walk ${
                    state
                        .active_page()
                        .map(|d: PageViewData| {
                            let name = d.page.name;
                            d.unlinked_mentions
                                .into_iter()
                                .map(move |m| (name.clone(), m))
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default()
                } with pair {
                    Row (
                        width: Dimension::FULL,
                        justify: JustifyContent::SpaceBetween,
                        align: AlignItems::Center,
                        gap: 10,
                        padding: (10, 8),
                        bg_color: tokens::CANVAS,
                        border: (tokens::HAIRLINE, 1),
                        border_radius: 8
                    ) {
                        Column (grow: 1.0, gap: 2) {
                            Text (
                                pair.1.page_name.clone(),
                                font_size: 11,
                                font: FontToken::Mono,
                                text_color: tokens::TEXT_FAINT,
                                paragraph: ParagraphStyle::label_start()
                            )
                            Text (
                                pair.1.snippet.clone(),
                                font_size: 13,
                                text_color: ColorToken::OnSurface,
                                paragraph: TWO_LINE_SNIPPET
                            )
                        }
                        Button (text: "转为双链", style: PRIMARY_BTN, size: ButtonSize::Compact) on Tap {
                            bus.send(CoreCmd::ConvertUnlinkedMention {
                                block_id: pair.1.block_id,
                                byte_start: pair.1.byte_start,
                                byte_end: pair.1.byte_end,
                                target_page_name: pair.0.clone(),
                            });
                        }
                    }
                }
            }
        }
    }
}

pub fn parse_aliases_csv(raw: &str) -> Vec<String> {
    raw.split([',', '，', ';', '；'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}
