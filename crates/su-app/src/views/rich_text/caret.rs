use std::ops::Range;

use su_core::model::{MarkdownBlock, RichSpan};

/// A parsed `MarkdownBlock` paired with its exact UTF-8 byte range inside the owning
/// `Block::content` string, plus located children for `BlockQuote`.
#[derive(Clone, Debug)]
pub struct LocatedMarkdownBlock {
    pub block: MarkdownBlock,
    pub source_range: Range<usize>,
    pub children: Vec<LocatedMarkdownBlock>,
}

/// Align each character in `visible` sequentially to its `(start_byte, end_byte)` UTF-8 span
/// inside `raw`, skipping Markdown syntax prefixes/delimiters (`## `, `**`, `[[target|`, etc.)
/// while preserving newline alignment across multi-line blocks.
pub fn align_visible_chars(visible: &str, raw: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(visible.chars().count());
    let mut raw_pos = 0usize;
    let mut vis_pos = 0usize;

    while vis_pos < visible.len() {
        let vis_rem = &visible[vis_pos..];
        let v_ch = vis_rem.chars().next().unwrap();

        // When `raw` contains an aliased WikiLink `[[target|display]]` ahead of `raw_pos`
        // (before any newline), jump straight to `display` so characters shared between
        // `target` and `display` (e.g. `[[老王|王哥]]`) align inside the display portion.
        if let Some(display_start) = find_aliased_wikilink_display(raw, raw_pos, vis_rem) {
            raw_pos = display_start;
        }

        let mut matched = None;
        for (rel_idx, r_ch) in raw[raw_pos..].char_indices() {
            if r_ch == v_ch {
                let start = raw_pos + rel_idx;
                let end = start + r_ch.len_utf8();
                matched = Some((start, end));
                raw_pos = end;
                break;
            }
        }

        if let Some(span) = matched {
            out.push(span);
        } else {
            out.push((raw_pos.min(raw.len()), raw_pos.min(raw.len())));
        }
        vis_pos += v_ch.len_utf8();
    }

    out
}

/// If `raw[raw_pos..]` has an opening `[[target|display]]` before any earlier match of
/// `vis_rem`'s first character, and `vis_rem` starts with `display`, return the byte offset
/// of `display` in `raw`.
fn find_aliased_wikilink_display(raw: &str, raw_pos: usize, vis_rem: &str) -> Option<usize> {
    let first_vis = vis_rem.chars().next()?;
    if first_vis == '\n' {
        return None;
    }
    let slice = &raw[raw_pos..];
    let line_end = slice.find('\n').unwrap_or(slice.len());
    let line = &slice[..line_end];
    let open_rel = line.find("[[")?;

    // Only apply when `[[` appears at or before any plain occurrence of `first_vis`.
    if let Some(plain_rel) = line[..open_rel].find(first_vis) {
        let _ = plain_rel;
        return None;
    }

    let after_open = &line[open_rel + 2..];
    let close_rel = after_open.find("]]")?;
    let inner = &after_open[..close_rel];
    let pipe_rel = inner.find('|')?;
    let display = &inner[pipe_rel + 1..];
    if !display.is_empty() && vis_rem.starts_with(display) {
        return Some(raw_pos + open_rel + 2 + pipe_rel + 1);
    }
    None
}

/// Map `visible_char_idx` (0-based character index in rendered `visible` text, including `\n`)
/// to its corresponding UTF-8 byte offset inside `raw`.
///
/// - For `visible_char_idx < visible_char_count`: lands at the start byte of that visible
///   character (so clicking the start of line 2 lands after `\n` and any leading Markdown
///   prefix, and clicking past the end of line 1 lands right before `\n`).
/// - For `visible_char_idx >= visible_char_count`: lands at `raw.len()`.
pub fn map_visible_char_to_raw_byte(visible: &str, visible_char_idx: usize, raw: &str) -> usize {
    let spans = align_visible_chars(visible, raw);
    if spans.is_empty() {
        return 0;
    }
    if visible_char_idx < spans.len() {
        spans[visible_char_idx].0.min(raw.len())
    } else {
        raw.len()
    }
}

