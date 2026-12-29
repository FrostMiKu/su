mod block_card;

use mirui::input::event::input::{KEY_BACKSPACE, KEY_ESCAPE, KEY_RETURN, TextCommitted};
use mirui::prelude::*;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::text_editing::{TextEditing, TextSelection};
use mirui::ui::widgets::{ButtonSize, ParagraphStyle, Scrollbar, TextDocument};
use su_core::model::{CoreCmd, JournalPageBundle, format_page_heading, today_journal_day};

use crate::bridge::{
    CoreBus, accept_suggest_candidate, flush_and_exit_editor, insert_and_focus_block, open_page,
    split_and_focus_block,
};
use crate::models::{ActiveEditor, AppState, LinkSuggest, Route, UiPrefs};
use crate::theme::tokens;
use crate::views::styles::{BODY_PARAGRAPH, PANEL_CARD, PRIMARY_BTN, SECTION_LABEL, SUBTLE_BTN};

pub use block_card::block_card;

/// Main infinite-scrolling Journal stream: every day is a continuous Notion-style document Page
/// whose title is its date, followed by its own blocks, a seamless ghost writer line, and
/// incoming backlinks referencing that date.
#[compose]
pub fn journal_page(
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let today = today_journal_day();

    ui! {
        Scroll (
            grow: 1.0,
            width: Dimension::FULL,
            align: AlignItems::Center,
            padding: (32, 16),
            bg_color: tokens::CANVAS
        ) [Scrollbar::vertical()] {
            Column (
                width: Dimension::FULL,
                max_width: 720,
                gap: 32,
                padding: (0, 8),
                shrink: 0
            ) {
                walk ${ state.journal_days() } with bundle by journal_bundle_key(&bundle, editor.editing_block_id()) {
                    journal_day_section(
                        bundle,
                        today,
                        bus.clone(),
                        state.clone(),
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                    )
                }

                if ${ state.total_journal_blocks() == 0 } {
                    Column (
                        style: PANEL_CARD,
                        padding: (28, 36),
                        gap: 12,
                        align: AlignItems::Center
                    ) {
                        Text (
                            "此刻便是起点",
                            font_size: 18,
                            text_color: ColorToken::OnSurface,
                            paragraph: ParagraphStyle::label()
                        )
                        Text (
                            "点击上方任意位置直接写作。使用 [[页面名]] 连接人物、主题或未来日期（如 [[2026-12-31]]），所有反向链接会自动汇总。",
                            font_size: 14,
                            text_color: ColorToken::OnSurfaceVariant,
                            paragraph: BODY_PARAGRAPH
                        )
                        Button (text: "载入示例笔记体验完整功能", style: PRIMARY_BTN) on Tap {
                            bus.send(CoreCmd::SeedDemoData);
                        }
                    }
                }

                if ${ state.has_more_older() } {
                    Row (width: Dimension::FULL, justify: JustifyContent::Center, padding: (0, 12)) {
                        Button (text: "加载更早的日期", style: SUBTLE_BTN) on Tap {
                            if let Some(day) = state.oldest_journal_day() {
                                bus.send(CoreCmd::LoadMoreOlderDays {
                                    before_day: day,
                                    limit_days: 14,
                                });
                            }
                        }
                    }
                }

                View (width: Dimension::FULL, height: 64, shrink: 0)
            }
        }
    }
}

