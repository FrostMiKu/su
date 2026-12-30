use mirui::prelude::*;
use mirui::ui::widgets::slider::ValueChanged as SliderValueChanged;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Slider};
use su_core::model::MarkdownBlock;
use su_core::parser::parse_markdown_blocks;

use crate::fonts::{FONT_PRESETS, FontPresetMeta, body_font_stack};
use crate::models::{MAX_BODY_FONT_SIZE, MIN_BODY_FONT_SIZE, UiPrefs};
use crate::theme::{dusk_dark_theme, paper_light_theme, tokens};
use crate::views::rich_text::RichParagraph;
use crate::views::settings::{setting_label_pair, settings_card_header};
use crate::views::styles::{SETTINGS_CARD, SUBTLE_BTN};
use crate::widgets::lucide::{Lucide, LucideIcon};

const TYPOGRAPHY_PREVIEW_SAMPLE: &str =
    "上午推进了 [[项目/产品发布|发布计划]] 的初稿评审，继续处理 #TODO 中的待办事项。";

/// Appearance & Typography tab:
/// Visual theme cards (`素笺` / `夜砚`), body font size slider with live rich-text preview,
/// and reading/writing canvas width selector.
#[compose]
pub fn appearance_settings_tab(prefs: model!(UiPrefs)) -> Entity {
    let preview_spans = parse_markdown_blocks(TYPOGRAPHY_PREVIEW_SAMPLE)
        .into_iter()
        .find_map(|block| match block {
            MarkdownBlock::Paragraph { spans } => Some(spans),
            _ => None,
        })
        .unwrap_or_default();

    ui! {
        Column (width: Dimension::FULL, gap: 16, padding: (0, 6), shrink: 0) {
            // Card 1: Theme Swatch Cards
            Column (style: SETTINGS_CARD, gap: 14) {
                settings_card_header("主题外观", "选择适合当前环境的纸墨配色")

                Row (width: Dimension::FULL, gap: 12) [PointerFocus::Preserve] {
                    theme_choice_card(
                        false,
                        "素笺",
                        "温润纸墨浅色主题",
                        prefs.clone(),
                    )
                    theme_choice_card(
                        true,
                        "夜砚",
                        "低眩光墨色深色主题",
                        prefs.clone(),
                    )
                }
            }

            // Card 2: Typography & Reading Layout
            Column (style: SETTINGS_CARD, gap: 14) {
                Row (
                    width: Dimension::FULL,
                    gap: 12,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Column (grow: 1.0, gap: 3, shrink: 1) {
                        Text (
                            "阅读与写作排版",
                            font_size: 15,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label_start()
                        )
                        Text (
                            "即时调整字体风格、正文大小与内容栏宽",
                            font_size: 12,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                    Button (
                        style: SUBTLE_BTN,
                        size: ButtonSize::Compact
                    ) [PointerFocus::Preserve] on Tap {
                        prefs.reset_typography_defaults();
                    } {
                        Row (gap: 5, align: AlignItems::Center) {
                            View (frame: 12, shrink: 0) [
                                LucideIcon::new(Lucide::RotateCcw, ColorToken::OnSurfaceVariant)
                            ]
                            Text (
                                "恢复默认",
                                font_size: 11,
                                text_color: ColorToken::OnSurfaceVariant,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                    }
                }

                // Font Family Preset Selector
                Column (width: Dimension::FULL, gap: 10, shrink: 0) [PointerFocus::Preserve] {
                    setting_label_pair("字体风格", "切换全局界面的阅读与写作字体")

                    Row (width: Dimension::FULL, gap: 10) {
                        font_choice_card(FONT_PRESETS[0], prefs.clone())
                        font_choice_card(FONT_PRESETS[1], prefs.clone())
                        font_choice_card(FONT_PRESETS[2], prefs.clone())
                    }
                }

                Divider (color: tokens::HAIRLINE)

                // Body Font Size Control
                Row (
                    width: Dimension::FULL,
                    gap: 14,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    setting_label_pair("正文大小", "作用于日记与所有页面的阅读和编辑")

                    Row (width: 240, gap: 8, align: AlignItems::Center, shrink: 0) {
                        Button (
                            text: "A-",
                            width: 30,
                            height: 26,
                            border_radius: 6,
                            font_size: 11,
                            size: ButtonSize::Custom,
                            normal_color: tokens::CANVAS,
                            pressed_color: tokens::NAV_ACTIVE,
                            text_color: ColorToken::OnSurface,
                            border: (tokens::HAIRLINE, 1)
                        ) on Tap {
                            prefs.step_body_font_size(-1);
                        }

                        Slider (
                            min: i32::from(MIN_BODY_FONT_SIZE),
                            max: i32::from(MAX_BODY_FONT_SIZE),
                            value: ${ Fixed::from_int(i32::from(prefs.body_font_size())) },
                            grow: 1,
                            height: 14,
                            track_color: tokens::THREAD,
                            fill_color: ColorToken::Primary,
                            thumb_color: tokens::CANVAS
                        ) on Slider::ValueChanged(|ev: event!(SliderValueChanged)| {
                            let next = ev
                                .new
                                .round()
                                .to_int()
                                .clamp(i32::from(MIN_BODY_FONT_SIZE), i32::from(MAX_BODY_FONT_SIZE))
                                as u16;
                            prefs.set_body_font_size(next);
                        })

                        Button (
                            text: "A+",
                            width: 30,
                            height: 26,
                            border_radius: 6,
                            font_size: 11,
                            size: ButtonSize::Custom,
                            normal_color: tokens::CANVAS,
                            pressed_color: tokens::NAV_ACTIVE,
                            text_color: ColorToken::OnSurface,
                            border: (tokens::HAIRLINE, 1)
                        ) on Tap {
                            prefs.step_body_font_size(1);
                        }

                        View (
                            width: 44,
                            height: 26,
                            justify: JustifyContent::Center,
                            align: AlignItems::Center,
                            bg_color: tokens::CANVAS,
                            border: (tokens::HAIRLINE, 1),
                            border_radius: 6,
                            shrink: 0
                        ) {
                            Text (
                                text: ${ format!("{}px", prefs.body_font_size()) },
                                font: FontToken::Mono,
                                font_size: 11,
                                text_color: ColorToken::Primary,
                                paragraph: ParagraphStyle::label()
                            )
                        }
                    }
                }

                // Live Rich-Text Typography Preview
                Column (
                    width: Dimension::FULL,
                    padding: (14, 12),
                    gap: 6,
                    bg_color: tokens::CANVAS,
                    border: (tokens::HAIRLINE, 1),
                    border_radius: 9,
                    shrink: 0
                ) {
                    Text (
                        "排版实时预览",
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                    View (
                        width: Dimension::FULL,
                        height: 36,
                        font_size: ${ prefs.body_font_size() }
                    ) [RichParagraph::new(preview_spans, prefs.body_font_size(), false, false, false)]
                }

                Divider (color: tokens::HAIRLINE)

                // Content Width Segmented Selector
                Row (
                    width: Dimension::FULL,
                    gap: 14,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) [PointerFocus::Preserve] {
                    setting_label_pair("内容宽度", "控制正文阅读与写作区域的最大栏宽")

                    Row (
                        padding: (3, 3),
                        gap: 3,
                        bg_color: tokens::CANVAS,
                        border: (tokens::HAIRLINE, 1),
                        border_radius: 8,
                        shrink: 0
                    ) {
                        width_choice_btn(0, "紧凑", prefs.clone())
                        width_choice_btn(1, "标准", prefs.clone())
                        width_choice_btn(2, "宽幅", prefs.clone())
                    }
                }
            }

            View (width: Dimension::FULL, height: 24, shrink: 0)
        }
    }
}

#[compose]
fn theme_choice_card(
    is_dark: bool,
    title: &'static str,
    subtitle: &'static str,
    prefs: model!(UiPrefs),
) -> Entity {
    let preview_theme = if is_dark {
        dusk_dark_theme()
    } else {
        paper_light_theme()
    };
    let sw_sidebar = preview_theme.resolve(tokens::SIDEBAR);
    let sw_canvas = preview_theme.resolve(tokens::CANVAS);
    let sw_border = preview_theme.resolve(tokens::HAIRLINE);
    let sw_ink = preview_theme.resolve(ColorToken::OnSurface);
    let sw_muted = preview_theme.resolve(tokens::TEXT_FAINT);
    let sw_primary = preview_theme.resolve(ColorToken::Primary);
    let sw_link_bg = preview_theme.resolve(tokens::LINK_BG);
    let sw_tag_bg = preview_theme.resolve(tokens::TAG_BG);

    ui! {
        Button (
            grow: 1.0,
            padding: (12, 12),
            justify: JustifyContent::FlexStart,
            align: AlignItems::Stretch,
            border_radius: 10,
            size: ButtonSize::Custom,
            normal_color: tokens::CANVAS,
            pressed_color: tokens::NAV_ACTIVE,
            border_color: ${
                if prefs.dark_mode() == is_dark {
                    ThemedColor::Token(ColorToken::Primary)
                } else {
                    ThemedColor::Token(tokens::HAIRLINE)
                }
            },
            border_width: ${
                if prefs.dark_mode() == is_dark {
                    Fixed::from_int(2)
                } else {
                    Fixed::from_int(1)
                }
            }
        ) on Tap {
            prefs.set_dark_mode(is_dark);
        } {
            Column (width: Dimension::FULL, gap: 10) {
                // Miniature Workspace Visual Preview
                Row (
                    width: Dimension::FULL,
                    height: 68,
                    bg_color: sw_canvas,
                    border: (sw_border, 1),
                    border_radius: 7,
                    clip_children: true
                ) {
                    // Mini sidebar strip
                    Column (
                        width: 48,
                        height: Dimension::FULL,
                        padding: (7, 8),
                        gap: 5,
                        bg_color: sw_sidebar,
                        shrink: 0
                    ) {
                        View (frame: (12, 12), bg_color: sw_primary, border_radius: 3)
                        View (width: 30, height: 4, bg_color: sw_muted, border_radius: 2)
                        View (width: 24, height: 4, bg_color: sw_muted, border_radius: 2)
                        View (width: 28, height: 4, bg_color: sw_border, border_radius: 2)
                    }

                    // Mini divider
                    View (width: 1, height: Dimension::FULL, bg_color: sw_border, shrink: 0)

                    // Mini writing canvas
                    Column (
                        grow: 1.0,
                        height: Dimension::FULL,
                        padding: (10, 10),
                        gap: 6
                    ) {
                        View (width: 72, height: 6, bg_color: sw_ink, border_radius: 3)
                        Row (gap: 5, align: AlignItems::Center) {
                            View (width: 58, height: 5, bg_color: sw_muted, border_radius: 2)
                            View (width: 28, height: 10, bg_color: sw_link_bg, border_radius: 4)
                        }
                        Row (gap: 5, align: AlignItems::Center) {
                            View (width: 44, height: 5, bg_color: sw_muted, border_radius: 2)
                            View (width: 32, height: 10, bg_color: sw_tag_bg, border_radius: 5)
                        }
                    }
                }

                // Theme Label + Selection Indicator
                Row (
                    width: Dimension::FULL,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Column (gap: 2) {
                        Row (gap: 6, align: AlignItems::Center) {
                            if is_dark {
                                View (frame: 13, shrink: 0) [
                                    LucideIcon::new(Lucide::Moon, ColorToken::Primary)
                                ]
                            } else {
                                View (frame: 13, shrink: 0) [
                                    LucideIcon::new(Lucide::Sun, ColorToken::Tertiary)
                                ]
                            }
                            Text (
                                title,
                                font_size: 13,
                                text_color: ColorToken::OnSurface,
                                paragraph: ParagraphStyle::label_start()
                            )
                        }
                        Text (
                            subtitle,
                            font_size: 11,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }

                    if ${ prefs.dark_mode() == is_dark } {
                        View (
                            frame: (20, 20),
                            justify: JustifyContent::Center,
                            align: AlignItems::Center,
                            bg_color: ColorToken::Primary,
                            border_radius: 10,
                            shrink: 0
                        ) {
                            View (frame: 11, shrink: 0) [
                                LucideIcon::new(Lucide::Check, ColorToken::OnPrimary).with_stroke(2.4)
                            ]
                        }
                    } else {
                        View (
                            frame: (20, 20),
                            border: (tokens::HAIRLINE, 1),
                            border_radius: 10,
                            shrink: 0
                        )
                    }
                }
            }
        }
    }
}

#[compose]
fn font_choice_card(preset: FontPresetMeta, prefs: model!(UiPrefs)) -> Entity {
    let preset_id = preset.id;
    ui! {
        Button (
            grow: 1.0,
            padding: (12, 10),
            justify: JustifyContent::FlexStart,
            align: AlignItems::Stretch,
            border_radius: 9,
            size: ButtonSize::Custom,
            normal_color: tokens::CANVAS,
            pressed_color: tokens::NAV_ACTIVE,
            border_color: ${
                if prefs.font_preset() == preset_id {
                    ThemedColor::Token(ColorToken::Primary)
                } else {
                    ThemedColor::Token(tokens::HAIRLINE)
                }
            },
            border_width: ${
                if prefs.font_preset() == preset_id {
                    Fixed::from_int(2)
                } else {
                    Fixed::from_int(1)
                }
            }
        ) on Tap {
            prefs.set_font_preset(preset_id);
        } {
            Column (width: Dimension::FULL, gap: 6) {
                Row (
                    width: Dimension::FULL,
                    justify: JustifyContent::SpaceBetween,
                    align: AlignItems::Center
                ) {
                    Text (
                        "Aa 溯",
                        font_stack: body_font_stack(preset_id),
                        font_size: 18,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    if ${ prefs.font_preset() == preset_id } {
                        View (
                            frame: (18, 18),
                            justify: JustifyContent::Center,
                            align: AlignItems::Center,
                            bg_color: ColorToken::Primary,
                            border_radius: 9,
                            shrink: 0
                        ) {
                            View (frame: 10, shrink: 0) [
                                LucideIcon::new(Lucide::Check, ColorToken::OnPrimary).with_stroke(2.4)
                            ]
                        }
                    } else {
                        View (
                            frame: (18, 18),
                            border: (tokens::HAIRLINE, 1),
                            border_radius: 9,
                            shrink: 0
                        )
                    }
                }
                Column (gap: 2) {
                    Text (
                        preset.label,
                        font_size: 13,
                        text_color: ColorToken::OnSurface,
                        paragraph: ParagraphStyle::label_start()
                    )
                    Text (
                        preset.subtitle,
                        font_size: 11,
                        text_color: tokens::TEXT_FAINT,
                        paragraph: ParagraphStyle::label_start()
                    )
                }
            }
        }
    }
}

#[compose]
fn width_choice_btn(mode: u8, label: &'static str, prefs: model!(UiPrefs)) -> Entity {
    ui! {
        Button (
            text: label,
            height: 26,
            padding: (12, 2),
            border_radius: 6,
            font_size: 12,
            size: ButtonSize::Custom,
            normal_color: ${
                if prefs.content_width_mode() == mode {
                    ColorToken::Primary.into()
                } else {
                    ThemedColor::Token(tokens::CANVAS)
                }
            },
            pressed_color: tokens::NAV_ACTIVE,
            text_color: ${
                if prefs.content_width_mode() == mode {
                    ColorToken::OnPrimary
                } else {
                    ColorToken::OnSurfaceVariant
                }
            }
        ) on Tap {
            prefs.set_content_width_mode(mode);
        }
    }
}
