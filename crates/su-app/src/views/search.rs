use mirui::input::event::input::{PointerButton, PointerDown};
use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::lazy_list::CreateCell;
use mirui::ui::widgets::list_selection::Activated as ListActivated;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{
    ButtonSize, ListItem, ListSelection, ParagraphStyle, Placeholder, Scrollbar, TextEditing,
    TextOverflow,
};
use su_core::model::CoreCmd;

use crate::bridge::{CoreBus, open_page};
use crate::models::{ActiveEditor, AppState, LinkSuggest, PageContextSource, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::styles::{PANEL_CARD, PRIMARY_BTN, TWO_LINE_SNIPPET};
use crate::widgets::block_editor::on_single_line_key;
use crate::widgets::lucide::{Lucide, LucideIcon};

/// Global full-text search view across all pages and blocks.
#[compose]
pub fn search_page(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (
            grow: 1.0,
            width: Dimension::FULL,
            align: AlignItems::Center,
            padding: (32, 16),
            bg_color: tokens::CANVAS
        ) {
            Column (
                width: Dimension::FULL,
                max_width: ${ Dimension::px(prefs.content_max_width()) },
                grow: 1.0,
                gap: 16
            ) {
                Column (width: Dimension::FULL, gap: 6, shrink: 0) {
                    Text (
                        "搜索",
                        font_size: 24,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Divider (color: tokens::HAIRLINE)
                }

                TextInput (
                    height: 40,
                    width: Dimension::FULL,
                    padding: (12, 8),
                    bg_color: tokens::CARD_BG,
                    border: (tokens::HAIRLINE, 1),
                    border_radius: 9,
                    font_size: 15
                ) [
                    TextEditing::new(state.search_query()),
                    TextInputCaret::new(),
                    Placeholder::new("输入关键词搜索页面与笔记块…"),
                ] on Key(on_single_line_key::callback(state.search_query()))

                if ${ state.search_hits_len() == 0 } {
                    View (style: PANEL_CARD) {
                        Text (
                            "输入关键词即可即时检索所有页面与笔记块。",
                            font_size: 14,
                            text_color: ColorToken::OnSurfaceVariant,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                } else {
                    LazyList (
                        items: state.search_hits(),
                        width: Dimension::FULL,
                        grow: 1.0,
                        bg_color: tokens::CANVAS,
                        item_extent: Fixed::from_int(86)
                    ) [
                        ListSelection::single(),
                        Scrollbar::vertical(),
                    ] on ListSelection::Activated(|ev: event!(ListActivated)| {
                        if let Some(hit) = state.search_hits().get(ev.index as usize) {
                            open_page(&bus, &nav, &editor, &suggest, hit.page_name());
                        }
                    }) on CreateCell(|ev: event!(CreateCell)| {
                        ui! {
                            search_hit_card(
                                bus.clone(),
                                ev.item.clone(),
                                state.clone(),
                                editor.clone(),
                                suggest.clone(),
                                nav.clone(),
                            )
                        }
                    })
                }
            }
        }
    }
}

#[compose]
fn search_hit_card(
    bus: model!(CoreBus),
    cell: model!(ListItem),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        View (
            width: Dimension::FULL,
            height: 78,
            padding: (14, 10),
            bg_color: tokens::CARD_BG,
            border: (tokens::HAIRLINE, 1),
            border_radius: 9
        ) on Tap {
            if let Some(hit) = cell.id().and_then(|id| state.search_hits().get_by_id(id)) {
                open_page(&bus, &nav, &editor, &suggest, hit.page_name());
            }
        } {
            Column (width: Dimension::FULL, gap: 4) {
                Text (
                    text: ${
                        cell.id()
                            .and_then(|id| state.search_hits().get_by_id(id))
                            .map(|h| h.meta_label())
                            .unwrap_or_default()
                    },
                    width: Dimension::FULL,
                    font_size: 11,
                    font: FontToken::Mono,
                    text_color: ColorToken::Primary,
                    paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis)
                )
                Text (
                    text: ${
                        cell.id()
                            .and_then(|id| state.search_hits().get_by_id(id))
                            .map(|h| h.snippet())
                            .unwrap_or_default()
                    },
                    width: Dimension::FULL,
                    font_size: 13,
                    text_color: ColorToken::OnSurface,
                    paragraph: TWO_LINE_SNIPPET
                )
            }
        }
    }
}

/// Complete unified Page directory with inline "New / Open Page" creator.
#[compose]
pub fn all_pages_page(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (
            grow: 1.0,
            width: Dimension::FULL,
            align: AlignItems::Center,
            padding: (32, 16),
            bg_color: tokens::CANVAS
        ) {
            Column (
                width: Dimension::FULL,
                max_width: ${ Dimension::px(prefs.content_max_width()) },
                grow: 1.0,
                gap: 14
            ) {
                Column (width: Dimension::FULL, gap: 6, shrink: 0) {
                    Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, align: AlignItems::Center) {
                        Text (
                            "全部页面",
                            font_size: 24,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            text: ${ format!("共 {} 个页面", state.all_pages_len()) },
                            font_size: 12,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_end()
                        )
                    }
                    Divider (color: tokens::HAIRLINE)
                }

                // Quick Create / Open any standalone Page
                Row (width: Dimension::FULL, gap: 8, align: AlignItems::Center, shrink: 0) {
                    TextInput (
                        grow: 1.0,
                        height: 36,
                        padding: (12, 6),
                        bg_color: tokens::CARD_BG,
                        border: (tokens::HAIRLINE, 1),
                        border_radius: 8,
                        font_size: 14
                    ) [
                        TextEditing::new(state.new_page_input()),
                        TextInputCaret::new(),
                        Placeholder::new("输入页面名称以新建或打开（如：读书清单、2026-12-31）…"),
                    ] on Key(on_single_line_key::callback(state.new_page_input()))
                    Button (text: "新建 / 打开", style: PRIMARY_BTN, size: ButtonSize::Compact) on Tap {
                        let name = state.new_page_input().read(|s| s.trim().to_string());
                        if !name.is_empty() {
                            let _ = state.new_page_input().set_text("");
                            bus.send(CoreCmd::CreatePage {
                                page_name: name.clone(),
                            });
                            open_page(&bus, &nav, &editor, &suggest, name);
                        }
                    }
                }

                LazyList (
                    items: state.all_pages(),
                    width: Dimension::FULL,
                    grow: 1.0,
                    bg_color: tokens::CANVAS,
                    item_extent: Fixed::from_int(44)
                ) [
                    ListSelection::single(),
                    Scrollbar::vertical(),
                ] on ListSelection::Activated(|ev: event!(ListActivated)| {
                    if let Some(p) = state.all_pages().get(ev.index as usize) {
                        open_page(&bus, &nav, &editor, &suggest, p.page_name());
                    }
                }) on CreateCell(|ev: event!(CreateCell)| {
                    ui! {
                        page_directory_row(
                            bus.clone(),
                            ev.item.clone(),
                            state.clone(),
                            editor.clone(),
                            suggest.clone(),
                            nav.clone(),
                        )
                    }
                })
            }
        }
    }
}