#[compose]
#[allow(clippy::too_many_arguments)]
fn journal_day_section(
    bundle: JournalPageBundle,
    today: i32,
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) -> Entity {
    let is_today = bundle.page.journal_day == Some(today);
    let page_name = bundle.page.name.clone();
    let ghost_page_name = bundle.page.name.clone();
    let last_block_id = bundle.blocks.last().map(|b| b.id);
    let heading = format_page_heading(&bundle.page.name, bundle.page.journal_day);
    let backlink_count = bundle.backlinks.len();

    ui! {
        Column (width: Dimension::FULL, gap: 10, shrink: 0) {
            // Daily Page Header
            Column (width: Dimension::FULL, gap: 6, shrink: 0) {
                Row (width: Dimension::FULL, justify: JustifyContent::SpaceBetween, align: AlignItems::Center) {
                    Button (
                        text: heading,
                        padding: (0, 2),
                        font_size: if is_today { 24 } else { 20 },
                        size: ButtonSize::Custom,
                        normal_color: tokens::CANVAS,
                        pressed_color: tokens::CARD_BG,
                        text_color: ColorToken::OnSurface
                    ) on Tap {
                        open_page(&bus, &nav, &editor, &suggest, page_name.clone());
                    }
                    if is_today {
                        View (
                            padding: (8, 3),
                            bg_color: tokens::LINK_BG,
                            border_radius: 10
                        ) {
                            Text (
                                "今天",
                                font_size: 11,
                                text_color: tokens::LINK_FG,
                                paragraph: ParagraphStyle::label()
                            )
                        }
                    }
                }
                Divider (color: tokens::HAIRLINE)
            }

            // Continuous Notion-style block flow
            Column (width: Dimension::FULL, gap: 6, shrink: 0) {
                walk bundle.blocks with blk {
                    block_card(
                        bus.clone(),
                        state.clone(),
                        blk,
                        editor.clone(),
                        suggest.clone(),
                        prefs.clone(),
                        nav.clone(),
                        false,
                    )
                }

                // Quiet ghost trailing block: tap to append a new block seamlessly
                ghost_append_line(
                    bus.clone(),
                    editor.clone(),
                    suggest.clone(),
                    ghost_page_name,
                    last_block_id,
                    if is_today {
                        "点击此处继续写作…  输入 [[ 链接页面，输入 # 添加标签"
                    } else {
                        "点击此处补充内容…"
                    },
                )
            }

            // Incoming Backlinks referencing this date
            if backlink_count > 0 {
                Column (
                    width: Dimension::FULL,
                    padding: (14, 12),
                    gap: 10,
                    bg_color: tokens::CARD_BG,
                    border: (tokens::HAIRLINE, 1),
                    border_radius: 10,
                    shrink: 0
                ) {
                    Text (
                        format!("反向链接 · {backlink_count}"),
                        style: SECTION_LABEL
                    )
                    Column (width: Dimension::FULL, gap: 10, shrink: 0) {
                        walk bundle.backlinks with bl {
                            block_card(
                                bus.clone(),
                                state.clone(),
                                bl,
                                editor.clone(),
                                suggest.clone(),
                                prefs.clone(),
                                nav.clone(),
                                true,
                            )
                        }
                    }
                }
            }
        }
    }
}

fn journal_bundle_key(bundle: &JournalPageBundle, editing_id: Option<i64>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bundle.page.id.hash(&mut h);
    bundle.blocks.len().hash(&mut h);
    for b in &bundle.blocks {
        b.id.hash(&mut h);
        if editing_id != Some(b.id) {
            b.updated_at.hash(&mut h);
        }
    }
    bundle.backlinks.len().hash(&mut h);
    for b in &bundle.backlinks {
        b.id.hash(&mut h);
        if editing_id != Some(b.id) {
            b.updated_at.hash(&mut h);
        }
    }
    h.finish()
}

/// Notion-style quiet trailing placeholder line: clicking creates & focuses a fresh block.
#[compose]
pub fn ghost_append_line(
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    page_name: String,
    after_block_id: Option<i64>,
    hint: &'static str,
) -> Entity {
    ui! {
        Button (
            text: hint,
            width: Dimension::FULL,
            height: 30,
            padding: (2, 4),
            border_radius: 6,
            font_size: 13,
            size: ButtonSize::Custom,
            normal_color: tokens::CANVAS,
            pressed_color: tokens::CARD_BG,
            text_color: tokens::TEXT_FAINT,
            shrink: 0
        ) on Tap {
            insert_and_focus_block(
                &bus,
                &editor,
                &suggest,
                page_name.clone(),
                after_block_id,
            );
        }
    }
}

