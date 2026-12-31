mod document;
mod hyperlink;
mod markup;
use hyperlink::find_bare_url_ranges;
pub use hyperlink::{Hyperlink, markdown_destination};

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
        scan_text_run(content, run.clone(), |link| {
            if let Reference::Page(span) = link {
                spans.push(span);
            }
        });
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

enum Reference {
    Page(InlineSpan),
    BareUrl(Range<usize>),
}

impl Reference {
    fn range(&self) -> Range<usize> {
        match self {
            Self::Page(span) => span.byte_start..span.byte_end,
            Self::BareUrl(range) => range.clone(),
        }
    }
}

/// Share URL and page boundaries between rendering, indexing and editing.
fn scan_text_run(full_content: &str, run: Range<usize>, mut emit: impl FnMut(Reference)) {
    let slice = &full_content[run.clone()];
    let mut urls = find_bare_url_ranges(slice).into_iter().peekable();

    let bytes = slice.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        while urls.next_if(|url| url.end <= i).is_some() {}
        if let Some(url) = urls.peek().filter(|r| r.contains(&i)) {
            if i == url.start {
                emit(Reference::BareUrl(run.start + i..run.start + url.end));
            }
            i = url.end;
            continue;
        }

        if i + 1 < len && bytes[i] == b'[' && bytes[i + 1] == b'[' {
            let abs_pos = run.start + i;
            let escaped = abs_pos > 0 && full_content.as_bytes()[abs_pos - 1] == b'\\';
            if !escaped && let Some((span, consumed_end)) = parse_wikilink_at(slice, i, run.start) {
                emit(Reference::Page(span));
                i = consumed_end;
                continue;
            }
        }

        if bytes[i] == b'#' {
            let abs_pos = run.start + i;
            if is_valid_hashtag_left_boundary(full_content, abs_pos)
                && let Some((span, consumed_end)) = parse_hashtag_at(slice, i, run.start)
            {
                emit(Reference::Page(span));
                i = consumed_end;
                continue;
            }
        }

        let ch = slice[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }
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
