use std::ops::Range;

use crate::parser::{
    collect_scannable_text_runs, find_bare_url_ranges, parse_inline_spans_from_runs,
};

/// Find unlinked plain-text occurrences of `needle` inside scannable text runs of `content`
/// that do not overlap any existing `InlineSpan`.
pub fn find_unlinked_occurrences(content: &str, needle: &str) -> Vec<Range<usize>> {
    find_unlinked_occurrences_multi(content, &[needle])
}

/// Find non-overlapping unlinked plain-text occurrences across multiple `needles` in a single
/// Markdown parse pass, preferring longer needles when two candidates overlap.
pub fn find_unlinked_occurrences_multi(content: &str, needles: &[&str]) -> Vec<Range<usize>> {
    let mut sorted_needles: Vec<&str> = needles
        .iter()
        .copied()
        .filter(|n| !n.is_empty())
        .collect();
    if sorted_needles.is_empty() {
        return Vec::new();
    }
    sorted_needles.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    sorted_needles.dedup();

    let runs = collect_scannable_text_runs(content);
    let existing = parse_inline_spans_from_runs(content, &runs);
    let mut matches = Vec::new();

    for run in runs {
        let slice = &content[run.clone()];
        let url_ranges = find_bare_url_ranges(slice);
        let mut run_matches: Vec<Range<usize>> = Vec::new();

        for &needle in &sorted_needles {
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
                let overlaps_accepted = run_matches
                    .iter()
                    .any(|m| abs_start < m.end && abs_end > m.start);

                if !in_url
                    && !overlaps_span
                    && !overlaps_accepted
                    && ascii_boundaries_ok(content, needle, abs_start, abs_end)
                {
                    run_matches.push(abs_start..abs_end);
                    search_from = local_end;
                } else {
                    let step = slice[local_start..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
                    search_from = local_start + step;
                }
            }
        }

        matches.extend(run_matches);
    }

    matches.sort_by_key(|r| r.start);
    matches
}

/// Check whether `start..end` lies strictly inside a single scannable plain-text run,
/// outside bare URLs, and outside all existing WikiLink / Hashtag spans.
pub fn is_unlinked_range(content: &str, start: usize, end: usize) -> bool {
    if start >= end
        || end > content.len()
        || !content.is_char_boundary(start)
        || !content.is_char_boundary(end)
    {
        return false;
    }
    let runs = collect_scannable_text_runs(content);
    let Some(run) = runs.iter().find(|r| start >= r.start && end <= r.end) else {
        return false;
    };
    let local_start = start - run.start;
    let local_end = end - run.start;
    let url_ranges = find_bare_url_ranges(&content[run.clone()]);
    if url_ranges
        .iter()
        .any(|u| local_start < u.end && local_end > u.start)
    {
        return false;
    }
    let existing = parse_inline_spans_from_runs(content, &runs);
    !existing
        .iter()
        .any(|s| start < s.byte_end && end > s.byte_start)
}

fn ascii_boundaries_ok(content: &str, needle: &str, abs_start: usize, abs_end: usize) -> bool {
    let first_ascii_alnum = needle
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric());
    let last_ascii_alnum = needle
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_alphanumeric());

    let left_ok = !first_ascii_alnum
        || abs_start == 0
        || !content[..abs_start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric());
    let right_ok = !last_ascii_alnum
        || abs_end == content.len()
        || !content[abs_end..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric());
    left_ok && right_ok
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
