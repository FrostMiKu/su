use mirui::prelude::*;
use mirui::ui::widgets::lazy_list::CreateCell;
use mirui::ui::widgets::list_selection::Activated as ListActivated;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::tree_view::{
    TreeCollapseRequested, TreeExpandRequested, TreeNavigation,
};
use mirui::ui::widgets::{ListItem, ListSelection, ParagraphStyle, Scrollbar};

use crate::bridge::{CoreBus, open_page};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route};
use crate::theme::tokens;
use crate::views::styles::{SECTION_LABEL, TWO_LINE_SNIPPET};

#[compose]
pub fn today_pages_tab(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (width: Dimension::FULL, grow: 1.0, gap: 6) {
            Text ("今日链接页面", style: SECTION_LABEL)
            if ${ state.day_pages_len() == 0 } {
                Text (
                    "今天暂未链接其他页面，输入 [[页面名]] 或 #标签 即可建立关联。",
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: TWO_LINE_SNIPPET
                )
            } else {
                LazyList (
                    items: state.day_pages(),
                    width: Dimension::FULL,
                    grow: 1.0,
                    item_extent: Fixed::from_int(32)
                ) [
                    ListSelection::single(),
                    Scrollbar::vertical(),
                ] on ListSelection::Activated(|ev: event!(ListActivated)| {
                    if let Some(p) = state.day_pages().get(ev.index as usize) {
                        open_page(&bus, &nav, &editor, &suggest, p.page_name());
                    }
                }) on CreateCell(|ev: event!(CreateCell)| {
                    ui! {
                        day_page_row(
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
fn day_page_row(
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
            height: 28,
            padding: (8, 2),
            justify: JustifyContent::SpaceBetween,
            align: AlignItems::Center,
            bg_color: tokens::SIDEBAR,
            border_radius: 6
        ) on Tap {
            if let Some(p) = cell.id().and_then(|id| state.day_pages().get_by_id(id)) {
                open_page(&bus, &nav, &editor, &suggest, p.page_name());
            }
        } {
            Text (
                text: ${
                    cell.id()
                        .and_then(|id| state.day_pages().get_by_id(id))
                        .map(|p| {
                            let prefix = if p.has_hashtag() && !p.has_wikilink() { "# " } else { "· " };
                            format!("{prefix}{}", p.page_name())
                        })
                        .unwrap_or_default()
                },
                font_size: 13,
                text_color: ColorToken::OnSurface,
                paragraph: ParagraphStyle::label_start()
            )
            Text (
                text: ${
                    cell.id()
                        .and_then(|id| state.day_pages().get_by_id(id))
                        .map(|p| format!("{}", p.backlink_count()))
                        .unwrap_or_default()
                },
                font_size: 11,
                text_color: tokens::TEXT_FAINT,
                paragraph: ParagraphStyle::label_end()
            )
        }
    }
}

#[compose]
pub fn tag_tree_tab(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (width: Dimension::FULL, grow: 1.0, gap: 6) {
            Text ("多级标签树", style: SECTION_LABEL)
            if ${ state.tag_rows_len() == 0 } {
                Text (
                    "使用 #父标签/子标签 即可构建层级目录。",
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: TWO_LINE_SNIPPET
                )
            } else {
                LazyList (
                    items: state.tag_rows(),
                    width: Dimension::FULL,
                    grow: 1.0,
                    item_extent: Fixed::from_int(30)
                ) [
                    ListSelection::single(),
                    TreeNavigation::new(),
                    Scrollbar::vertical(),
                ] on TreeExpandRequested(|ev: event!(TreeExpandRequested)| {
                    state.expand_tag_row(ev.index as usize);
                }) on TreeCollapseRequested(|ev: event!(TreeCollapseRequested)| {
                    state.collapse_tag_row(ev.index as usize);
                }) on ListSelection::Activated(|ev: event!(ListActivated)| {
                    if let Some(tag) = state.tag_rows().get(ev.index as usize) {
                        open_page(&bus, &nav, &editor, &suggest, tag.full_path());
                    }
                }) on CreateCell(|ev: event!(CreateCell)| {
                    ui! {
                        tag_tree_row(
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
fn tag_tree_row(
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
            height: 28,
            padding: (6, 2),
            gap: 4,
            align: AlignItems::Center,
            bg_color: tokens::SIDEBAR,
            border_radius: 6
        ) {
            View [PointerFocus::Preserve] on Tap {
                if let Some(tag) = cell.id().and_then(|id| state.tag_rows().get_by_id(id)) {
                    if tag.has_children() {
                        state.toggle_tag_node(tag.node_id());
                    } else {
                        open_page(&bus, &nav, &editor, &suggest, tag.full_path());
                    }
                }
            } {
                TreeGuides (
                    indent: 0,
                    depth: ${
                        cell.id()
                            .and_then(|id| state.tag_rows().get_by_id(id))
                            .map(|t| t.depth())
                            .unwrap_or(0)
                    },
                    has_children: ${
                        cell.id()
                            .and_then(|id| state.tag_rows().get_by_id(id))
                            .map(|t| t.has_children())
                            .unwrap_or(false)
                    },
                    expanded: ${
                        cell.id()
                            .and_then(|id| state.tag_rows().get_by_id(id))
                            .map(|t| t.expanded())
                            .unwrap_or(false)
                    },
                    is_last: ${
                        cell.id()
                            .and_then(|id| state.tag_rows().get_by_id(id))
                            .map(|t| t.is_last())
                            .unwrap_or(true)
                    },
                    guides_mask: ${
                        cell.id()
                            .and_then(|id| state.tag_rows().get_by_id(id))
                            .map(|t| t.guides_mask())
                            .unwrap_or(0)
                    },
                    color: tokens::TEXT_FAINT
                )
            }

            Row (
                grow: 1.0,
                height: Dimension::FULL,
                justify: JustifyContent::SpaceBetween,
                align: AlignItems::Center
            ) on Tap {
                if let Some(tag) = cell.id().and_then(|id| state.tag_rows().get_by_id(id)) {
                    open_page(&bus, &nav, &editor, &suggest, tag.full_path());
                }
            } {
                Text (
                    text: ${
                        cell.id()
                            .and_then(|id| state.tag_rows().get_by_id(id))
                            .map(|t| format!("#{}", t.segment()))
                            .unwrap_or_default()
                    },
                    font_size: 13,
                    text_color: ColorToken::OnSurface,
                    paragraph: ParagraphStyle::label_start()
                )
                Text (
                    text: ${
                        cell.id()
                            .and_then(|id| state.tag_rows().get_by_id(id))
                            .map(|t| format!("{}", t.total_count()))
                            .unwrap_or_default()
                    },
                    font_size: 11,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_end()
                )
            }
        }
    }
}

#[compose]
pub fn on_this_day_tab(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (width: Dimension::FULL, grow: 1.0, gap: 6) {
            Text ("往年今日", style: SECTION_LABEL)
            if ${ state.on_this_day_len() == 0 } {
                Text (
                    "往年今日尚无记录，时间会慢慢把这里填满。",
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: TWO_LINE_SNIPPET
                )
            } else {
                LazyList (
                    items: state.on_this_day(),
                    width: Dimension::FULL,
                    grow: 1.0,
                    item_extent: Fixed::from_int(70)
                ) [
                    ListSelection::single(),
                    Scrollbar::vertical(),
                ] on ListSelection::Activated(|ev: event!(ListActivated)| {
                    if let Some(item) = state.on_this_day().get(ev.index as usize) {
                        open_page(&bus, &nav, &editor, &suggest, item.page_name());
                    }
                }) on CreateCell(|ev: event!(CreateCell)| {
                    ui! {
                        on_this_day_cell(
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
pub fn calendar_days_tab(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (width: Dimension::FULL, grow: 1.0, gap: 6) {
            Text ("日期页面", style: SECTION_LABEL)
            if ${ state.active_days_len() == 0 } {
                Text (
                    "暂无日期页面。",
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_start()
                )
            } else {
                LazyList (
                    items: state.active_days(),
                    width: Dimension::FULL,
                    grow: 1.0,
                    item_extent: Fixed::from_int(32)
                ) [
                    ListSelection::single(),
                    Scrollbar::vertical(),
                ] on ListSelection::Activated(|ev: event!(ListActivated)| {
                    if let Some(day) = state.active_days().get(ev.index as usize) {
                        open_page(&bus, &nav, &editor, &suggest, day.page_name());
                    }
                }) on CreateCell(|ev: event!(CreateCell)| {
                    ui! {
                        calendar_day_cell(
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
fn on_this_day_cell(
    bus: model!(CoreBus),
    cell: model!(ListItem),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (
            width: Dimension::FULL,
            height: 62,
            padding: (10, 8),
            gap: 4,
            bg_color: tokens::CANVAS,
            border: (tokens::HAIRLINE, 1),
            border_radius: 8
        ) on Tap {
            if let Some(item) = cell.id().and_then(|id| state.on_this_day().get_by_id(id)) {
                open_page(&bus, &nav, &editor, &suggest, item.page_name());
            }
        } {
            Text (
                text: ${
                    cell.id()
                        .and_then(|id| state.on_this_day().get_by_id(id))
                        .map(|i| i.page_name())
                        .unwrap_or_default()
                },
                font_size: 11,
                text_color: ColorToken::Tertiary,
                paragraph: ParagraphStyle::label_start()
            )
            Text (
                text: ${
                    cell.id()
                        .and_then(|id| state.on_this_day().get_by_id(id))
                        .map(|i| i.preview())
                        .unwrap_or_default()
                },
                font_size: 12,
                text_color: ColorToken::OnSurface,
                paragraph: TWO_LINE_SNIPPET
            )
        }
    }
}

#[compose]
fn calendar_day_cell(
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
            height: 28,
            padding: (8, 2),
            justify: JustifyContent::SpaceBetween,
            align: AlignItems::Center,
            bg_color: tokens::SIDEBAR,
            border_radius: 6
        ) on Tap {
            if let Some(day) = cell.id().and_then(|id| state.active_days().get_by_id(id)) {
                open_page(&bus, &nav, &editor, &suggest, day.page_name());
            }
        } {
            Text (
                text: ${
                    cell.id()
                        .and_then(|id| state.active_days().get_by_id(id))
                        .map(|d| d.page_name())
                        .unwrap_or_default()
                },
                font_size: 12,
                text_color: ColorToken::OnSurface,
                paragraph: ParagraphStyle::label_start()
            )
            Text (
                text: ${
                    cell.id()
                        .and_then(|id| state.active_days().get_by_id(id))
                        .map(|d| d.meta_label())
                        .unwrap_or_default()
                },
                font_size: 11,
                text_color: tokens::TEXT_FAINT,
                paragraph: ParagraphStyle::label_end()
            )
        }
    }
}
