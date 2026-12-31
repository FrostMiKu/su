use chrono::{DateTime, Datelike, Local, NaiveDate};
use mirui::input::event::focus::FocusChanged;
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
use crate::models::{
    ActiveEditor, ActiveEditorRef, AppState, AppStateRef, CoreBusRef, EditorSuggestion, EditorSuggestionRef,
    NavPathRef, PageContextSource, Route, UiPrefs,
};
use crate::theme::tokens;
use crate::views::styles::{PRIMARY_BTN, SUBTLE_BTN, TWO_LINE_SNIPPET};
use crate::widgets::block_editor::on_single_line_key;
use crate::widgets::lucide::{Lucide, LucideIcon};

const BACKLINKS_WIDTH: i32 = 60;
const LAST_EDIT_WIDTH: i32 = 88;

fn edit_date_label(timestamp: Option<i64>, today: NaiveDate) -> String {
    let Some(date) = timestamp
        .and_then(DateTime::from_timestamp_millis)
        .map(|time| time.with_timezone(&Local).date_naive())
    else {
        return "—".into();
    };
    if date == today {
        "今天".into()
    } else if Some(date) == today.pred_opt() {
        "昨天".into()
    } else if date.year() == today.year() {
        format!("{}月{}日", date.month(), date.day())
    } else {
        date.to_string()
    }
}

#[mirui::component]
#[derive(Clone, Copy)]
struct DirectoryInput;

fn submit_new_page_input(
    bus: &CoreBusRef,
    state: &AppStateRef,
    editor: &ActiveEditorRef,
    suggest: &EditorSuggestionRef,
    nav: &NavPathRef,
) {
    let name = state.new_page_input().read(|s| s.trim().to_string());
    if name.is_empty() {
        return;
    }
    let _ = state.new_page_input().set_text("");
    if !state.has_canonical_page(&name) {
        bus.send(CoreCmd::CreatePage {
            page_name: name.clone(),
        });
    }
    open_page(bus, nav, editor, suggest, name);
}