/// Compute exact UTF-8 byte ranges in `raw` for each `MarkdownBlock` in document order so
/// duplicate paragraphs, headings, list items, and blockquotes resolve carets to their own
/// slice of `raw` rather than the first matching occurrence.
pub fn locate_markdown_blocks(blocks: Vec<MarkdownBlock>, raw: &str) -> Vec<LocatedMarkdownBlock> {
    let mut cursor = 0usize;
    locate_block_list(blocks, raw, &mut cursor)
}

fn locate_block_list(
    blocks: Vec<MarkdownBlock>,
    raw: &str,
    cursor: &mut usize,
) -> Vec<LocatedMarkdownBlock> {
    let mut out = Vec::with_capacity(blocks.len());
    for block in blocks {
        out.push(locate_single_block(block, raw, cursor));
    }
    out
}

fn locate_single_block(
    block: MarkdownBlock,
    raw: &str,
    cursor: &mut usize,
) -> LocatedMarkdownBlock {
    match block {
        MarkdownBlock::BlockQuote { blocks } => {
            let start_before = *cursor;
            let children = locate_block_list(blocks, raw, cursor);
            let range = match (children.first(), children.last()) {
                (Some(first), Some(last)) => first.source_range.start..last.source_range.end,
                _ => start_before..*cursor,
            };
            LocatedMarkdownBlock {
                block: MarkdownBlock::BlockQuote { blocks: Vec::new() },
                source_range: range,
                children,
            }
        }
        MarkdownBlock::TaskItem {
            depth,
            checked,
            checkbox_byte,
            spans,
        } => {
            let after_box = floor_char_boundary(raw, checkbox_byte.saturating_add(3));
            if after_box > *cursor {
                *cursor = after_box;
            }
            let range = locate_spans(&spans, raw, cursor);
            LocatedMarkdownBlock {
                block: MarkdownBlock::TaskItem {
                    depth,
                    checked,
                    checkbox_byte,
                    spans,
                },
                source_range: range,
                children: Vec::new(),
            }
        }
        MarkdownBlock::Heading { level, spans } => {
            let range = locate_spans(&spans, raw, cursor);
            LocatedMarkdownBlock {
                block: MarkdownBlock::Heading { level, spans },
                source_range: range,
                children: Vec::new(),
            }
        }
        MarkdownBlock::Paragraph { spans } => {
            let range = locate_spans(&spans, raw, cursor);
            LocatedMarkdownBlock {
                block: MarkdownBlock::Paragraph { spans },
                source_range: range,
                children: Vec::new(),
            }
        }
        MarkdownBlock::BulletItem { depth, spans } => {
            let range = locate_spans(&spans, raw, cursor);
            LocatedMarkdownBlock {
                block: MarkdownBlock::BulletItem { depth, spans },
                source_range: range,
                children: Vec::new(),
            }
        }
        MarkdownBlock::OrderedItem {
            depth,
            number,
            spans,
        } => {
            let range = locate_spans(&spans, raw, cursor);
            LocatedMarkdownBlock {
                block: MarkdownBlock::OrderedItem {
                    depth,
                    number,
                    spans,
                },
                source_range: range,
                children: Vec::new(),
            }
        }
        MarkdownBlock::CodeBlock { lang, code } => {
            let start = *cursor;
            if !code.is_empty() {
                if let Some(rel) = raw[*cursor..].find(&code) {
                    *cursor += rel + code.len();
                }
            }
            // Advance past any closing fence line (``` or ~~~) if present.
            if let Some(nl) = raw[*cursor..].find('\n') {
                let after_nl = *cursor + nl + 1;
                let line_end = raw[after_nl..]
                    .find('\n')
                    .map_or(raw.len(), |i| after_nl + i);
                let trimmed = raw[after_nl..line_end].trim();
                if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                    *cursor = line_end;
                }
            }
            let end = *cursor;
            LocatedMarkdownBlock {
                block: MarkdownBlock::CodeBlock { lang, code },
                source_range: start..end,
                children: Vec::new(),
            }
        }
        MarkdownBlock::Rule => {
            let start = *cursor;
            if let Some(rule_end) = find_rule_line_end(raw, *cursor) {
                *cursor = rule_end;
            }
            LocatedMarkdownBlock {
                block: MarkdownBlock::Rule,
                source_range: start..*cursor,
                children: Vec::new(),
            }
        }
    }
}

