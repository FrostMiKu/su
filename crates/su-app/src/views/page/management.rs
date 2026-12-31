use mirui::input::event::focus::{FocusChanged, FocusScope};
use mirui::input::event::input::{Key, PhysicalKey};
use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::tabbar::SelectionChanged as TabSelectionChanged;
use mirui::ui::widgets::{
    ButtonSize, Checkbox, ParagraphStyle, Placeholder, TabBar, TextEditing, TextOverflow,
};
use su_core::model::{CoreCmd, DeleteMode, PageViewData, RefactorAction};

use crate::bridge::{CoreBus, flush_and_exit_editor, open_page};
use crate::models::{
    ActiveEditor, ActiveEditorRef, AppState, AppStateRef, CoreBusRef, LinkSuggest, LinkSuggestRef,
    NavPathRef, Route, compose_subpage_name,
};
use crate::theme::tokens;
use crate::views::styles::{BODY_PARAGRAPH, DANGER_BTN, PRIMARY_BTN, SUBTLE_BTN};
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

fn submit_page_rename(
    bus: &CoreBusRef,
    state: &AppStateRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
) {
    let Some(view) = state.active_page().filter(|v| v.page.id > 0) else {
        return;
    };
    let new_name = state.rename_input_doc().read(|s| s.trim().to_string());
    if new_name.is_empty() || new_name == view.page.name {
        return;
    }
    flush_and_exit_editor(bus, editor, suggest);
    bus.send(CoreCmd::PreviewRefactor {
        action: RefactorAction::Rename {
            page_id: view.page.id,
            new_name,
            cascade_children: state.cascade_children(),
            keep_old_as_alias: state.keep_old_as_alias(),
        },
    });
}

fn submit_add_aliases(bus: &CoreBusRef, state: &AppStateRef) {
    let Some(view) = state.active_page().filter(|v| v.page.id > 0) else {
        return;
    };
    let raw = state.page_aliases_doc().read(|s| s.to_string());
    let incoming = parse_aliases_csv(&raw);
    if incoming.is_empty() {
        return;
    }
    let mut aliases = view.page.aliases.clone();
    let mut added = false;
    for candidate in incoming {
        if candidate != view.page.name && !aliases.iter().any(|existing| existing == &candidate) {
            aliases.push(candidate);
            added = true;
        }
    }
    let _ = state.page_aliases_doc().set_text("");
    if added {
        bus.send(CoreCmd::UpdatePageMeta {
            page_id: view.page.id,
            pinned: view.page.pinned,
            aliases,
        });
    }
}

fn remove_page_alias(bus: &CoreBusRef, view: &PageViewData, target: &str) {
    let aliases: Vec<String> = view
        .page
        .aliases
        .iter()
        .filter(|alias| alias.as_str() != target)
        .cloned()
        .collect();
    bus.send(CoreCmd::UpdatePageMeta {
        page_id: view.page.id,
        pinned: view.page.pinned,
        aliases,
    });
}

#[event]
fn on_subpage_modal_key(ev: event!(Key), state: model!(AppState)) -> bool {
    if ev.pressed
        && ev.modifiers.unwrap_or_default() == Default::default()
        && ev.physical == Some(PhysicalKey::Escape)
    {
        state.close_subpage_creator();
        return true;
    }
    false
}

#[event]
fn on_management_modal_key(ev: event!(Key), state: model!(AppState)) -> bool {
    if ev.pressed
        && ev.modifiers.unwrap_or_default() == Default::default()
        && ev.physical == Some(PhysicalKey::Escape)
    {
        state.close_page_settings();
        return true;
    }
    false
}