/// Global full-text search view across all journal entries and standalone pages.
#[compose]
pub fn search_page(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let focused = Signal::new(false);
    let focus_border = focused.clone();
    ui! {
        Column (
            grow: 1.0,
            width: Dimension::FULL,
            align: AlignItems::Center,
            padding: (36, 20),
            bg_color: tokens::CANVAS
        ) {
            Column (
                width: Dimension::FULL,
                max_width: ${ Dimension::px(prefs.content_max_width()) },
                grow: 1.0,
                gap: 16
            ) {
                // Header
                Row (
                    width: Dimension::FULL,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center,
                    shrink: 0
                ) {
                    Text (
                        "搜索",
                        font_size: 24,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    if ${ state.search_hits_len() > 0 } {
                        View (
                            padding: (10, 3),
                            bg_color: tokens::CARD_BG,
                            border: (tokens::HAIRLINE, 1),
                            border_radius: 12,
                            shrink: 0
                        ) {
                            Text (
                                text: ${ format!("{} 条结果", state.search_hits_len()) },
                                font: FontToken::Mono,
                                font_size: 11,
                                text_color: ColorToken::OnSurfaceVariant,
                                paragraph: ParagraphStyle::label()
                            )
                        }
                    }
                }

                // Search bar
                Row (
                    width: Dimension::FULL,
                    height: 44,
                    padding: (14, 4),
                    gap: 10,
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
                    border_radius: 10,
                    shrink: 0
                ) {
                    View (frame: 15, shrink: 0) [
                        LucideIcon::new(Lucide::Search, ColorToken::OnSurfaceVariant)
                    ]
                    TextInput (
                        grow: 1.0,
                        height: 32,
                        padding: (2, 4),
                        focus_border_color: Color::rgba(0, 0, 0, 0),
                        font_size: 15
                    ) [
                        TextEditing::new(state.search_query()),
                        TextInputCaret::new(),
                        Placeholder::new("搜索页面标题、别名或正文内容…"),
                    ]
                    on FocusChanged(|ev: event!(FocusChanged)| {
                        focused.set(ev.focused);
                    })
                    on Key(on_single_line_key::callback(state.search_query()))

                    if ${
                        let _ = state.search_query().revision();
                        state.search_query().read(|s| !s.is_empty())
                    } {
                        Button (
                            frame: (24, 24),
                            border_radius: 6,
                            size: ButtonSize::Custom,
                            justify: JustifyContent::Center,
                            align: AlignItems::Center,
                            normal_color: tokens::INPUT_BG,
                            pressed_color: tokens::NAV_ACTIVE
                        ) [PointerFocus::Preserve] on Tap {
                            let _ = state.search_query().set_text("");
                        } {
                            View (frame: 13, shrink: 0) [
                                LucideIcon::new(Lucide::X, tokens::TEXT_FAINT)
                            ]
                        }
                    }
                }

                // Results list or calm empty state
                if ${ state.search_hits_len() == 0 } {
                    Column (
                        width: Dimension::FULL,
                        padding: (32, 44),
                        gap: 8,
                        align: AlignItems::Center,
                        bg_color: tokens::CARD_BG,
                        border: (tokens::HAIRLINE, 1),
                        border_radius: 10,
                        shrink: 0
                    ) {
                        View (frame: 20, shrink: 0) [
                            LucideIcon::new(Lucide::Search, tokens::TEXT_FAINT)
                        ]
                        Text (
                            text: ${
                                let _ = state.search_query().revision();
                                if state.search_query().read(|s| !s.trim().is_empty()) {
                                    "未找到匹配的内容"
                                } else {
                                    "输入关键词即时检索工作区"
                                }
                            },
                            font_size: 14,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label()
                        )
                        Text (
                            text: ${
                                let _ = state.search_query().revision();
                                if state.search_query().read(|s| !s.trim().is_empty()) {
                                    "试试精简关键词或换个相近表述"
                                } else {
                                    "支持检索所有日记、主题页面、别名与双链正文"
                                }
                            },
                            font_size: 12,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label()
                        )
                    }
                } else {
                    LazyList (
                        items: state.search_hits(),
                        width: Dimension::FULL,
                        grow: 1.0,
                        item_extent: Fixed::from_int(82)
                    ) [
                        ListSelection::single(),
                        Scrollbar::vertical().with_track_color(None),
                    ] on ListSelection::Activated(|ev: event!(ListActivated)| {
                        if let Some(hit) = state.search_hits().get(ev.index as usize) {
                            open_page(&bus, &nav, &editor, &suggest, hit.page_name());
                        }
                    }) on CreateCell(|ev: event!(CreateCell)| {
                        ui! {
                            search_hit_row(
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
fn search_hit_row(
    bus: model!(CoreBus),
    cell: model!(ListItem),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (
            width: Dimension::FULL,
            height: 82,
            bg_color: tokens::CANVAS
        ) {
            Column (
                width: Dimension::FULL,
                grow: 1.0,
                padding: (10, 10),
                gap: 6,
                justify: JustifyContent::Center,
                bg_color: tokens::CANVAS,
                border_radius: 7
            ) on Tap {
                if let Some(hit) = cell.id().and_then(|id| state.search_hits().get_by_id(id)) {
                    open_page(&bus, &nav, &editor, &suggest, hit.page_name());
                }
            } {
                Row (
                    width: Dimension::FULL,
                    gap: 8,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Row (width: Dimension::Auto, grow: 1, gap: 6, align: AlignItems::Center) {
                        LucideIcon (
                            frame: 13,
                            shrink: 0,
                            icon: ${
                                if cell
                                    .id()
                                    .and_then(|id| state.search_hits().get_by_id(id))
                                    .is_some_and(|h| h.is_journal_day())
                                {
                                    Lucide::Calendar
                                } else {
                                    Lucide::FileText
                                }
                            },
                            color: ThemedColor::from(ColorToken::Primary)
                        )
                        Text (
                            text: ${
                                cell.id()
                                    .and_then(|id| state.search_hits().get_by_id(id))
                                    .map(|h| h.display_page())
                                    .unwrap_or_default()
                            },
                            width: Dimension::Auto,
                            grow: 1,
                            font_size: 12,
                            text_color: ColorToken::Primary,
                            paragraph: ParagraphStyle::label_start()
                                .with_overflow(TextOverflow::Ellipsis)
                        )
                    }
                    Text (
                        text: ${
                            cell.id()
                                .and_then(|id| state.search_hits().get_by_id(id))
                                .map(|h| h.time_label())
                                .unwrap_or_default()
                        },
                        shrink: 0,
                        font: FontToken::Mono,
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_end()
                    )
                }
                Text (
                    text: ${
                        cell.id()
                            .and_then(|id| state.search_hits().get_by_id(id))
                            .map(|h| h.clean_snippet())
                            .unwrap_or_default()
                    },
                    width: Dimension::FULL,
                    font_size: 13,
                    text_color: ColorToken::OnSurface,
                    paragraph: TWO_LINE_SNIPPET
                )
            }
            View (width: Dimension::FULL, height: 1, bg_color: tokens::HAIRLINE, shrink: 0)
        }
    }
}

/// Complete unified Page directory with editorial header, live filter/create bar, and clean tabular list.
#[compose]
pub fn all_pages_page(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let focused = Signal::new(false);
    let focus_border = focused.clone();
    ui! {
        Column (
            grow: 1.0,
            width: Dimension::FULL,
            align: AlignItems::Center,
            padding: (36, 20),
            bg_color: tokens::CANVAS
        ) {
            Column (
                width: Dimension::FULL,
                max_width: ${ Dimension::px(prefs.content_max_width()) },
                grow: 1.0,
                gap: 16
            ) {
                // Editorial Header
                Row (
                    width: Dimension::FULL,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center,
                    shrink: 0
                ) {
                    Text (
                        "全部页面",
                        font_size: 24,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    View (
                        padding: (10, 3),
                        bg_color: tokens::CARD_BG,
                        border: (tokens::HAIRLINE, 1),
                        border_radius: 12,
                        shrink: 0
                    ) {
                        Text (
                            text: ${
                                let _ = state.new_page_input().revision();
                                let filtering = state.new_page_input().read(|s| !s.trim().is_empty());
                                if filtering {
                                    format!("筛选 {} / {} 个页面", state.directory_len(), state.all_pages_len())
                                } else {
                                    format!("共 {} 个页面", state.all_pages_len())
                                }
                            },
                            font: FontToken::Mono,
                            font_size: 11,
                            text_color: ColorToken::OnSurfaceVariant,
                            paragraph: ParagraphStyle::label()
                        )
                    }
                }

                // Unified Filter & Create Bar
                Row (
                    width: Dimension::FULL,
                    height: 44,
                    padding: (14, 4),
                    gap: 10,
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
                    border_radius: 10,
                    shrink: 0
                ) {
                    View (frame: 15, shrink: 0) [
                        LucideIcon::new(Lucide::Search, ColorToken::OnSurfaceVariant)
                    ]
                    TextInput (
                        grow: 1.0,
                        height: 32,
                        padding: (2, 4),
                        focus_border_color: Color::rgba(0, 0, 0, 0),
                        font_size: 14
                    ) [
                        DirectoryInput,
                        TextEditing::new(state.new_page_input()),
                        TextInputCaret::new(),
                        Placeholder::new("筛选页面，或输入新名称按回车新建…"),
                    ]
                    on FocusChanged(|ev: event!(FocusChanged)| {
                        focused.set(ev.focused);
                    })
                    on Key(on_single_line_key::callback(state.new_page_input()))
                    on TextEditing::Submitted {
                        submit_new_page_input(&bus, &state, &editor, &suggest, &nav);
                    }

                    if ${
                        let _ = state.new_page_input().revision();
                        state.new_page_input().read(|s| !s.is_empty())
                    } {
                        Button (
                            frame: (24, 24),
                            border_radius: 6,
                            size: ButtonSize::Custom,
                            justify: JustifyContent::Center,
                            align: AlignItems::Center,
                            normal_color: tokens::INPUT_BG,
                            pressed_color: tokens::NAV_ACTIVE
                        ) [PointerFocus::Preserve] on Tap {
                            let _ = state.new_page_input().set_text("");
                        } {
                            View (frame: 13, shrink: 0) [
                                LucideIcon::new(Lucide::X, tokens::TEXT_FAINT)
                            ]
                        }
                    }

                    if ${
                        let _ = state.new_page_input().revision();
                        let name = state.new_page_input().read(|s| s.trim().to_string());
                        !name.is_empty() && !state.has_canonical_page(&name)
                    } {
                        Button (
                            text: "新建页面",
                            style: PRIMARY_BTN,
                            height: 28,
                            size: ButtonSize::Compact
                        ) on Tap {
                            submit_new_page_input(&bus, &state, &editor, &suggest, &nav);
                        }
                    }
                    if ${
                        let _ = state.new_page_input().revision();
                        let name = state.new_page_input().read(|s| s.trim().to_string());
                        !name.is_empty() && state.has_canonical_page(&name)
                    } {
                        Button (
                            text: "打开页面",
                            style: SUBTLE_BTN,
                            height: 28,
                            size: ButtonSize::Compact
                        ) on Tap {
                            submit_new_page_input(&bus, &state, &editor, &suggest, &nav);
                        }
                    }
                    if ${
                        let _ = state.new_page_input().revision();
                        state.new_page_input().read(|s| s.trim().is_empty())
                    } {
                        Button (
                            text: "新建页面",
                            style: SUBTLE_BTN,
                            height: 28,
                            size: ButtonSize::Compact
                        ) on Tap(|inputs: query!(Entity, DirectoryInput), commands: commands!()| {
                            if let Some((entity, _)) = inputs.into_iter().next() {
                                commands.focus(entity);
                            }
                        })
                    }
                }

                // Clean hairline-separated directory table
                if ${ state.directory_len() == 0 } {
                    Column (
                        width: Dimension::FULL,
                        padding: (32, 44),
                        gap: 10,
                        align: AlignItems::Center,
                        bg_color: tokens::CARD_BG,
                        border: (tokens::HAIRLINE, 1),
                        border_radius: 10,
                        shrink: 0
                    ) {
                        View (frame: 20, shrink: 0) [
                            LucideIcon::new(Lucide::Files, tokens::TEXT_FAINT)
                        ]
                        Text (
                            text: ${
                                let _ = state.new_page_input().revision();
                                if state.new_page_input().read(|s| !s.trim().is_empty()) {
                                    "未找到匹配的页面"
                                } else {
                                    "工作区暂无页面"
                                }
                            },
                            font_size: 14,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label()
                        )
                        if ${
                            let _ = state.new_page_input().revision();
                            state.new_page_input().read(|s| !s.trim().is_empty())
                        } {
                            Button (
                                text: ${
                                    let _ = state.new_page_input().revision();
                                    let name = state.new_page_input().read(|s| s.trim().to_string());
                                    format!("新建页面「{name}」")
                                },
                                style: PRIMARY_BTN,
                                size: ButtonSize::Compact
                            ) on Tap {
                                submit_new_page_input(&bus, &state, &editor, &suggest, &nav);
                            }
                        } else {
                            Text (
                                "在上方输入页面名称，按回车即可新建",
                                font_size: 12,
                                text_color: tokens::TEXT_FAINT,
                                paragraph: ParagraphStyle::label()
                            )
                        }
                    }
                } else {
                    Column (
                        width: Dimension::FULL,
                        grow: 1.0,
                        bg_color: tokens::CANVAS
                    ) {
                        // Quiet editorial column header (right padding accounts for 6px scrollbar gutter)
                        Row (
                            width: Dimension::FULL,
                            height: 28,
                            padding: Padding {
                                top: Dimension::px(0),
                                right: Dimension::px(14),
                                bottom: Dimension::px(0),
                                left: Dimension::px(8),
                            },
                            gap: 12,
                            align: AlignItems::Center,
                            shrink: 0
                        ) {
                            Text (
                                "页面",
                                grow: 1,
                                font_size: 11,
                                text_color: tokens::TEXT_FAINT,
                                paragraph: ParagraphStyle::label_start()
                            )
                            Text (
                                "反向链接",
                                width: BACKLINKS_WIDTH,
                                shrink: 0,
                                font_size: 11,
                                text_color: tokens::TEXT_FAINT,
                                paragraph: ParagraphStyle::label_end()
                            )
                            Text (
                                "最近编辑",
                                width: LAST_EDIT_WIDTH,
                                shrink: 0,
                                font_size: 11,
                                text_color: tokens::TEXT_FAINT,
                                paragraph: ParagraphStyle::label_end()
                            )
                        }
                        Divider (color: tokens::HAIRLINE)

                        LazyList (
                            items: state.directory_pages(),
                            width: Dimension::FULL,
                            grow: 1.0,
                            item_extent: Fixed::from_int(46)
                        ) [
                            ListSelection::single(),
                            Scrollbar::vertical().with_track_color(None),
                        ] on ListSelection::Activated(|ev: event!(ListActivated)| {
                            if let Some(p) = state.directory_pages().get(ev.index as usize) {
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
    }
}

#[compose]
fn page_directory_row(
    bus: model!(CoreBus),
    cell: model!(ListItem),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    ui! {
        Column (
            width: Dimension::FULL,
            height: 46,
            bg_color: tokens::CANVAS
        ) {
            Row (
                width: Dimension::FULL,
                grow: 1.0,
                padding: (7, 0),
                gap: 12,
                align: AlignItems::Center,
                border_radius: 6,
                bg_color: ${
                    let is_ctx = cell
                        .id()
                        .and_then(|id| state.directory_pages().get_by_id(id))
                        .is_some_and(|p| {
                            state
                                .page_context_menu()
                                .is_some_and(|m| m.targets(PageContextSource::AllPages, &p.page_name()))
                        });
                    if is_ctx {
                        ThemedColor::Token(tokens::LINK_BG)
                    } else {
                        ThemedColor::Token(tokens::CANVAS)
                    }
                },
                border_color: ${
                    let is_ctx = cell
                        .id()
                        .and_then(|id| state.directory_pages().get_by_id(id))
                        .is_some_and(|p| {
                            state
                                .page_context_menu()
                                .is_some_and(|m| m.targets(PageContextSource::AllPages, &p.page_name()))
                        });
                    if is_ctx {
                        ThemedColor::Token(ColorToken::Primary)
                    } else {
                        ThemedColor::from(Color::rgba(0, 0, 0, 0))
                    }
                },
                border_width: 1
            ) {
                Row (width: Dimension::Auto, grow: 1, gap: 9, align: AlignItems::Center) {
                    LucideIcon (
                        frame: 14,
                        shrink: 0,
                        icon: ${
                            match cell.id().and_then(|id| state.directory_pages().get_by_id(id)) {
                                Some(p) if p.pinned() => Lucide::Star,
                                Some(p) if p.journal_day().is_some() => Lucide::Calendar,
                                _ => Lucide::FileText,
                            }
                        },
                        color: ${
                            match cell.id().and_then(|id| state.directory_pages().get_by_id(id)) {
                                Some(p) if p.pinned() => ThemedColor::from(ColorToken::Tertiary),
                                Some(p) if p.journal_day().is_some() => {
                                    ThemedColor::from(ColorToken::Primary)
                                }
                                _ => ThemedColor::from(tokens::TEXT_FAINT),
                            }
                        }
                    )
                    Row (width: Dimension::Auto, grow: 1, gap: 0, align: AlignItems::Center) {
                        Text (
                            text: ${
                                cell.id()
                                    .and_then(|id| state.directory_pages().get_by_id(id))
                                    .map(|p| p.page_name())
                                    .unwrap_or_default()
                            },
                            shrink: 1,
                            font_size: 13,
                            text_color: ${
                                let is_ctx = cell
                                    .id()
                                    .and_then(|id| state.directory_pages().get_by_id(id))
                                    .is_some_and(|p| {
                                        state.page_context_menu().is_some_and(|m| {
                                            m.targets(PageContextSource::AllPages, &p.page_name())
                                        })
                                    });
                                if is_ctx {
                                    ColorToken::Primary
                                } else {
                                    ColorToken::OnSurface
                                }
                            },
                            paragraph: ParagraphStyle::label_start()
                                .with_overflow(TextOverflow::Ellipsis)
                        )
                        Text (
                            text: ${
                                cell.id()
                                    .and_then(|id| state.directory_pages().get_by_id(id))
                                    .map(|p| p.alias_suffix())
                                    .unwrap_or_default()
                            },
                            shrink: 1,
                            font_size: 11,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                                .with_overflow(TextOverflow::Ellipsis)
                        )
                    }
                }
                Text (
                    text: ${
                        cell.id()
                            .and_then(|id| state.directory_pages().get_by_id(id))
                            .map(|p| {
                                let n = p.backlink_count();
                                if n > 0 { n.to_string() } else { "—".to_string() }
                            })
                            .unwrap_or_default()
                    },
                    width: BACKLINKS_WIDTH,
                    shrink: 0,
                    font: FontToken::Mono,
                    font_size: 12,
                    text_color: ${
                        if cell
                            .id()
                            .and_then(|id| state.directory_pages().get_by_id(id))
                            .is_some_and(|p| p.backlink_count() > 0)
                        {
                            ColorToken::Primary
                        } else {
                            tokens::TEXT_FAINT
                        }
                    },
                    paragraph: ParagraphStyle::label_end()
                )
                Text (
                    text: ${
                        cell.id()
                            .and_then(|id| state.directory_pages().get_by_id(id))
                            .map(|p| edit_date_label(p.last_edited_at(), state.directory_day()))
                            .unwrap_or_default()
                    },
                    width: LAST_EDIT_WIDTH,
                    shrink: 0,
                    font_size: 12,
                    text_color: tokens::TEXT_FAINT,
                    paragraph: ParagraphStyle::label_end()
                )
            } on Tap {
                if let Some(p) = cell.id().and_then(|id| state.directory_pages().get_by_id(id)) {
                    open_page(&bus, &nav, &editor, &suggest, p.page_name());
                }
            } on PointerDown(|ev: event!(PointerDown)| {
                if ev.button == PointerButton::Secondary
                    && let Some(p) = cell.id().and_then(|id| state.directory_pages().get_by_id(id))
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
            View (width: Dimension::FULL, height: 1, bg_color: tokens::HAIRLINE, shrink: 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn directory_dates_use_local_calendar_days_across_year_boundaries() {
        let label = |year, month, day, today| {
            let time = Local.with_ymd_and_hms(year, month, day, 12, 0, 0).unwrap();
            edit_date_label(Some(time.timestamp_millis()), today)
        };
        let today = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(label(2027, 1, 1, today), "今天");
        assert_eq!(label(2026, 12, 31, today), "昨天");
        assert_eq!(label(2026, 12, 30, today), "2026-12-30");
        let later = NaiveDate::from_ymd_opt(2027, 6, 1).unwrap();
        assert_eq!(label(2027, 1, 1, later), "1月1日");
        assert_eq!(edit_date_label(None, today), "—");
    }
}
