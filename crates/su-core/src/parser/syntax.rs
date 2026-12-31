use crate::model::{InlineSpan, LinkStyle};

/// Check if a string can be safely used as the target of `[[target]]` or `[[target|display]]`.
pub fn is_valid_wikilink_target(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(char::is_whitespace)
        && !name.contains(['[', ']', '|', '\n', '\r'])
}

/// Check if a string can be safely used as the display portion of `[[target|display]]`.
pub fn is_valid_wikilink_display(display: &str) -> bool {
    let trimmed = display.trim();
    !trimmed.is_empty() && !trimmed.contains(['[', ']', '\n', '\r'])
}

/// Check if a string is a valid hashtag body (used when deciding if a renamed entity can stay `#tag`).
pub fn is_valid_hashtag_name(name: &str) -> bool {
    if name.is_empty() || name.starts_with('/') || name.ends_with('/') || name.contains("//") {
        return false;
    }
    name.chars().all(is_valid_tag_char)
}

/// Format a page reference as `#name`, falling back to `[[name]]` when `name`
/// contains characters that cannot appear inside a hashtag (such as spaces).
pub fn format_hashtag_or_wikilink(name: &str) -> String {
    if is_valid_hashtag_name(name) {
        format!("#{name}")
    } else {
        format!("[[{name}]]")
    }
}

/// Parse `[[target]]` or `[[target|display]]` starting at `start_in_slice`.
pub(super) fn parse_wikilink_at(
    slice: &str,
    start_in_slice: usize,
    run_offset: usize,
) -> Option<(InlineSpan, usize)> {
    let after_open = start_in_slice + 2;
    let rem = &slice[after_open..];

    let mut close_rel = None;
    let mut byte_idx = 0usize;
    let rem_bytes = rem.as_bytes();
    while byte_idx < rem_bytes.len() {
        let b = rem_bytes[byte_idx];
        if b == b'\n' || b == b'\r' || b == b'[' {
            return None;
        }
        if b == b']' && byte_idx + 1 < rem_bytes.len() && rem_bytes[byte_idx + 1] == b']' {
            close_rel = Some(byte_idx);
            break;
        }
        let ch = rem[byte_idx..].chars().next()?;
        byte_idx += ch.len_utf8();
    }

    let inner_len = close_rel?;
    let inner = &rem[..inner_len];
    let (target, display) = inner
        .split_once('|')
        .map_or((inner, None), |(target, display)| (target, Some(display)));
    if !is_valid_wikilink_target(target) {
        return None;
    }

    let display_text = display
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let end_in_slice = after_open + inner_len + 2;
    Some((
        InlineSpan {
            style: LinkStyle::WikiLink,
            target: target.trim_end().to_owned(),
            display_text,
            byte_start: run_offset + start_in_slice,
            byte_end: run_offset + end_in_slice,
        },
        end_in_slice,
    ))
}

/// Validate the character immediately preceding `#` in the full document.
pub(super) fn is_valid_hashtag_left_boundary(full_content: &str, abs_hash_pos: usize) -> bool {
    if abs_hash_pos == 0 {
        return true;
    }
    let Some(prev_char) = full_content[..abs_hash_pos].chars().next_back() else {
        return true;
    };
    if prev_char.is_ascii_alphanumeric() || prev_char == '#' || prev_char == '\\' {
        return false;
    }
    true
}

/// Parse `#tag` or `#parent/child` starting at `start_in_slice` (where byte is `#`).
pub(super) fn parse_hashtag_at(
    slice: &str,
    start_in_slice: usize,
    run_offset: usize,
) -> Option<(InlineSpan, usize)> {
    let after_hash = start_in_slice + 1;
    if after_hash >= slice.len() {
        return None;
    }

    let rem = &slice[after_hash..];
    let first_char = rem.chars().next()?;
    if !is_valid_tag_char(first_char) || first_char == '/' {
        return None;
    }

    let mut end_rel = 0usize;
    let mut prev_was_slash = false;
    for ch in rem.chars() {
        if !is_valid_tag_char(ch) {
            break;
        }
        if ch == '/' && prev_was_slash {
            break;
        }
        prev_was_slash = ch == '/';
        end_rel += ch.len_utf8();
    }

    let mut tag_str = &rem[..end_rel];
    while tag_str.ends_with('/') {
        tag_str = &tag_str[..tag_str.len() - 1];
    }

    if tag_str.is_empty() {
        return None;
    }

    let consumed_end = after_hash + tag_str.len();
    Some((
        InlineSpan {
            style: LinkStyle::Hashtag,
            target: tag_str.to_string(),
            display_text: None,
            byte_start: run_offset + start_in_slice,
            byte_end: run_offset + consumed_end,
        },
        consumed_end,
    ))
}

/// Allowed characters inside a `#hashtag` body.
/// Allows letters, numbers, CJK/Unicode word chars, plus `/`, `-`, `_`.
/// Stops at whitespace, control chars, and ASCII/CJK punctuation.
pub fn is_valid_tag_char(ch: char) -> bool {
    if ch.is_whitespace() || ch.is_control() {
        return false;
    }
    if matches!(ch, '/' | '-' | '_') {
        return true;
    }
    if ch.is_ascii_punctuation() {
        return false;
    }
    if is_cjk_or_general_punctuation(ch) {
        return false;
    }
    true
}

fn is_cjk_or_general_punctuation(ch: char) -> bool {
    matches!(
        ch,
        '，' | '。'
            | '！'
            | '？'
            | '；'
            | '：'
            | '、'
            | '（'
            | '）'
            | '【'
            | '】'
            | '《'
            | '》'
            | '「'
            | '」'
            | '『'
            | '』'
            | '“'
            | '”'
            | '‘'
            | '’'
            | '·'
            | '—'
            | '…'
            | '～'
            | '｜'
            | '＠'
            | '＃'
            | '￥'
            | '％'
            | '＆'
            | '＊'
            | '＋'
            | '＝'
            | '＼'
            | '〈'
            | '〉'
            | '〔'
            | '〕'
            | '｛'
            | '｝'
            | '\u{2000}'..='\u{206F}'
            | '\u{3000}'..='\u{303F}'
    )
}