#[compose]
fn page_directory_row(
    bus: model!(CoreBus),
    cell: model!(ListItem),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Row (
            width: Dimension::FULL,
            height: 38,
            padding: (12, 4),
            gap: 10,
            align: AlignItems::Center,
            bg_color: ${
                let is_ctx = cell
                    .id()
                    .and_then(|id| state.all_pages().get_by_id(id))
                    .is_some_and(|p| {
                        state
                            .page_context_menu()
                            .is_some_and(|m| m.targets(PageContextSource::AllPages, &p.page_name()))
                    });
                if is_ctx {
                    ThemedColor::Token(tokens::LINK_BG)
                } else {
                    ThemedColor::Token(tokens::CARD_BG)
                }
            },
            border_color: ${
                let is_ctx = cell
                    .id()
                    .and_then(|id| state.all_pages().get_by_id(id))
                    .is_some_and(|p| {
                        state
                            .page_context_menu()
                            .is_some_and(|m| m.targets(PageContextSource::AllPages, &p.page_name()))
                    });
                if is_ctx {
                    ThemedColor::Token(ColorToken::Primary)
                } else {
                    ThemedColor::Token(tokens::HAIRLINE)
                }
            },
            border_width: 1,
            border_radius: 8
        ) {
            Row (width: Dimension::Auto, grow: 1, gap: 8, align: AlignItems::Center) {
                LucideIcon (
                    frame: 13,
                    shrink: 0,
                    icon: ${
                        match cell.id().and_then(|id| state.all_pages().get_by_id(id)) {
                            Some(p) if p.pinned() => Lucide::Star,
                            Some(p) if p.journal_day().is_some() => Lucide::Calendar,
                            _ => Lucide::FileText,
                        }
                    },
                    color: ${
                        if cell
                            .id()
                            .and_then(|id| state.all_pages().get_by_id(id))
                            .is_some_and(|p| p.pinned())
                        {
                            ThemedColor::from(ColorToken::Tertiary)
                        } else {
                            ThemedColor::from(tokens::TEXT_FAINT)
                        }
                    }
                )
                Text (
                    text: ${
                        cell.id()
                            .and_then(|id| state.all_pages().get_by_id(id))
                            .map(|p| p.page_name())
                            .unwrap_or_default()
                    },
                    width: Dimension::Auto,
                    grow: 1,
                    font_size: 14,
                    text_color: ColorToken::OnSurface,
                    paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis)
                )
            }
            Text (
                text: ${
                    cell.id()
                        .and_then(|id| state.all_pages().get_by_id(id))
                        .map(|p| format!("{} 块 · {} 反链", p.block_count(), p.backlink_count()))
                        .unwrap_or_default()
                },
                width: 112,
                shrink: 0,
                font: FontToken::Mono,
                font_size: 11,
                text_color: tokens::TEXT_FAINT,
                paragraph: ParagraphStyle::label_end().with_overflow(TextOverflow::Ellipsis)
            )
        } on Tap {
            if let Some(p) = cell.id().and_then(|id| state.all_pages().get_by_id(id)) {
                open_page(&bus, &nav, &editor, &suggest, p.page_name());
            }
        } on PointerDown(|ev: event!(PointerDown)| {
            if ev.button == PointerButton::Secondary
                && let Some(p) = cell.id().and_then(|id| state.all_pages().get_by_id(id))
            {
                state.open_page_context_menu(
                    p.page_name(),
                    ev.x,
                    ev.y,
                    PageContextSource::AllPages,
                );
                true
            } else {
                false
            }
        })
    }
}
