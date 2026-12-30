use mirui::prelude::*;
use mirui::ui::widgets::{Button, ParagraphStyle, Text, TextOverflow, TextWrap};

use crate::theme::tokens;

/// Subtle top workspace bar above the writing canvas.
pub const CANVAS_HEADER: StylePreset = style!(
    height: 44,
    width: Dimension::FULL,
    padding: (20, 6),
    bg_color: ColorToken::Surface,
    shrink: 0
);

/// Clean, low-elevation panel for backlinks, settings groups, and empty states.
pub const PANEL_CARD: StylePreset = style!(
    width: Dimension::FULL,
    padding: (16, 14),
    bg_color: ThemedColor::Token(tokens::CARD_BG),
    border: (ColorToken::Outline, 1),
    border_radius: 10,
    shrink: 0
);

/// Structured settings group container with hairline border and crisp corners.
pub const SETTINGS_CARD: StylePreset = style!(
    width: Dimension::FULL,
    padding: (18, 16),
    bg_color: ThemedColor::Token(tokens::CARD_BG),
    border: (ColorToken::Outline, 1),
    border_radius: 12,
    shrink: 0
);

/// Primary action button (editorial slate-indigo).
pub const PRIMARY_BTN: StylePreset<Button> = style!(
    height: 30,
    padding: (14, 4),
    border_radius: 7,
    font_size: 13,
    normal_color: ColorToken::Primary,
    pressed_color: ColorToken::Secondary,
    text_color: ColorToken::OnPrimary,
    shrink: 0
);

/// Quiet ghost button blending seamlessly into canvas / header.
pub const GHOST_BTN: StylePreset<Button> = style!(
    height: 28,
    padding: (8, 4),
    border_radius: 6,
    font_size: 12,
    normal_color: ColorToken::Surface,
    pressed_color: ColorToken::SurfaceVariant,
    text_color: ColorToken::OnSurfaceVariant,
    shrink: 0
);

/// Subtle tinted utility button.
pub const SUBTLE_BTN: StylePreset<Button> = style!(
    height: 28,
    padding: (10, 4),
    border_radius: 7,
    font_size: 12,
    normal_color: ColorToken::SurfaceVariant,
    pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE),
    text_color: ColorToken::OnSurface,
    shrink: 0
);

pub const DANGER_BTN: StylePreset<Button> = style!(
    height: 28,
    padding: (10, 4),
    border_radius: 7,
    font_size: 12,
    normal_color: ColorToken::Error,
    pressed_color: ColorToken::Error,
    text_color: ColorToken::OnPrimary,
    shrink: 0
);

/// Delicate Hashtag capsule pill (soft botanical jade tint).
pub const HASHTAG_PILL: StylePreset<Button> = style!(
    height: 24,
    padding: (9, 2),
    border_radius: 12,
    font_size: 12,
    normal_color: ThemedColor::Token(tokens::TAG_BG),
    pressed_color: ColorToken::Secondary,
    text_color: ColorToken::Secondary,
    pressed_text_color: ColorToken::OnSecondary,
    shrink: 0
);

/// Quiet section heading inside page and settings views.
pub const SECTION_LABEL: StylePreset<Text> = style!(
    font_size: 11,
    text_color: ThemedColor::Token(tokens::TEXT_FAINT),
    paragraph: ParagraphStyle::label_start()
);

/// Left-aligned sidebar primary navigation button.
pub const SIDEBAR_NAV_BTN: StylePreset<Button> = style!(
    width: Dimension::FULL,
    height: 30,
    padding: (9, 4),
    justify: JustifyContent::FlexStart,
    align: AlignItems::Center,
    border_radius: 7,
    font_size: 13,
    normal_color: ThemedColor::Token(tokens::SIDEBAR),
    pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE),
    text_color: ColorToken::OnSurface,
    shrink: 0
);

/// Compact sidebar index row button (tags, linked pages, date pages, pinned items).
pub const SIDEBAR_ROW_BTN: StylePreset<Button> = style!(
    width: Dimension::FULL,
    height: 28,
    padding: (8, 2),
    justify: JustifyContent::SpaceBetween,
    align: AlignItems::Center,
    border_radius: 6,
    font_size: 13,
    normal_color: ThemedColor::Token(tokens::SIDEBAR),
    pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE),
    text_color: ColorToken::OnSurface,
    shrink: 0
);

/// Compact icon-only ghost button on the sidebar rail.
pub const SIDEBAR_ICON_BTN: StylePreset<Button> = style!(
    frame: (28, 28),
    justify: JustifyContent::Center,
    align: AlignItems::Center,
    border_radius: 7,
    normal_color: ThemedColor::Token(tokens::SIDEBAR),
    pressed_color: ThemedColor::Token(tokens::NAV_ACTIVE),
    shrink: 0
);

/// Compact keyboard shortcut badge (`Cmd+K` / `Ctrl+K`).
pub const KBD_BADGE: StylePreset = style!(
    padding: (6, 2),
    bg_color: ThemedColor::Token(tokens::KBD_BG),
    border: (ColorToken::Outline, 1),
    border_radius: 5,
    shrink: 0
);

pub const TWO_LINE_SNIPPET: ParagraphStyle = ParagraphStyle::new()
    .with_wrap(TextWrap::Word)
    .with_overflow(TextOverflow::Ellipsis)
    .with_max_lines(2);

pub const BODY_PARAGRAPH: ParagraphStyle = ParagraphStyle::new().with_wrap(TextWrap::Word);

/// Platform-aware shortcut label for search.
pub const fn search_shortcut_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd+K"
    } else {
        "Ctrl+K"
    }
}

/// Platform-aware shortcut label for toggling the left sidebar.
pub const fn sidebar_shortcut_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd+\\"
    } else {
        "Ctrl+\\"
    }
}

/// Platform-aware shortcut label for opening settings.
pub const fn settings_shortcut_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd+,"
    } else {
        "Ctrl+,"
    }
}
