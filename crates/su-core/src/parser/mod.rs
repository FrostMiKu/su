mod document;
mod markup;

pub use document::{
    BLOCK_BREAK, FencedCode, LineMarker, MarkdownDocument, MarkdownLine, RenderedText, page_source,
};
pub use markup::{InlineKind, InlineMarkup};
mod mentions;
mod syntax;

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::model::InlineSpan;
pub use mentions::{
    find_unlinked_occurrences, find_unlinked_occurrences_multi, is_unlinked_range, make_snippet,
};
use syntax::{parse_hashtag_at, parse_wikilink_at};
pub use syntax::{
    format_hashtag_or_wikilink, is_valid_hashtag_left_boundary, is_valid_hashtag_name,
    is_valid_tag_char, is_valid_wikilink_display, is_valid_wikilink_target,
};

/// Single source of truth for Markdown extensions across link scanning, mention discovery,
/// and rich block AST rendering.
pub(crate) const MARKDOWN_OPTIONS: Options = Options::ENABLE_STRIKETHROUGH
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_TABLES);

/// Extract all valid WikiLink and Hashtag spans from Markdown content with exact UTF-8 byte offsets.
pub fn parse_inline_spans(content: &str) -> Vec<InlineSpan> {
    let text_runs = collect_scannable_text_runs(content);
    parse_inline_spans_from_runs(content, &text_runs)
}

/// Extract all valid WikiLink and Hashtag spans from pre-collected scannable text runs.
pub(crate) fn parse_inline_spans_from_runs(
    content: &str,
    text_runs: &[Range<usize>],
) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    for run in text_runs {
        scan_text_run(content, run.clone(), &mut spans);
    }
    spans.sort_by_key(|s| s.byte_start);
    spans
}

/// Collect contiguous unescaped `Event::Text` byte ranges outside code blocks, inline code, links, and images.
pub(crate) fn collect_scannable_text_runs(content: &str) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    let mut code_block_depth = 0usize;
    let mut link_depth = 0usize;
    let mut image_depth = 0usize;

    let parser = Parser::new_ext(content, MARKDOWN_OPTIONS).into_offset_iter();

    for (event, range) in parser {
        match event {
            Event::Start(Tag::CodeBlock(_)) => code_block_depth += 1,
            Event::End(TagEnd::CodeBlock) => code_block_depth = code_block_depth.saturating_sub(1),
            Event::Start(Tag::Link { .. }) => link_depth += 1,
            Event::End(TagEnd::Link) => link_depth = link_depth.saturating_sub(1),
            Event::Start(Tag::Image { .. }) => image_depth += 1,
            Event::End(TagEnd::Image) => image_depth = image_depth.saturating_sub(1),
            Event::Text(text) => {
                if code_block_depth > 0 || link_depth > 0 || image_depth > 0 {
                    continue;
                }
                if range.end > content.len()
                    || !content.is_char_boundary(range.start)
                    || !content.is_char_boundary(range.end)
                {
                    continue;
                }
                if &content[range.clone()] != text.as_ref() {
                    continue;
                }
                if let Some(last) = runs.last_mut() {
                    if last.end == range.start {
                        last.end = range.end;
                        continue;
                    }
                }
                runs.push(range);
            }
            _ => {}
        }
    }

    runs
}

/// Scan a contiguous raw text run for `[[WikiLink]]`, `[[WikiLink|Display]]`, and `#hashtag`.
fn scan_text_run(full_content: &str, run: Range<usize>, out: &mut Vec<InlineSpan>) {
    let slice = &full_content[run.clone()];
    let url_ranges = find_bare_url_ranges(slice);

    let bytes = slice.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        if let Some(url_end) = url_ranges
            .iter()
            .find(|r| i >= r.start && i < r.end)
            .map(|r| r.end)
        {
            i = url_end;
            continue;
        }

        if i + 1 < len && bytes[i] == b'[' && bytes[i + 1] == b'[' {
            let abs_pos = run.start + i;
            let escaped = abs_pos > 0 && full_content.as_bytes()[abs_pos - 1] == b'\\';
            if !escaped {
                if let Some((span, consumed_end)) = parse_wikilink_at(slice, i, run.start) {
                    out.push(span);
                    i = consumed_end;
                    continue;
                }
            }
        }

        if bytes[i] == b'#' {
            let abs_pos = run.start + i;
            if is_valid_hashtag_left_boundary(full_content, abs_pos) {
                if let Some((span, consumed_end)) = parse_hashtag_at(slice, i, run.start) {
                    out.push(span);
                    i = consumed_end;
                    continue;
                }
            }
        }

        let ch = slice[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }
}

/// Find bare `http://` or `https://` URL ranges inside a text slice.
pub(crate) fn find_bare_url_ranges(slice: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut search_from = 0usize;

    while search_from < slice.len() {
        let rem = &slice[search_from..];
        let next_http = rem.find("http://").map(|p| (p, 7));
        let next_https = rem.find("https://").map(|p| (p, 8));
        let found = match (next_http, next_https) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };

        let Some((rel_start, scheme_len)) = found else {
            break;
        };

        let start = search_from + rel_start;
        let mut end = start + scheme_len;
        for ch in slice[end..].chars() {
            if ch.is_whitespace() || is_url_stopper(ch) {
                break;
            }
            end += ch.len_utf8();
        }
        ranges.push(start..end);
        search_from = end;
    }

    ranges
}

fn is_url_stopper(ch: char) -> bool {
    matches!(
        ch,
        '<' | '>'
            | '"'
            | '\''
            | ')'
            | ']'
            | '}'
            | '，'
            | '。'
            | '！'
            | '？'
            | '；'
            | '（'
            | '）'
            | '【'
            | '】'
            | '《'
            | '》'
    )
}

/// Toggle a Markdown task checkbox (`[ ]` <-> `[x]`) at `checkbox_byte` (the `[` byte offset).
/// Returns the updated Markdown string when `checkbox_byte` points to a valid 3-byte marker.
pub fn toggle_task_checkbox(content: &str, checkbox_byte: usize) -> Option<String> {
    let bytes = content.as_bytes();
    if checkbox_byte + 3 > bytes.len()
        || !content.is_char_boundary(checkbox_byte)
        || !content.is_char_boundary(checkbox_byte + 3)
    {
        return None;
    }
    if bytes[checkbox_byte] != b'[' || bytes[checkbox_byte + 2] != b']' {
        return None;
    }
    let replacement = match bytes[checkbox_byte + 1] {
        b' ' => "x",
        b'x' | b'X' => " ",
        _ => return None,
    };
    let mut updated = String::with_capacity(content.len());
    updated.push_str(&content[..checkbox_byte + 1]);
    updated.push_str(replacement);
    updated.push_str(&content[checkbox_byte + 2..]);
    Some(updated)
}
