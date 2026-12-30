use mirui::prelude::*;
use mirui::render::command::DrawCommand;
use mirui::render::font::{Font, FontManager, FontToken};
use mirui::ui::widgets::{TextEditing, TextInput};

use crate::bridge::InlineBlockEditor;

/// Renders translucent selection highlights behind the borderless inline `TextInput`.
///
/// MirUI couples `TextInput::focus_border_color` to both the 1px focus ring and the
/// built-in selection fill. Keeping `focus_border_color` transparent preserves borderless
/// Notion-style block editing, while this `priority = 65` view paints the selection
/// backdrop right between `Style` (50) and `TextInput` glyphs/caret (70).
#[mirui::view(
    component = InlineBlockEditor,
    name = "InlineBlockEditor",
    priority = 65,
    invalidation = Visual
)]
pub fn inline_block_selection_render(
    entity: entity!(),
    rows: query!(TextInput, TextEditing),
    fonts: res!(optional FontManager),
    theme: res!(Theme),
    paint: paint!(),
) {
    let Some((ti, editing)) = rows.get(entity) else {
        return;
    };
    if !editing.focused() || editing.is_empty() {
        return;
    }
    let selection = editing.selection().range();
    if selection.is_empty() {
        return;
    }
    let Some(manager) = fonts else {
        return;
    };

    let typography = paint.typography();
    let primary = manager.resolve(typography.font_stack.primary().cache_key());
    let fallback = manager.resolve(FontToken::FALLBACK.cache_key());
    let ppem = primary.ppem_for(typography.font_size);
    let metrics = primary.metrics(ppem);
    let line_height = metrics.line_height;
    if line_height <= Fixed::ZERO {
        return;
    }

    let rect = paint.rect();
    let max_rows = ti.effective_max_lines().max(1);
    let min_rows = ti.effective_min_lines().max(1);
    let fit_rows = (rect.h / line_height).floor().to_int().max(1) as u8;
    let visible_rows = if ti.is_auto_grow() {
        fit_rows.clamp(min_rows, max_rows)
    } else {
        min_rows
    };

    let content_rect = Rect {
        x: rect.x,
        y: rect.y,
        w: rect.w.max(Fixed::ZERO),
        h: (line_height * i32::from(visible_rows)).min(rect.h),
    };
    let transform = paint.transform();
    let content_bounds = transform.apply_rect_bbox(content_rect);
    let Some(content_clip) = paint.clip().intersect(&content_bounds) else {
        return;
    };

    let space_advance = char_advance(&primary, &fallback, ppem, ' ').max(Fixed::from_int(4));
    let cursor = editing.cursor();
    let text = editing.read_str(str::to_owned);
    let lines = wrap_editor_lines(&text, content_rect.w, &primary, &fallback, ppem);

    let caret_line = line_for_offset(&lines, cursor);
    let hidden_lines = (caret_line + 1).saturating_sub(usize::from(visible_rows));
    let scroll_y = line_height * hidden_lines as i32;

    let color = ThemedColor::from(ColorToken::Primary).resolve_in(&theme, paint.state());
    let quad = paint.quad();

    for (line_idx, line) in lines.iter().enumerate() {
        let overlap_start = selection.start.max(line.start_byte);
        let overlap_end = selection.end.min(line.end_byte);
        let spans_newline = selection.start <= line.end_byte && selection.end > line.end_byte;
        if overlap_start >= overlap_end && !spans_newline {
            continue;
        }

        let x0 = x_for_offset(line, overlap_start);
        let mut x1 = x_for_offset(line, overlap_end);
        if spans_newline {
            x1 = (x1 + space_advance).min(content_rect.w);
        }
        if x1 <= x0 {
            continue;
        }

        let area = Rect {
            x: content_rect.x + x0,
            y: content_rect.y + line_height * line_idx as i32 - scroll_y,
            w: x1 - x0,
            h: line_height,
        };
        paint.draw_clipped(
            &DrawCommand::Fill {
                area,
                transform,
                quad,
                color,
                radius: Fixed::ZERO,
                opa: 80,
            },
            content_clip,
        );
    }
}

struct CharBox {
    start_byte: usize,
    end_byte: usize,
    x0: Fixed,
    x1: Fixed,
}

struct EditorLine {
    start_byte: usize,
    end_byte: usize,
    chars: Vec<CharBox>,
    width: Fixed,
}