/// Notion-style unified block keyboard handler returning `bool`:
/// - `Cmd/Ctrl + Z/Shift+Z/Y/A/C/X/V`: native undo/redo/select-all/clipboard
/// - `Enter` (no Shift): commit current block and immediately insert & focus a new block below
/// - `Shift + Enter`: passes through (`false`) for soft line break inside the current block
/// - `Backspace` on empty block: deletes the empty block and jumps back to the previous block
/// - `ArrowUp` at start / `ArrowDown` at end: smoothly moves focus to adjacent sibling block
/// - `Esc`: saves and exits editing mode
#[event]
#[allow(clippy::too_many_arguments)]
pub fn on_editor_key(
    node: entity!(),
    ev: event!(Key),
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    editors: query!(mut TextEditing),
    commands: commands!(),
) -> bool {
    if !ev.pressed {
        return false;
    }
    let mods = ev.modifiers.unwrap_or_default();
    let primary_mod = (mods.meta || mods.control) && !mods.alt;

    // 1. Standard desktop editing shortcuts (restoring exact caret position on undo/redo)
    if primary_mod {
        match ev.physical {
            Some(PhysicalKey::KeyZ) => {
                let before = editor.edit_draft_text();
                if mods.shift {
                    editor.redo_active_draft();
                } else {
                    editor.undo_active_draft();
                }
                let after = editor.edit_draft_text();
                let pos = cursor_after_diff(&before, &after);
                if let Some(mut te) = editors.get(node) {
                    let _ = te.set_selection(TextSelection {
                        anchor: pos,
                        cursor: pos,
                    });
                }
                editor.update_cursor(pos);
                return true;
            }
            Some(PhysicalKey::KeyY) => {
                let before = editor.edit_draft_text();
                editor.redo_active_draft_with_key('y');
                let after = editor.edit_draft_text();
                let pos = cursor_after_diff(&before, &after);
                if let Some(mut te) = editors.get(node) {
                    let _ = te.set_selection(TextSelection {
                        anchor: pos,
                        cursor: pos,
                    });
                }
                editor.update_cursor(pos);
                return true;
            }
            Some(PhysicalKey::KeyA) => {
                commands.selection().select_all(node);
                return true;
            }
            Some(PhysicalKey::KeyC) => {
                commands.clipboard().copy(node);
                return true;
            }
            Some(PhysicalKey::KeyX) => {
                commands.clipboard().cut(node);
                return true;
            }
            Some(PhysicalKey::KeyV) => {
                commands.clipboard().paste(node);
                return true;
            }
            _ => {}
        }
    }

    // 2. Autocomplete popover navigation
    if suggest.open() {
        match ev.physical {
            Some(PhysicalKey::ArrowUp) => {
                suggest.move_up();
                return true;
            }
            Some(PhysicalKey::ArrowDown) => {
                suggest.move_down();
                return true;
            }
            Some(PhysicalKey::Escape) => {
                suggest.close();
                return true;
            }
            Some(PhysicalKey::Tab) => {
                if let Some(name) = suggest.selected_page_name() {
                    accept_suggest_candidate(&editor, &suggest, &name);
                    return true;
                }
            }
            _ => {}
        }
        if ev.code == KEY_ESCAPE {
            suggest.close();
            return true;
        }
    }

    let Some(block_id) = editor.editing_block_id() else {
        return false;
    };
    let page_name = editor.editing_page_name();

    // 3. Plain Enter -> split at caret (or append empty block when at end) and focus next block
    let is_enter = ev.code == KEY_RETURN || ev.physical == Some(PhysicalKey::Enter);
    if is_enter && !mods.shift {
        if let Some(pname) = page_name {
            let full = editor.edit_draft_text();
            let caret = editors
                .get(node)
                .map(|te| te.cursor())
                .unwrap_or_else(|| editor.cursor_byte())
                .min(full.len());
            if caret < full.len() && full.is_char_boundary(caret) {
                let left = full[..caret].to_string();
                let right = full[caret..].to_string();
                split_and_focus_block(
                    &bus,
                    &editor,
                    &suggest,
                    pname,
                    Some(block_id),
                    Some(left),
                    right,
                );
            } else {
                insert_and_focus_block(&bus, &editor, &suggest, pname, Some(block_id));
            }
            return true;
        }
    }

    // 4. Backspace on an empty block -> delete it and return focus to previous block
    let is_backspace = ev.code == KEY_BACKSPACE || ev.physical == Some(PhysicalKey::Backspace);
    if is_backspace && editor.edit_draft_len() == 0 {
        let prev = page_name
            .as_deref()
            .and_then(|p| state.neighbor_block(p, block_id, -1));
        suggest.close();
        editor.exit_inline_edit();
        bus.send(CoreCmd::DeleteBlock { block_id });
        if let Some(prev_blk) = prev {
            editor.begin_edit_block(prev_blk.id, &prev_blk.page_name, &prev_blk.content);
        }
        return true;
    }

    // 5. Seamless ArrowUp / ArrowDown across adjacent blocks at block boundaries
    if !mods.shift && !primary_mod {
        if ev.physical == Some(PhysicalKey::ArrowUp) && editor.cursor_byte() == 0 {
            if let Some(prev_blk) = page_name
                .as_deref()
                .and_then(|p| state.neighbor_block(p, block_id, -1))
            {
                flush_and_exit_editor(&bus, &editor, &suggest);
                editor.begin_edit_block(prev_blk.id, &prev_blk.page_name, &prev_blk.content);
                return true;
            }
        }
        if ev.physical == Some(PhysicalKey::ArrowDown)
            && editor.cursor_byte() >= editor.edit_draft_len()
        {
            if let Some(next_blk) = page_name
                .as_deref()
                .and_then(|p| state.neighbor_block(p, block_id, 1))
            {
                flush_and_exit_editor(&bus, &editor, &suggest);
                editor.begin_edit_block(next_blk.id, &next_blk.page_name, &next_blk.content);
                return true;
            }
        }
    }

    // 6. Escape -> save and return to clean reading view
    if ev.code == KEY_ESCAPE || ev.physical == Some(PhysicalKey::Escape) {
        flush_and_exit_editor(&bus, &editor, &suggest);
        return true;
    }

    false
}

