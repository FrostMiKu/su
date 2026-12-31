use crate::dates::{self, WEEKDAYS};
use crate::models::{ActiveEditor, EditorSuggestion};
use crate::theme::tokens;
use crate::views::styles::{GHOST_BTN, PRIMARY_BTN};
use crate::widgets::block_editor::commands::select_date;
use crate::widgets::lucide::{Lucide, LucideIcon};
use chrono::{Datelike, NaiveDate};
use mirui::prelude::*;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, TextStyle};

#[compose]
pub fn calendar(editor: model!(ActiveEditor), suggest: model!(EditorSuggestion)) -> Entity {
    ui! {
        Column (width: Dimension::FULL, shrink: 0) [PointerFocus::Preserve] {
            walk ${ suggest.menu().calendar_date().into_iter().collect::<Vec<_>>() } with selected by selected {
                month(selected, editor.clone(), suggest.clone())
            }
        }
    }
}

#[compose]
fn month(
    selected: NaiveDate,
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
) -> Entity {
    let today = dates::today();
    let weeks = dates::calendar_grid(selected);
    let title = format!("{}年{}月", selected.year(), selected.month());
    let preview = dates::preview(selected);
    ui! {
        Column (width: Dimension::FULL, shrink: 0, gap: 2) [PointerFocus::Preserve] {
            Row (width: Dimension::FULL, align: AlignItems::Center, height: 30) [PointerFocus::Preserve] {
                navigate(selected, -12, suggest.clone())
                navigate(selected, -1, suggest.clone())
                Text (
                    title,
                    grow: 1,
                    font_size: 14,
                    text_color: ColorToken::OnSurface,
                    paragraph: ParagraphStyle::label().with_text_style(TextStyle::PLAIN.bold())
                )
                navigate(selected, 1, suggest.clone())
                navigate(selected, 12, suggest.clone())
            }
            Row (width: Dimension::FULL, height: 20, align: AlignItems::Center, justify: JustifyContent::SpaceBetween) {
                walk WEEKDAYS with label {
                    Text (
                        label,
                        width: 42,
                        font_size: 11,
                        text_color: ColorToken::OnSurfaceVariant,
                        paragraph: ParagraphStyle::label()
                    )
                }
            }
            Column (width: Dimension::FULL, shrink: 0) [PointerFocus::Preserve] {
                walk weeks with week {
                    Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, height: 26) [PointerFocus::Preserve] {
                        walk week with day {
                            day_cell(day, selected, today, editor.clone(), suggest.clone())
                        }
                    }
                }
            }
            Divider (color: tokens::HAIRLINE)
            Row (width: Dimension::FULL, height: 30, align: AlignItems::Center, gap: 6) [PointerFocus::Preserve] {
                Button (text: "今天", style: GHOST_BTN, size: ButtonSize::Custom, text_color: ColorToken::Primary)
                    [PointerFocus::Preserve] on Tap {
                        suggest.show_calendar(dates::today());
                    }
                Text (preview, grow: 1, font_size: 12, text_color: ColorToken::OnSurfaceVariant, paragraph: ParagraphStyle::label())
                Button (text: "插入", style: PRIMARY_BTN, size: ButtonSize::Custom, height: 26)
                    [PointerFocus::Preserve] on Tap {
                        select_date(&editor, &suggest, selected);
                    }
            }
        }
    }
}

#[compose]
fn navigate(selected: NaiveDate, months: i32, suggest: model!(EditorSuggestion)) -> Entity {
    let icon = match months {
        -12 => Lucide::ChevronsLeft,
        -1 => Lucide::ChevronLeft,
        1 => Lucide::ChevronRight,
        _ => Lucide::ChevronsRight,
    };
    ui! {
        Button (
            frame: 28, padding: 0, size: ButtonSize::Custom,
            align: AlignItems::Center, justify: JustifyContent::Center,
            normal_color: tokens::CANVAS, pressed_color: tokens::NAV_ACTIVE, border_radius: 6
        ) [PointerFocus::Preserve] on Tap {
            if let Some(date) = dates::add_months(selected, months) {
                suggest.show_calendar(date);
            }
        } {
            View (frame: 17) [LucideIcon::new(icon, ColorToken::OnSurfaceVariant)]
        }
    }
}

#[compose]
fn day_cell(
    day: NaiveDate,
    selected: NaiveDate,
    today: NaiveDate,
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
) -> Entity {
    let active = day == selected;
    let background = if active {
        ColorToken::Primary
    } else if day == today {
        tokens::LINK_BG
    } else {
        tokens::CANVAS
    };
    let foreground = if active {
        ColorToken::OnPrimary
    } else if day == today {
        ColorToken::Primary
    } else if day.month() != selected.month() {
        tokens::TEXT_FAINT
    } else {
        ColorToken::OnSurface
    };
    let enabled = dates::supported(day);
    let label = if enabled {
        day.day().to_string()
    } else {
        String::new()
    };
    ui! {
        Button (
            frame: (42, 26), padding: 0, size: ButtonSize::Custom,
            border_radius: 6, normal_color: background, pressed_color: tokens::NAV_ACTIVE,
            align: AlignItems::Center, justify: JustifyContent::Center
        ) [PointerFocus::Preserve] on Tap {
            if enabled {
                select_date(&editor, &suggest, day);
            }
        } {
            Text (
                label, font_size: 13, text_color: foreground, paragraph: ParagraphStyle::label()
            )
        }
    }
}