fn locate_spans(spans: &[RichSpan], raw: &str, cursor: &mut usize) -> Range<usize> {
    let visible = spans_visible_text(spans);
    if visible.is_empty() {
        return *cursor..*cursor;
    }
    let slice = &raw[*cursor..];
    let aligned = align_visible_chars(&visible, slice);
    let Some(first) = aligned.first() else {
        return *cursor..*cursor;
    };
    let last = aligned.last().unwrap_or(first);
    let abs_start = (*cursor + first.0).min(raw.len());
    let abs_end = extend_inline_closers(raw, (*cursor + last.1).min(raw.len()));
    *cursor = abs_end;
    abs_start..abs_end
}

fn spans_visible_text(spans: &[RichSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        match span {
            RichSpan::Text { text, .. } => out.push_str(text),
            RichSpan::WikiLink { display, .. } => out.push_str(display),
            RichSpan::Hashtag { tag, .. } => {
                out.push('#');
                out.push_str(tag);
            }
        }
    }
    out
}

/// Include immediately trailing inline Markdown closing markers (`**`, `*`, `~~`, `` ` ``, `]]`, `_`)
/// on the same line so clicking past the end of styled text lands outside the closing delimiter.
fn extend_inline_closers(raw: &str, mut end: usize) -> usize {
    let bytes = raw.as_bytes();
    while end < bytes.len() {
        match bytes[end] {
            b'*' | b'~' | b'`' | b']' | b'_' => end += 1,
            _ => break,
        }
    }
    end
}

fn find_rule_line_end(raw: &str, mut pos: usize) -> Option<usize> {
    while pos < raw.len() {
        let line_end = raw[pos..].find('\n').map_or(raw.len(), |rel| pos + rel);
        let trimmed = raw[pos..line_end].trim();
        let non_ws: Vec<char> = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
        if non_ws.len() >= 3
            && (non_ws.iter().all(|&c| c == '-')
                || non_ws.iter().all(|&c| c == '*')
                || non_ws.iter().all(|&c| c == '_'))
        {
            return Some(line_end);
        }
        pos = (line_end + 1).min(raw.len());
        if line_end == raw.len() {
            break;
        }
    }
    None
}