/// Swallows the trailing ghost character (`"z"` / `"y"`) emitted by macOS winit right after
/// `Cmd+Z` / `Cmd+Y`, while passing all normal text commits through (`false`).
#[event]
pub fn on_editor_text_committed(
    ev: event!(TextCommitted),
    editor: model!(ActiveEditor),
) -> bool {
    let suppress = editor.should_suppress_commit(ev.text());
    editor.clear_suppressed_commit();
    suppress
}

/// Standard desktop editing shortcuts (`Cmd/Ctrl + Z/Shift+Z/Y/A/C/X/V`) for single-line fields.
#[event]
pub fn on_single_line_key(
    node: entity!(),
    ev: event!(Key),
    doc: model!(TextDocument),
    editors: query!(mut TextEditing),
    commands: commands!(),
) -> bool {
    if !ev.pressed {
        return false;
    }
    let mods = ev.modifiers.unwrap_or_default();
    if !((mods.meta || mods.control) && !mods.alt) {
        return false;
    }
    match ev.physical {
        Some(PhysicalKey::KeyZ) => {
            let before = doc.read(|s| s.to_string());
            if mods.shift {
                let _ = doc.redo();
            } else {
                let _ = doc.undo();
            }
            let after = doc.read(|s| s.to_string());
            let pos = cursor_after_diff(&before, &after);
            if let Some(mut te) = editors.get(node) {
                let _ = te.set_selection(TextSelection {
                    anchor: pos,
                    cursor: pos,
                });
            }
            true
        }
        Some(PhysicalKey::KeyY) => {
            let before = doc.read(|s| s.to_string());
            let _ = doc.redo();
            let after = doc.read(|s| s.to_string());
            let pos = cursor_after_diff(&before, &after);
            if let Some(mut te) = editors.get(node) {
                let _ = te.set_selection(TextSelection {
                    anchor: pos,
                    cursor: pos,
                });
            }
            true
        }
        Some(PhysicalKey::KeyA) => {
            commands.selection().select_all(node);
            true
        }
        Some(PhysicalKey::KeyC) => {
            commands.clipboard().copy(node);
            true
        }
        Some(PhysicalKey::KeyX) => {
            commands.clipboard().cut(node);
            true
        }
        Some(PhysicalKey::KeyV) => {
            commands.clipboard().paste(node);
            true
        }
        _ => false,
    }
}

/// Compute the UTF-8 byte offset right at the end of the changed region between `before` and `after`
/// so Undo/Redo places the caret exactly where the text changed.
fn cursor_after_diff(before: &str, after: &str) -> usize {
    let mut prefix = 0usize;
    for (ca, cb) in before.chars().zip(after.chars()) {
        if ca == cb {
            prefix += ca.len_utf8();
        } else {
            break;
        }
    }

    let b_rem = &before[prefix..];
    let a_rem = &after[prefix..];
    let mut suffix = 0usize;
    for (ca, cb) in b_rem.chars().rev().zip(a_rem.chars().rev()) {
        if ca == cb {
            suffix += ca.len_utf8();
        } else {
            break;
        }
    }

    after.len().saturating_sub(suffix).max(prefix).min(after.len())
}
