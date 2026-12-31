mod calendar;
mod link;
mod slash;
use calendar::calendar;
use link::link_list;
use slash::command_list;

use crate::models::{ActiveEditor, EditorSuggestion, SuggestionMenu};
use crate::theme::tokens;
use mirui::prelude::*;
use mirui::ui::widgets::popover::{AnchorTarget, DismissPolicy, Placement, Popover};
pub(crate) use slash::sync_command_menu;

const CARET_GAP: i32 = 4;
const MENU_PADDING: i32 = 7;
const BORDER: i32 = 1;

#[compose]
pub fn suggest_popover_card(
    anchor_entity: Option<Entity>,
    menu: SuggestionMenu,
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
) -> Entity {
    let slash = menu == SuggestionMenu::Slash;
    let picking = menu.calendar_date().is_some();
    let anchor = match anchor_entity {
        Some(target) => AnchorTarget::Caret(target),
        None => AnchorTarget::Point(Point {
            x: Fixed::from_int(284),
            y: Fixed::from_int(220),
        }),
    };
    let popover = Popover::new(anchor)
        .with_placement(Placement::BottomStart)
        .with_offset(Fixed::from_int(CARET_GAP))
        .with_dismiss(DismissPolicy::PassThrough);

    ui! {
        View (
            width: 332,
            padding: if slash || picking { Padding::px(MENU_PADDING) } else { Padding::hv_px(12, 10) },
            bg_color: tokens::CANVAS,
            border: (ColorToken::Outline, BORDER),
            border_radius: 10
        ) [PointerFocus::Preserve, popover] on Popover::Dismissed {
            suggest.close();
        } {
            if picking {
                calendar(editor.clone(), suggest.clone())
            } else {
                if slash {
                    command_list(editor.clone(), suggest.clone())
                } else {
                    link_list(editor.clone(), suggest.clone())
                }
            }
        }
    }
}
