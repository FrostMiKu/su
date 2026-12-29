use std::ops::Range;

use crate::parser::{collect_scannable_text_runs, find_bare_url_ranges, parse_inline_spans};

/// Find unlinked plain-text occurrences of `needle` inside scannable text runs of `content`
/// that do not overlap any existing `InlineSpan`.
pub fn find_unlinked_occurrences(content: &str, needle: &str) -> Vec<Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    let existing = parse_inline_spans(content);
    let runs = collect_scannable_text_runs(content);
    let mut matches = Vec::new();

    for run in runs {
        let slice = &content[run.clone()];
        let url_ranges = find_bare_url_ranges(slice);
        let mut search_from = 0usize;

        while search_from < slice.len() {
            let Some(rel) = slice[search_from..].find(needle) else {
                break;
            };
            let local_start = search_from + rel;
            let local_end = local_start + needle.len();
            let abs_start = run.start + local_start;
            let abs_end = run.start + local_end;

            let in_url = url_ranges
                .iter()
                .any(|u| local_start < u.end && local_end > u.start);
            let overlaps_span = existing
                .iter()
                .any(|s| abs_start < s.byte_end && abs_end > s.byte_start);

            let ascii_boundary_ok = if needle.is_ascii() {
                let left_ok = abs_start == 0
                    || !content[..abs_start]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_ascii_alphanumeric());
                let right_ok = abs_end == content.len()
                    || !content[abs_end..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphanumeric());
                left_ok && right_ok
            } else {
                true
            };

            if !in_url && !overlaps_span && ascii_boundary_ok {
                matches.push(abs_start..abs_end);
            }

            search_from = local_end;
        }
    }

    matches
}

/// Build a compact context snippet around a byte range (safely aligned to UTF-8 char boundaries).
pub fn make_snippet(
    content: &str,
    center_start: usize,
    center_end: usize,
    radius_chars: usize,
) -> String {
    let single_line = content.replace('\n', " ");
    let safe_start = center_start.min(single_line.len());
    let safe_end = center_end.min(single_line.len());

    let mut start_byte = 0usize;
    let before = &single_line[..safe_start];
    let before_chars: Vec<(usize, char)> = before.char_indices().collect();
    if before_chars.len() > radius_chars {
        start_byte = before_chars[before_chars.len() - radius_chars].0;
    }

    let mut end_byte = single_line.len();
    let after = &single_line[safe_end..];
    let after_chars: Vec<(usize, char)> = after.char_indices().collect();
    if after_chars.len() > radius_chars {
        end_byte = safe_end + after_chars[radius_chars].0;
    }

    let mut snippet = String::new();
    if start_byte > 0 {
        snippet.push('…');
    }
    snippet.push_str(single_line[start_byte..end_byte].trim());
    if end_byte < single_line.len() {
        snippet.push('…');
    }
    snippet
}