fn floor_char_boundary(s: &str, byte: usize) -> usize {
    let mut b = byte.min(s.len());
    while b > 0 && !s.is_char_boundary(b) {
        b -= 1;
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::build_font_manager;
    use crate::views::rich_text::RichParagraph;
    use crate::views::rich_text::layout::layout_rich_spans;
    use mirui::prelude::{Fixed, Point};
    use su_core::parser::parse_markdown_blocks;

    #[test]
    fn duplicate_paragraphs_in_single_block_map_to_distinct_source_offsets() {
        let raw = "今天要认真写代码。\n\n今天要认真写代码。";
        let blocks = parse_markdown_blocks(raw);
        let located = locate_markdown_blocks(blocks, raw);
        assert_eq!(located.len(), 2, "two paragraphs expected");

        let first_start = 0;
        let second_start = "今天要认真写代码。\n\n".len();
        assert_eq!(located[0].source_range.start, first_start);
        assert_eq!(located[1].source_range.start, second_start);

        let fm = build_font_manager();
        let second_spans = match &located[1].block {
            MarkdownBlock::Paragraph { spans } => spans.clone(),
            other => panic!("expected Paragraph, got {other:?}"),
        };
        let layout =
            layout_rich_spans(&fm, &second_spans, 15, false, false, false, Fixed::from_int(500));
        let rich = RichParagraph::new(second_spans, 15, false, false, false);
        let origin = Point {
            x: Fixed::from_int(40),
            y: Fixed::from_int(120),
        };
        rich.install_test_layout(layout, origin);

        // Clicking start of the 2nd identical paragraph must land at `second_start`, never `0`.
        let caret = rich.caret_byte_at_range(
            origin.x + Fixed::from_int(1),
            origin.y + Fixed::from_int(6),
            raw,
            located[1].source_range.clone(),
        );
        assert_eq!(caret, second_start);
    }

    #[test]
    fn multiline_duplicate_lines_map_line_two_start_after_newline_and_markdown() {
        let raw = "**重复行**\n**重复行**";
        let blocks = parse_markdown_blocks(raw);
        let spans = match blocks.into_iter().next() {
            Some(MarkdownBlock::Paragraph { spans }) => spans,
            other => panic!("expected Paragraph, got {other:?}"),
        };
        let fm = build_font_manager();
        let layout = layout_rich_spans(&fm, &spans, 15, false, false, false, Fixed::from_int(500));
        let line_h = layout.line_height;

        let rich = RichParagraph::new(spans, 15, false, false, false);
        let origin = Point {
            x: Fixed::from_int(20),
            y: Fixed::from_int(50),
        };
        rich.install_test_layout(layout, origin);

        let line1_start = rich.caret_byte_at(
            origin.x + Fixed::from_int(1),
            origin.y + Fixed::from_int(6),
            raw,
        );
        assert_eq!(line1_start, "**".len());

        let line2_start = rich.caret_byte_at(
            origin.x + Fixed::from_int(1),
            origin.y + line_h + Fixed::from_int(6),
            raw,
        );
        let expected_line2_text_start = "**重复行**\n**".len();
        assert_eq!(
            line2_start, expected_line2_text_start,
            "clicking start of line 2 must land after newline and opening **, got {line2_start}"
        );

        let line2_end = rich.caret_byte_at(
            origin.x + Fixed::from_int(400),
            origin.y + line_h + Fixed::from_int(6),
            raw,
        );
        assert_eq!(line2_end, raw.len());
    }

    #[test]
    fn aliased_wikilink_and_multiline_plain_text_align_accurately() {
        let raw = "第一行\n第一行\n今天和 **[[老王|王哥]]** 讨论";
        let vis = "第一行\n第一行\n今天和 王哥 讨论";

        let line2_idx = "第一行\n".chars().count();
        assert_eq!(
            map_visible_char_to_raw_byte(vis, line2_idx, raw),
            "第一行\n".len()
        );

        let wang_ge_idx = "第一行\n第一行\n今天和 ".chars().count();
        let expected_wang_ge = "第一行\n第一行\n今天和 **[[老王|".len();
        assert_eq!(
            map_visible_char_to_raw_byte(vis, wang_ge_idx, raw),
            expected_wang_ge
        );

        let discuss_idx = "第一行\n第一行\n今天和 王哥 ".chars().count();
        let expected_discuss = "第一行\n第一行\n今天和 **[[老王|王哥]]** ".len();
        assert_eq!(
            map_visible_char_to_raw_byte(vis, discuss_idx, raw),
            expected_discuss
        );
    }

    #[test]
    fn duplicate_bullets_and_blockquotes_locate_independent_ranges() {
        let raw = "- 相同列表项\n- 相同列表项\n\n> 相同引用\n>\n> 相同引用";
        let blocks = parse_markdown_blocks(raw);
        let located = locate_markdown_blocks(blocks, raw);
        assert_eq!(located.len(), 3, "two bullets and one blockquote expected");
        assert!(
            located[1].source_range.start > located[0].source_range.end,
            "second identical bullet must start strictly after first bullet"
        );
        assert_eq!(located[2].children.len(), 2, "blockquote has two paragraphs");
        assert!(
            located[2].children[1].source_range.start > located[2].children[0].source_range.end,
            "second identical blockquote paragraph must start strictly after first"
        );
    }
}