fn char_advance(primary: &Font, fallback: &Font, ppem: u16, ch: char) -> Fixed {
    primary
        .provider()
        .map_char(ch)
        .and_then(|gid| primary.provider().glyph_advance(gid, ppem))
        .or_else(|| {
            fallback
                .provider()
                .map_char(ch)
                .and_then(|gid| fallback.provider().glyph_advance(gid, ppem))
        })
        .unwrap_or_else(|| Fixed::from_int(i32::from(ppem) / 2))
}

fn is_break_after(ch: char) -> bool {
    ch.is_whitespace() || !ch.is_ascii()
}

fn wrap_editor_lines(
    text: &str,
    max_width: Fixed,
    primary: &Font,
    fallback: &Font,
    ppem: u16,
) -> Vec<EditorLine> {
    let limit = max_width.max(Fixed::from_int(16));
    let mut lines = Vec::new();
    let mut para_start = 0usize;

    for raw_line in text.split('\n') {
        let para_end = para_start + raw_line.len();
        if raw_line.is_empty() {
            lines.push(EditorLine {
                start_byte: para_start,
                end_byte: para_end,
                chars: Vec::new(),
                width: Fixed::ZERO,
            });
            para_start = para_end + 1;
            continue;
        }

        let mut chars_in_line: Vec<CharBox> = Vec::new();
        let mut x = Fixed::ZERO;
        let mut line_start = para_start;
        let mut last_break_idx: Option<usize> = None;

        for (rel, ch) in raw_line.char_indices() {
            let abs_start = para_start + rel;
            let abs_end = abs_start + ch.len_utf8();
            let adv = char_advance(primary, fallback, ppem, ch);

            if !chars_in_line.is_empty() && x + adv > limit {
                if let Some(split_at) = last_break_idx.filter(|&i| i > 0 && i < chars_in_line.len())
                {
                    let tail = chars_in_line.split_off(split_at);
                    let end_byte = chars_in_line.last().map_or(line_start, |c| c.end_byte);
                    let width = chars_in_line.last().map_or(Fixed::ZERO, |c| c.x1);
                    lines.push(EditorLine {
                        start_byte: line_start,
                        end_byte,
                        chars: chars_in_line,
                        width,
                    });

                    line_start = tail[0].start_byte;
                    let shift = tail[0].x0;
                    chars_in_line = tail
                        .into_iter()
                        .map(|mut c| {
                            c.x0 -= shift;
                            c.x1 -= shift;
                            c
                        })
                        .collect();
                    x = chars_in_line.last().map_or(Fixed::ZERO, |c| c.x1);
                    last_break_idx = None;
                } else {
                    let end_byte = chars_in_line.last().map_or(line_start, |c| c.end_byte);
                    let width = chars_in_line.last().map_or(Fixed::ZERO, |c| c.x1);
                    lines.push(EditorLine {
                        start_byte: line_start,
                        end_byte,
                        chars: chars_in_line,
                        width,
                    });
                    chars_in_line = Vec::new();
                    line_start = abs_start;
                    x = Fixed::ZERO;
                    last_break_idx = None;
                }
            }

            let x0 = x;
            let x1 = x + adv;
            chars_in_line.push(CharBox {
                start_byte: abs_start,
                end_byte: abs_end,
                x0,
                x1,
            });
            x = x1;
            if is_break_after(ch) {
                last_break_idx = Some(chars_in_line.len());
            }
        }

        let end_byte = chars_in_line.last().map_or(para_end, |c| c.end_byte);
        let width = chars_in_line.last().map_or(Fixed::ZERO, |c| c.x1);
        lines.push(EditorLine {
            start_byte: line_start,
            end_byte,
            chars: chars_in_line,
            width,
        });
        para_start = para_end + 1;
    }

    lines
}

fn line_for_offset(lines: &[EditorLine], offset: usize) -> usize {
    for (idx, line) in lines.iter().enumerate() {
        if offset <= line.end_byte {
            return idx;
        }
    }
    lines.len().saturating_sub(1)
}

fn x_for_offset(line: &EditorLine, offset: usize) -> Fixed {
    if offset <= line.start_byte {
        return Fixed::ZERO;
    }
    for c in &line.chars {
        if offset <= c.start_byte {
            return c.x0;
        }
        if offset <= c.end_byte {
            return c.x1;
        }
    }
    line.width
}
