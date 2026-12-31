use super::{InlineKind, InlineMarkup};
use pulldown_cmark::LinkType;
use std::ops::Range;

/// Encode a single Markdown destination without interpreting its scheme or path.
pub fn markdown_destination(value: &str) -> Option<String> {
    if value.trim().is_empty() || value.contains(['\0', '\r', '\n']) {
        return None;
    }
    let mut result = String::with_capacity(value.len());
    let quoted = value.contains(['(', ')']) || value.contains(char::is_whitespace);
    if quoted {
        result.push('<');
    }
    for (index, ch) in value.char_indices() {
        match ch {
            '\\' | '|' | '<' | '>' => result.push('\\'),
            // Preserve literal entity-like sequences while keeping query strings readable.
            '&' if value[index + 1..]
                .trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '#')
                .starts_with(';') =>
            {
                result.push('\\')
            }
            _ => {}
        }
        result.push(ch);
    }
    if quoted {
        result.push('>');
    }
    Some(result)
}

/// Include the angle brackets in the replacement range, leaving titles intact.
fn destination_len(value: &str) -> usize {
    if !value.starts_with('<') {
        return value.find(char::is_whitespace).unwrap_or(value.len());
    }
    let mut chars = value.char_indices();
    while let Some((i, ch)) = chars.next() {
        match ch {
            '\\' => {
                chars.next();
            }
            '>' => return i + 1,
            _ => {}
        }
    }
    value.len()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hyperlink {
    pub url: String,
    /// An inline destination can be replaced without changing its title.
    /// Reference links instead get a local inline destination on edit.
    pub destination: Option<Range<usize>>,
}

impl InlineMarkup {
    pub(super) fn bare_url(source: Range<usize>, text: &str) -> Self {
        Self {
            kind: InlineKind::MarkdownLink,
            content: source.clone(),
            hyperlink: Some(Box::new(Hyperlink {
                url: text[source.clone()].to_owned(),
                destination: Some(source.clone()),
            })),
            source,
        }
    }

    pub(super) fn markdown_link(
        source: Range<usize>,
        text: &str,
        link_type: LinkType,
        url: &str,
    ) -> Self {
        let raw = &text[source.clone()];
        let start = source.start + 1;
        let mut destination = None;
        let content = if matches!(link_type, LinkType::Autolink | LinkType::Email) {
            let label = start..source.end - 1;
            destination = Some(label.clone());
            label
        } else if let Some(end) = label_end(raw) {
            if link_type == LinkType::Inline {
                let tail = &raw[end + 1..];
                if let Some(body) = tail.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
                    let value = body.trim_start();
                    let offset = source.end - 1 - value.len();
                    destination = Some(offset..offset + destination_len(value));
                }
            }
            start..source.start + end
        } else {
            source.clone()
        };
        Self {
            kind: InlineKind::MarkdownLink,
            content,
            hyperlink: Some(Box::new(Hyperlink {
                url: if link_type == LinkType::Email {
                    format!("mailto:{url}")
                } else {
                    url.into()
                },
                destination,
            })),
            source,
        }
    }
}

// Pulldown supplies the full link range. Count nested brackets in its label,
// skipping escaped characters and code spans.
fn label_end(raw: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut chars = raw.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        match ch {
            '\\' => {
                chars.next();
            }
            '`' => {
                let count = raw[i..].bytes().take_while(|&b| b == b'`').count();
                let ticks = &raw[i..i + count];
                if let Some(end) = raw[i + count..].find(ticks) {
                    let after = i + count * 2 + end;
                    while chars.next_if(|(at, _)| *at < after).is_some() {}
                }
            }
            '[' => depth += 1,
            ']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Exclude sentence punctuation and unmatched closing brackets while keeping
/// balanced URL components, such as Wikipedia titles and IPv6 hosts.
pub(crate) fn find_bare_url_ranges(slice: &str) -> Vec<Range<usize>> {
    let mut ranges = vec![];
    let mut offset = 0;
    while let Some(colon) = slice[offset..].find("://") {
        let colon = offset + colon;
        offset = colon + 3;
        // In prose, require the visible :// separator so ordinary words
        // followed by a colon stay text. Explicit links accept any destination.
        let prefix = slice[..colon]
            .trim_end_matches(|c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        let start = prefix.len();
        if !slice.as_bytes()[start].is_ascii_alphabetic() || prefix.ends_with('_') {
            continue;
        }
        let body_start = offset;
        let mut parens = 0usize;
        let mut brackets = 0usize;
        for ch in slice[offset..].chars() {
            match ch {
                '(' => parens += 1,
                ')' if parens > 0 => parens -= 1,
                '[' => brackets += 1,
                ']' if brackets > 0 => brackets -= 1,
                '<' | '>' | '"' | '\'' | ')' | ']' | '}' | '，' | '。' | '！' | '？' | '；'
                | '：' | '（' | '）' | '【' | '】' | '《' | '》' | '“' | '”' | '、' | '「'
                | '」' => break,
                c if c.is_whitespace() => break,
                _ => {}
            }
            offset += ch.len_utf8();
        }
        let candidate = slice[start..offset].trim_end_matches(['.', ',', '!', '?', ';', ':']);
        if start + candidate.len() > body_start {
            ranges.push(start..start + candidate.len());
        }
    }
    ranges
}
