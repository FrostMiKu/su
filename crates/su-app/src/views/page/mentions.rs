use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::{ButtonSize, ParagraphStyle};
use su_core::model::{CoreCmd, UnlinkedMention};

use crate::bridge::{CoreBus, flush_and_exit_editor, open_page};
use crate::models::{ActiveEditor, AppState, AppStateRef, EditorSuggestion, Route};
use crate::theme::tokens;
use crate::views::styles::{SUBTLE_BTN, TWO_LINE_SNIPPET};
use crate::widgets::lucide::{Lucide, LucideIcon};

pub fn active_page_unlinked_mentions(
    state: &AppStateRef,
    requested_name: &str,
) -> Option<(String, Vec<UnlinkedMention>)> {
    let view = state
        .active_page()
        .filter(|d| state.view_matches_expected_page(d, requested_name))?;
    let page_name = view.page.name;
    if state.unlinked_mentions_page().as_deref() != Some(page_name.as_str()) {
        return None;
    }
    let mentions = state.unlinked_mentions();
    if mentions.is_empty() {
        return None;
    }
    Some((page_name, mentions))
}

/// Borderless Logseq-style Unlinked Mentions section: hidden when empty, collapsed by default
/// with an inline count once background discovery finds matches.
#[compose]
pub fn unlinked_mentions_panel(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    nav: model!(NavigationPath<Route>),
    requested_name: String,
) -> Entity {
    let title_req = requested_name.clone();
    let list_req = requested_name;
    ui! {
        Column (width: Dimension::FULL, gap: 10, shrink: 0) {
            Row (width: Dimension::FULL, align: AlignItems::Center) {
                Button (
                    padding: (4, 3),
                    border_radius: 6,
                    size: ButtonSize::Custom,
                    normal_color: tokens::CANVAS,
                    pressed_color: tokens::NAV_ACTIVE
                ) [PointerFocus::Preserve] on Tap {
                    state.toggle_unlinked_mentions();
                } {
                    Row (gap: 6, align: AlignItems::Center) {
                        if ${ state.unlinked_mentions_open() } {
                            View (frame: 13, shrink: 0) [
                                LucideIcon::new(Lucide::ChevronDown, tokens::TEXT_FAINT)
                            ]
                        } else {
                            View (frame: 13, shrink: 0) [
                                LucideIcon::new(Lucide::ChevronRight, tokens::TEXT_FAINT)
                            ]
                        }
                        Text (
                            text: ${
                                let count = active_page_unlinked_mentions(&state, &title_req)
                                    .map(|(_, mentions)| mentions.len())
                                    .unwrap_or(0);
                                format!("未链接提及 · {count}")
                            },
                            font_size: 13,
                            text_color: tokens::TEXT_FAINT,
                            paragraph: ParagraphStyle::label_start()
                        )
                    }
                }
            }

            if ${ state.unlinked_mentions_open() } {
                Column (
                    width: Dimension::FULL,
                    padding: Padding {
                        top: Dimension::px(2),
                        right: Dimension::px(0),
                        bottom: Dimension::px(2),
                        left: Dimension::px(4),
                    },
                    gap: 14,
                    shrink: 0
                ) {
                    walk ${
                        active_page_unlinked_mentions(&state, &list_req)
                            .map(|(name, mentions)| {
                                mentions
                                    .into_iter()
                                    .map(move |m| (name.clone(), m))
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default()
                    } with pair by (
                        pair.0.clone(),
                        pair.1.block_id,
                        pair.1.byte_start,
                        pair.1.byte_end,
                        pair.1.matched_text.clone(),
                        pair.1.snippet.clone(),
                    ) {
                        Column (width: Dimension::FULL, gap: 4, shrink: 0) {
                            Row (width: Dimension::FULL, align: AlignItems::Center) {
                                Button (
                                    text: pair.1.page_name.clone(),
                                    padding: (2, 2),
                                    border_radius: 5,
                                    font_size: 14,
                                    size: ButtonSize::Custom,
                                    normal_color: tokens::CANVAS,
                                    pressed_color: tokens::NAV_ACTIVE,
                                    text_color: tokens::LINK_FG,
                                    pressed_text_color: ColorToken::Primary
                                ) [PointerFocus::Preserve] on Tap {
                                    open_page(&bus, &nav, &editor, &suggest, pair.1.page_name.clone());
                                }
                            }
                            View (
                                width: Dimension::FULL,
                                padding: Padding {
                                    top: Dimension::px(0),
                                    right: Dimension::px(0),
                                    bottom: Dimension::px(2),
                                    left: Dimension::px(20),
                                },
                                shrink: 0
                            ) {
                                View (
                                    position: Position::Absolute,
                                    left: 6,
                                    top: 2,
                                    width: 2,
                                    height: Dimension::FULL,
                                    border_radius: 1,
                                    bg_color: tokens::HAIRLINE
                                )
                                Row (
                                    width: Dimension::FULL,
                                    justify: JustifyContent::SpaceBetween,
                                    align: AlignItems::Center,
                                    gap: 12
                                ) {
                                    Text (
                                        pair.1.snippet.clone(),
                                        grow: 1.0,
                                        font_size: 13,
                                        text_color: ColorToken::OnSurface,
                                        paragraph: TWO_LINE_SNIPPET
                                    )
                                    Button (text: "转为双链", style: SUBTLE_BTN, size: ButtonSize::Compact) on Tap {
                                        flush_and_exit_editor(&bus, &editor, &suggest);
                                        bus.send(CoreCmd::ConvertUnlinkedMention {
                                            block_id: pair.1.block_id,
                                            byte_start: pair.1.byte_start,
                                            byte_end: pair.1.byte_end,
                                            matched_text: pair.1.matched_text.clone(),
                                            target_page_name: pair.0.clone(),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
