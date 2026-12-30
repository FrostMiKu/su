use mirui::core::model::ModelItemId;
use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::lazy_list::{CreateCell, ListItem};
use mirui::ui::widgets::list_selection::{Activated as ListActivated, ListKey, ListSelection};
use mirui::ui::widgets::popover::{DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ParagraphStyle, Placeholder, Scrollbar, TextEditing, TextOverflow};

use crate::fonts::{FontChoice, FontRole};
use crate::models::{AppState, AppStateRef, UiPrefs, UiPrefsRef};
use crate::theme::tokens;
use crate::widgets::block_editor::on_single_line_key;
use crate::widgets::lucide::{Lucide, LucideIcon};

fn cell_choice(state: &AppStateRef, id: Option<ModelItemId>) -> Option<FontChoice> {
    state.font_picker_items().get_by_id(id?).map(|item| item.choice())
}

fn select_font(
    state: &AppStateRef,
    prefs: &UiPrefsRef,
    role: FontRole,
    id: Option<ModelItemId>,
) {
    if let Some(choice) = cell_choice(state, id) {
        prefs.set_font_for(role, choice);
        state.close_font_picker();
    }
}

#[compose]
pub fn font_picker_popover(
    role: FontRole,
    anchor: Entity,
    state: model!(AppState),
    prefs: model!(UiPrefs),
) -> Entity {
    let popover = Popover::at_entity(anchor)
        .with_placement(Placement::BottomEnd)
        .with_offset(Fixed::from_int(6))
        .with_flip(true)
        .with_clamp(true)
        .with_dismiss(DismissPolicy::ConsumeOutsideClick);

    ui! {
        Column (
            width: 300,
            padding: (10, 10),
            gap: 8,
            bg_color: tokens::CANVAS,
            border: (ColorToken::Outline, 1),
            border_radius: 10
        ) [popover] on Popover::Dismissed {
            state.close_font_picker();
        } {
            Row (
                width: Dimension::FULL,
                padding: (8, 4),
                gap: 6,
                align: AlignItems::Center,
                bg_color: tokens::INPUT_BG,
                border: (tokens::HAIRLINE, 1),
                border_radius: 7,
                shrink: 0
            ) {
                View (frame: 13, shrink: 0) [
                    LucideIcon::new(Lucide::Search, tokens::TEXT_FAINT)
                ]
                TextInput (
                    grow: 1.0,
                    height: 24,
                    padding: (2, 2),
                    bg_color: Color::rgba(0, 0, 0, 0),
                    border_radius: 0,
                    focus_border_color: Color::rgba(0, 0, 0, 0),
                    font_size: 12
                ) [
                    TextEditing::new(state.font_search_doc()),
                    TextInputCaret::new(),
                    Placeholder::new(format!("搜索{}", role.label())),
                ] on Key(on_single_line_key::callback(state.font_search_doc()))
            }

            if ${ state.font_picker_items_len() == 0 } {
                View (
                    width: Dimension::FULL,
                    height: 72,
                    justify: JustifyContent::Center,
                    align: AlignItems::Center
                ) {
                    Text (
                        "未找到匹配的字体",
                        font_size: 12,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label()
                    )
                }
            } else {
                LazyList (
                    items: state.font_picker_items(),
                    width: Dimension::FULL,
                    height: 256,
                    item_extent: Fixed::from_int(32)
                ) [
                    ListSelection::single(),
                    Scrollbar::vertical().with_track_color(None),
                ] on ListSelection::Activated(|ev: event!(ListActivated)| {
                    if let ListKey::Item(id) = ev.key {
                        select_font(&state, &prefs, role, Some(id));
                    }
                }) on CreateCell(|ev: event!(CreateCell)| {
                    ui! {
                        font_picker_option_row(
                            role,
                            ev.item.clone(),
                            state.clone(),
                            prefs.clone(),
                        )
                    }
                })
            }
        }
    }
}

#[compose]
fn font_picker_option_row(
    role: FontRole,
    cell: model!(ListItem),
    state: model!(AppState),
    prefs: model!(UiPrefs),
) -> Entity {
    ui! {
        Row (
            width: Dimension::FULL,
            height: 32,
            padding: (8, 4),
            justify: JustifyContent::SpaceBetween,
            align: AlignItems::Center,
            gap: 8,
            border_radius: 6,
            bg_color: ${
                if cell.is_active() || cell_choice(&state, cell.id()) == Some(prefs.font_for(role)) {
                    ThemedColor::Token(tokens::NAV_ACTIVE)
                } else {
                    ThemedColor::Token(tokens::CANVAS)
                }
            }
        ) [HitTarget, PointerFocus::Preserve] on Tap {
            select_font(&state, &prefs, role, cell.id());
        } {
            Text (
                text: ${
                    cell_choice(&state, cell.id()).map(|choice| choice.label().to_owned()).unwrap_or_default()
                },
                grow: 1.0,
                font_size: 12,
                text_color: ColorToken::OnSurface,
                paragraph: ParagraphStyle::label_start().with_overflow(TextOverflow::Ellipsis)
            )
            Row (gap: 6, align: AlignItems::Center, shrink: 0) {
                if ${ cell_choice(&state, cell.id()).and_then(FontChoice::badge).is_some() } {
                    View (
                        padding: (6, 1),
                        bg_color: tokens::LINK_BG,
                        border_radius: 4,
                        shrink: 0
                    ) {
                        Text (
                            text: ${ cell_choice(&state, cell.id()).and_then(FontChoice::badge).unwrap_or_default().to_owned() },
                            font_size: 10,
                            text_color: tokens::LINK_FG,
                            paragraph: ParagraphStyle::label()
                        )
                    }
                }
                if ${ cell_choice(&state, cell.id()) == Some(prefs.font_for(role)) } {
                    View (frame: 12, shrink: 0) [
                        LucideIcon::new(Lucide::Check, ColorToken::Primary).with_stroke(2.4)
                    ]
                }
            }
        }
    }
}
