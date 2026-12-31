use su_core::model::SuggestMode;
use su_core::parser::{is_valid_tag_char, is_valid_wikilink_target};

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

    // 1. Check WikiLink trigger `[[` or full-width `【【`
    let wl_half = line.rfind("[[");
    let wl_full = line.rfind("【【");
    let wl_pos = match (wl_half, wl_full) {
        (Some(a), Some(b)) => Some(if a >= b {
            (a, 2usize)
        } else {
            (b, "【【".len())
        }),
        (Some(a), None) => Some((a, 2)),
        (None, Some(b)) => Some((b, "【【".len())),
        (None, None) => None,
    };

    if let Some((rel_pos, trig_len)) = wl_pos {
        let after = &line[rel_pos + trig_len..];
        if (after.is_empty() || is_valid_wikilink_target(after)) && !after.contains("】】") {
            return Some((
                SuggestMode::WikiLink,
                line_start + rel_pos,
                after.to_string(),
            ));
        }
    }

    // 2. Check Hashtag trigger `#` or full-width `＃`
    let ht_half = line.rfind('#');
    let ht_full = line.rfind('＃');
    let ht_pos = match (ht_half, ht_full) {
        (Some(a), Some(b)) => Some(if a >= b {
            (a, 1usize)
        } else {
            (b, '＃'.len_utf8())
        }),
        (Some(a), None) => Some((a, 1)),
        (None, Some(b)) => Some((b, '＃'.len_utf8())),
        (None, None) => None,
    };

    if let Some((rel_pos, trig_len)) = ht_pos {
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
    match mode {
        SuggestMode::WikiLink => format!("[[{canonical_name}]]"),
        SuggestMode::Hashtag => format!("#{canonical_name} "),
    }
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