/// Focused modal dialog for creating a child page under the active page.
#[compose]
pub fn subpage_creator_modal(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let focused = Signal::new(false);
    let focus_border = focused.clone();
    ui! {
        Stack (style: [StylePreset::OVERLAY, StylePreset::CENTER]) {
            View (
                position: Position::Absolute,
                left: 0,
                top: 0,
                style: StylePreset::FILL,
                bg_color: Color::rgba(15, 20, 28, 128)
            ) [HitTarget] on Tap {
                state.close_subpage_creator();
            }

            Column (
                width: 452,
                padding: (20, 18),
                gap: 14,
                bg_color: tokens::CANVAS,
                border: (ColorToken::Outline, 1),
                border_radius: 12
            ) [HitTarget, FocusScope::modal()] {
                Row (
                    width: Dimension::FULL,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Column (gap: 2, grow: 1, shrink: 1) {
                        Text (
                            "新建子页面",
                            font_size: 16,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            text: ${
                                state
                                    .active_page()
                                    .map(|v| format!("位于「{}」下", v.page.name))
                                    .unwrap_or_default()
                            },
                            font_size: 12,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                                .with_overflow(TextOverflow::Ellipsis)
                        )
                    }
                    Button (
                        frame: 28,
                        border_radius: 6,
                        size: ButtonSize::Custom,
                        justify: JustifyContent::Center,
                        align: AlignItems::Center,
                        normal_color: tokens::CANVAS,
                        pressed_color: tokens::NAV_ACTIVE
                    ) [PointerFocus::Preserve] on Tap {
                        state.close_subpage_creator();
                    } {
                        View (frame: 14) [LucideIcon::new(Lucide::X, ColorToken::OnSurfaceVariant)]
                    }
                }

                Row (
                    width: Dimension::FULL,
                    height: 36,
                    padding: (10, 4),
                    gap: 6,
                    align: AlignItems::Center,
                    bg_color: tokens::INPUT_BG,
                    border_width: 1,
                    border_color: ${
                        if focus_border.get() {
                            ThemedColor::from(ColorToken::Primary)
                        } else {
                            ThemedColor::Token(tokens::HAIRLINE)
                        }
                    },
                    border_radius: 8
                ) {
                    Text (
                        text: ${
                            state
                                .active_page()
                                .map(|v| format!("{}/", v.page.name))
                                .unwrap_or_default()
                        },
                        shrink: 0,
                        font: FontToken::Mono,
                        font_size: 12,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                    TextInput (
                        grow: 1.0,
                        height: 28,
                        padding: (2, 2),
                        focus_border_color: Color::rgba(0, 0, 0, 0),
                        font_size: 14
                    ) [
                        TextEditing::new(state.subpage_input_doc()),
                        TextInputCaret::new(),
                        Placeholder::new("输入子页面名称…"),
                    ]
                    on FocusChanged(|ev: event!(FocusChanged)| {
                        focused.set(ev.focused);
                    })
                    on Key(on_single_line_key::callback(state.subpage_input_doc()))
                    on TextEditing::Submitted {
                        submit_subpage_creation(&bus, &state, &editor, &suggest, &nav);
                    }
                }

                Row (width: Dimension::FULL, justify: JustifyContent::FlexEnd, gap: 8) {
                    Button (text: "取消", style: SUBTLE_BTN, size: ButtonSize::Compact) on Tap {
                        state.close_subpage_creator();
                    }
                    Button (text: "创建并打开", style: PRIMARY_BTN, size: ButtonSize::Compact) on Tap {
                        submit_subpage_creation(&bus, &state, &editor, &suggest, &nav);
                    }
                }
            } on Key(on_subpage_modal_key::callback(state.clone()))
        }
    }
}

/// Focused modal sheet for page rename/merge, interactive aliases, reference cleanup, and deletion.
/// Uses native MirUI `TabBar` to separate everyday metadata (`基本信息`) from bulk link maintenance
/// (`引用整理`) whenever the page has incoming references.
#[compose]
pub fn page_management_modal(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
) -> Entity {
    ui! {
        Stack (style: [StylePreset::OVERLAY, StylePreset::CENTER]) {
            View (
                position: Position::Absolute,
                left: 0,
                top: 0,
                style: StylePreset::FILL,
                bg_color: Color::rgba(15, 20, 28, 128)
            ) [HitTarget] on Tap {
                state.close_page_settings();
            }

            Column (
                width: 504,
                padding: (20, 18),
                gap: 14,
                bg_color: tokens::CANVAS,
                border: (ColorToken::Outline, 1),
                border_radius: 12
            ) [HitTarget, FocusScope::modal()] {
                // Header
                Row (
                    width: Dimension::FULL,
                    gap: 12,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Column (gap: 2, grow: 1, shrink: 1) {
                        Text (
                            "页面管理",
                            font_size: 16,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            text: ${
                                state
                                    .active_page()
                                    .map(|d| {
                                        format!(
                                            "{}  ·  {} 条正文 · {} 条反向链接",
                                            d.page.name,
                                            d.blocks.len(),
                                            d.backlinks.len()
                                        )
                                    })
                                    .unwrap_or_default()
                            },
                            font_size: 12,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                                .with_overflow(TextOverflow::Ellipsis)
                        )
                    }
                    Button (
                        frame: 28,
                        border_radius: 6,
                        size: ButtonSize::Custom,
                        justify: JustifyContent::Center,
                        align: AlignItems::Center,
                        normal_color: tokens::CANVAS,
                        pressed_color: tokens::NAV_ACTIVE
                    ) [PointerFocus::Preserve] on Tap {
                        state.close_page_settings();
                    } {
                        View (frame: 14) [LucideIcon::new(Lucide::X, ColorToken::OnSurfaceVariant)]
                    }
                }

                // TabBar appears only when the page has backlinks requiring reference cleanup tools.
                if ${ state.active_page().is_some_and(|d| !d.backlinks.is_empty()) } {
                    Column (width: Dimension::FULL, gap: 0) {
                        TabBar (
                            width: Dimension::FULL,
                            height: 32,
                            count: 2,
                            selected: ${ state.page_settings_tab() },
                            indicator_color: ColorToken::Primary,
                            indicator_height: Fixed::from_int(2)
                        ) {
                            Text (
                                "基本信息",
                                grow: 1,
                                font_size: 13,
                                text_color: ${
                                    if state.page_settings_tab() == 0 {
                                        ColorToken::Primary
                                    } else {
                                        ColorToken::OnSurfaceVariant
                                    }
                                },
                                paragraph: ParagraphStyle::label()
                            )
                            Text (
                                text: ${
                                    let count = state
                                        .active_page()
                                        .map(|d| d.backlinks.len())
                                        .unwrap_or(0);
                                    format!("引用整理 · {count}")
                                },
                                grow: 1,
                                font_size: 13,
                                text_color: ${
                                    if state.page_settings_tab() == 1 {
                                        ColorToken::Primary
                                    } else {
                                        ColorToken::OnSurfaceVariant
                                    }
                                },
                                paragraph: ParagraphStyle::label()
                            )
                        } on TabBar::SelectionChanged(|ev: event!(TabSelectionChanged)| {
                            state.set_page_settings_tab(ev.new);
                        })
                        Divider (color: tokens::HAIRLINE)
                    }
                } else {
                    Divider (color: tokens::HAIRLINE)
                }

                if ${ state.page_settings_tab() == 0 } {
                    page_basics_tab(
                        bus.clone(),
                        state.clone(),
                        editor.clone(),
                        suggest.clone(),
                    )
                } else {
                    page_references_tab(
                        bus.clone(),
                        state.clone(),
                        editor.clone(),
                        suggest.clone(),
                    )
                }
            } on Key(on_management_modal_key::callback(state.clone()))
        }
    }
}

#[compose]
fn page_basics_tab(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
) -> Entity {
    let rename_focused = Signal::new(false);
    let rename_border = rename_focused.clone();
    let alias_focused = Signal::new(false);
    let alias_border = alias_focused.clone();

    ui! {
        Column (width: Dimension::FULL, gap: 14) {
            // Rename / Merge
            Column (width: Dimension::FULL, gap: 8) {
                Row (
                    width: Dimension::FULL,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Text (
                        "页面名称",
                        font_size: 13,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Text (
                        "同步更新引用，执行前预览",
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_end()
                    )
                }

                Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center) {
                    Row (
                        grow: 1.0,
                        height: 36,
                        padding: (10, 2),
                        align: AlignItems::Center,
                        bg_color: tokens::INPUT_BG,
                        border_width: 1,
                        border_color: ${
                            if rename_border.get() {
                                ThemedColor::from(ColorToken::Primary)
                            } else {
                                ThemedColor::Token(tokens::HAIRLINE)
                            }
                        },
                        border_radius: 8
                    ) {
                        TextInput (
                            grow: 1.0,
                            height: 28,
                            padding: (0, 2),
                            focus_border_color: Color::rgba(0, 0, 0, 0),
                            font_size: 14
                        ) [
                            TextEditing::new(state.rename_input_doc()),
                            TextInputCaret::new(),
                            Placeholder::new("输入新的页面名称…"),
                        ]
                        on FocusChanged(|ev: event!(FocusChanged)| {
                            rename_focused.set(ev.focused);
                        })
                        on Key(on_single_line_key::callback(state.rename_input_doc()))
                        on TextEditing::Submitted {
                            submit_page_rename(&bus, &state, &editor, &suggest);
                        }
                    }

                    if ${
                        let _ = state.rename_input_doc().revision();
                        let next = state.rename_input_doc().read(|s| s.trim().to_string());
                        let current = state.active_page().map(|v| v.page.name).unwrap_or_default();
                        !next.is_empty() && next != current
                    } {
                        Button (
                            text: ${
                                let _ = state.rename_input_doc().revision();
                                let next = state.rename_input_doc().read(|s| s.trim().to_string());
                                if state.has_canonical_page(&next) {
                                    "合并页面"
                                } else {
                                    "重命名"
                                }
                            },
                            style: PRIMARY_BTN,
                            height: 34,
                            size: ButtonSize::Compact
                        ) on Tap {
                            submit_page_rename(&bus, &state, &editor, &suggest);
                        }
                    }
                    if ${
                        let _ = state.rename_input_doc().revision();
                        let next = state.rename_input_doc().read(|s| s.trim().to_string());
                        let current = state.active_page().map(|v| v.page.name).unwrap_or_default();
                        next.is_empty() || next == current
                    } {
                        Button (
                            text: "重命名",
                            style: SUBTLE_BTN,
                            height: 34,
                            text_color: tokens::TEXT_FAINT,
                            size: ButtonSize::Compact
                        )
                    }
                }

                if ${
                    let _ = state.rename_input_doc().revision();
                    let next = state.rename_input_doc().read(|s| s.trim().to_string());
                    let current = state.active_page().map(|v| v.page.name).unwrap_or_default();
                    !next.is_empty() && next != current && state.has_canonical_page(&next)
                } {
                    View (
                        width: Dimension::FULL,
                        padding: (10, 6),
                        bg_color: tokens::WARN_BG,
                        border: (ColorToken::Tertiary, 1),
                        border_radius: 7
                    ) {
                        Text (
                            "同名页面已存在，点击「合并页面」可预览合并内容、引用与别名",
                            font_size: 12,
                            text_color: ColorToken::Tertiary,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }

                Row (width: Dimension::FULL, wrap: FlexWrap::Wrap, gap: 16, align: AlignItems::Center) {
                    Row (gap: 7, align: AlignItems::Center) [PointerFocus::Preserve] {
                        Checkbox (
                            frame: (15, 15),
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
                                View (frame: 10, shrink: 0) [
                                    LucideIcon::new(Lucide::Check, ColorToken::OnPrimary)
                                        .with_stroke(2.4)
                                ]
                            }
                        }
                        Text (
                            "保留原名称作为别名",
                            font_size: 12,
                            text_color: ColorToken::OnSurfaceVariant,
                            paragraph: ParagraphStyle::label_start()
                        ) [HitTarget] on Tap {
                            state.toggle_keep_old_as_alias();
                        }
                    }

                    if ${ state.active_page().is_some_and(|d| !d.child_pages.is_empty()) } {
                        Row (gap: 7, align: AlignItems::Center) [PointerFocus::Preserve] {
                            Checkbox (
                                frame: (15, 15),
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
                                    View (frame: 10, shrink: 0) [
                                        LucideIcon::new(Lucide::Check, ColorToken::OnPrimary)
                                            .with_stroke(2.4)
                                    ]
                                }
                            }
                            Text (
                                text: ${
                                    let count = state
                                        .active_page()
                                        .map(|d| d.child_pages.len())
                                        .unwrap_or(0);
                                    format!("同步重命名 {count} 个子页面")
                                },
                                font_size: 12,
                                text_color: ColorToken::OnSurfaceVariant,
                                paragraph: ParagraphStyle::label_start()
                            ) [HitTarget] on Tap {
                                state.toggle_cascade_children();
                            }
                        }
                    }
                }
            }

            Divider (color: tokens::HAIRLINE)

            // Interactive Alias Chips
            Column (width: Dimension::FULL, gap: 8) {
                Row (
                    width: Dimension::FULL,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Text (
                        "页面别名",
                        font_size: 13,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Text (
                        "输入别名也能链接到此页面",
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_end()
                    )
                }

                if ${ state.active_page().is_some_and(|d| !d.page.aliases.is_empty()) } {
                    Row (width: Dimension::FULL, wrap: FlexWrap::Wrap, gap: 6, align: AlignItems::Center) {
                        walk ${
                            state
                                .active_page()
                                .map(|d| {
                                    let shadowed = d.shadowed_aliases;
                                    d.page
                                        .aliases
                                        .into_iter()
                                        .map(move |alias| {
                                            let is_shadowed = shadowed.iter().any(|s| s == &alias);
                                            (alias, is_shadowed)
                                        })
                                        .collect::<Vec<_>>()
                                })
                                .unwrap_or_default()
                        } with item by item.0.clone() {
                            alias_chip(item.0, item.1, bus.clone(), state.clone())
                        }
                    }
                }

                if ${ state.active_page().is_some_and(|d| !d.shadowed_aliases.is_empty()) } {
                    Text (
                        "橙色别名与同名页面冲突，跳转时优先打开同名页面",
                        font_size: 11,
                        text_color: ColorToken::Tertiary,
                        paragraph: ParagraphStyle::label_start()
                    )
                }

                Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center) {
                    Row (
                        grow: 1.0,
                        height: 36,
                        padding: (10, 2),
                        align: AlignItems::Center,
                        bg_color: tokens::INPUT_BG,
                        border_width: 1,
                        border_color: ${
                            if alias_border.get() {
                                ThemedColor::from(ColorToken::Primary)
                            } else {
                                ThemedColor::Token(tokens::HAIRLINE)
                            }
                        },
                        border_radius: 8
                    ) {
                        TextInput (
                            grow: 1.0,
                            height: 28,
                            padding: (0, 2),
                            focus_border_color: Color::rgba(0, 0, 0, 0),
                            font_size: 13
                        ) [
                            TextEditing::new(state.page_aliases_doc()),
                            TextInputCaret::new(),
                            Placeholder::new("添加别名，按回车即时保存…"),
                        ]
                        on FocusChanged(|ev: event!(FocusChanged)| {
                            alias_focused.set(ev.focused);
                        })
                        on Key(on_single_line_key::callback(state.page_aliases_doc()))
                        on TextEditing::Submitted {
                            submit_add_aliases(&bus, &state);
                        }
                    }

                    if ${
                        let _ = state.page_aliases_doc().revision();
                        state.page_aliases_doc().read(|s| !s.trim().is_empty())
                    } {
                        Button (
                            text: "添加",
                            style: PRIMARY_BTN,
                            height: 34,
                            size: ButtonSize::Compact
                        ) on Tap {
                            submit_add_aliases(&bus, &state);
                        }
                    }
                    if ${
                        let _ = state.page_aliases_doc().revision();
                        state.page_aliases_doc().read(|s| s.trim().is_empty())
                    } {
                        Button (
                            text: "添加",
                            style: SUBTLE_BTN,
                            height: 34,
                            text_color: tokens::TEXT_FAINT,
                            size: ButtonSize::Compact
                        )
                    }
                }
            }

            Divider (color: tokens::HAIRLINE)

            // Danger Zone Footer
            Row (
                width: Dimension::FULL,
                gap: 12,
                justify: JustifyContent::SpaceBetween,
                align: AlignItems::Center
            ) {
                Column (grow: 1, gap: 2, shrink: 1) {
                    Text (
                        "删除页面",
                        font_size: 13,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Text (
                        "移除此页面正文，其他页面的引用会转为普通文字",
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
                Button (text: "删除页面", style: DANGER_BTN, size: ButtonSize::Compact) on Tap {
                    if let Some(view) = state.active_page() {
                        state.request_delete_page(&view.page.name);
                    }
                }
            }
        }
    }
}

#[compose]
fn page_references_tab(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
) -> Entity {
    ui! {
        Column (width: Dimension::FULL, gap: 12) {
            Text (
                "批量整理其他页面中指向此页面的引用。每次操作都会先预览影响范围，完成后可在底部提示条一键撤销。",
                width: Dimension::FULL,
                font_size: 12,
                text_color: tokens::TEXT_FAINT,
                paragraph: BODY_PARAGRAPH
            )

            Column (
                width: Dimension::FULL,
                padding: (14, 12),
                gap: 12,
                bg_color: tokens::CARD_BG,
                border: (tokens::HAIRLINE, 1),
                border_radius: 10
            ) {
                Row (
                    width: Dimension::FULL,
                    gap: 12,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Column (grow: 1, gap: 3, shrink: 1) {
                        Text (
                            "解除链接并保留文字",
                            font_size: 13,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            "保留笔记中的原始文字，仅移除 [[ ]] 与 # 链接标记",
                            font_size: 11,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                    Button (
                        text: "预览整理",
                        style: SUBTLE_BTN,
                        size: ButtonSize::Compact
                    ) on Tap {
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
                }

                Divider (color: tokens::HAIRLINE)

                Row (
                    width: Dimension::FULL,
                    gap: 12,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Column (grow: 1, gap: 3, shrink: 1) {
                        Text (
                            "移除 # 标签引用",
                            font_size: 13,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            "从所有笔记中移除指向此页面的 # 标签",
                            font_size: 11,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                    Button (
                        text: "预览移除",
                        style: SUBTLE_BTN,
                        text_color: ColorToken::Error,
                        size: ButtonSize::Compact
                    ) on Tap {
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
            }
        }
    }
}

#[compose]
fn alias_chip(
    alias: String,
    shadowed: bool,
    bus: model!(CoreBus),
    state: model!(AppState),
) -> Entity {
    let target = alias.clone();
    let chip_bg = if shadowed {
        tokens::WARN_BG
    } else {
        tokens::CARD_BG
    };
    let chip_fg = if shadowed {
        ColorToken::Tertiary
    } else {
        ColorToken::OnSurface
    };
    ui! {
        Row (
            height: 26,
            padding: (8, 0),
            gap: 5,
            align: AlignItems::Center,
            bg_color: chip_bg,
            border: (if shadowed { ColorToken::Tertiary } else { tokens::HAIRLINE }, 1),
            border_radius: 13
        ) [PointerFocus::Preserve] {
            Text (
                alias,
                font_size: 12,
                text_color: chip_fg,
                paragraph: ParagraphStyle::label_start()
            )
            Button (
                frame: 16,
                border_radius: 8,
                padding: 0,
                size: ButtonSize::Custom,
                justify: JustifyContent::Center,
                align: AlignItems::Center,
                normal_color: chip_bg,
                pressed_color: tokens::NAV_ACTIVE
            ) [PointerFocus::Preserve] on Tap {
                if let Some(view) = state.active_page().filter(|v| v.page.id > 0) {
                    remove_page_alias(&bus, &view, &target);
                }
            } {
                View (frame: 10) [LucideIcon::new(Lucide::X, chip_fg)]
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
