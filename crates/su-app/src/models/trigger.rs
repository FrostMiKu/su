use su_core::model::SuggestMode;
use su_core::parser::{is_valid_tag_char, is_valid_wikilink_target};

/// Canonical marker inserted by completions and the command menu.
pub fn completion_marker(mode: SuggestMode) -> &'static str {
    match mode {
        SuggestMode::WikiLink => "[[",
        SuggestMode::Hashtag => "#",
    }
}

fn last_marker(line: &str, mode: SuggestMode) -> Option<(usize, usize)> {
    let full_width = match mode {
        SuggestMode::WikiLink => "【【",
        SuggestMode::Hashtag => "＃",
    };
    [completion_marker(mode), full_width]
        .into_iter()
        .filter_map(|marker| Some((line.rfind(marker)?, marker.len())))
        .max_by_key(|&(start, _)| start)
}

/// Detect whether the cursor sits immediately after a WikiLink (`[[` / `【【`)
/// or Hashtag (`#` / `＃`) autocomplete trigger.
///
/// Returns `Some((mode, trigger_start_byte, query_text))`.
pub fn detect_trigger(text: &str, cursor_byte: usize) -> Option<(SuggestMode, usize, String)> {
    let mut end = cursor_byte.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let prefix = &text[..end];
    let line_start = prefix.rfind('\n').map(|p| p + 1).unwrap_or(0);
    let line = &prefix[line_start..];

    if let Some((rel_pos, trig_len)) = last_marker(line, SuggestMode::WikiLink) {
        let after = &line[rel_pos + trig_len..];
        if (after.is_empty() || is_valid_wikilink_target(after)) && !after.contains("】】") {
            return Some((
                SuggestMode::WikiLink,
                line_start + rel_pos,
                after.to_string(),
            ));
        }
    }

    if let Some((rel_pos, trig_len)) = last_marker(line, SuggestMode::Hashtag) {
        let abs_pos = line_start + rel_pos;
        let left_ok = if abs_pos == 0 {
            true
        } else {
            text[..abs_pos]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '#' && c != '\\')
        };
        let after = &line[rel_pos + trig_len..];
        let body_ok = after.chars().all(is_valid_tag_char);
        if left_ok && body_ok {
            return Some((SuggestMode::Hashtag, abs_pos, after.to_string()));
        }
    }

    None
}

/// Normalize autocomplete insertion:
/// - WikiLink -> `[[实体名]]`
/// - Hashtag  -> `#标签名 ` (with trailing half-width space so subsequent CJK text stays separate)
pub fn format_completion(mode: SuggestMode, canonical_name: &str) -> String {
    let marker = completion_marker(mode);
    let suffix = match mode {
        SuggestMode::WikiLink => "]]",
        SuggestMode::Hashtag => " ",
    };
    format!("{marker}{canonical_name}{suffix}")
}

/// Extend `trigger_end` past auto-paired closing WikiLink brackets (`]]` / `】】`)
/// immediately following the caret so accepting a suggestion keeps a single closing pair.
pub fn completion_replace_end(mode: SuggestMode, text: &str, trigger_end: usize) -> usize {
    let end = text.floor_char_boundary(trigger_end.min(text.len()));
    if matches!(mode, SuggestMode::WikiLink) {
        let rest = &text[end..];
        if rest.starts_with("]]") {
            return end + "]]".len();
        }
        if rest.starts_with("】】") {
            return end + "】】".len();
        }
    }
    end
}
