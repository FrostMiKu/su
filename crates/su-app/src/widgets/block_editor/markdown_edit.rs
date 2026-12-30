use std::ops::Range;

/// Result of pressing plain `Enter` inside an active Markdown block editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnterAction {
    /// Stay inside the current block: replace `replace_range` with `insert`
    /// and place the collapsed caret at `new_cursor`.
    EditInPlace {
        replace_range: Range<usize>,
        insert: String,
        new_cursor: usize,
    },
    /// Exit the current block into a new block below.
    /// `left` stays in the current block; `right` seeds the new focused block.
    SplitBlock { left: String, right: String },
}

/// Result of pressing `Tab` or `Shift+Tab` inside a Markdown list or fenced code block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabEdit {
    pub replace_range: Range<usize>,
    pub insert: String,
    pub new_cursor: usize,
}

const INDENT_SPACES: &str = "  ";

/// Decide whether plain `Enter` continues the current Markdown container in place
/// (fenced code block, list/task item, blockquote) or splits into the next block.
pub fn resolve_enter(text: &str, sel_start: usize, sel_end: usize) -> EnterAction {
    let (start, end) = normalized_selection(text, sel_start, sel_end);
    let line_start = text[..start].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let line_end = text[start..].find('\n').map(|p| start + p).unwrap_or(text.len());
    let line = &text[line_start..line_end];
    let col = start - line_start;

    // 1. Fenced code block (` ``` ` / `~~~`)
    let fence_before = open_fence_before_line(text, line_start);
    if let Some(fence) = fence_before {
        if let Some(close_end) = closing_fence_end(line, fence) {
            if col >= close_end && end >= line_end {
                let right = if end < text.len() && text.as_bytes()[end] == b'\n' {
                    text[end + 1..].to_string()
                } else {
                    text[end..].to_string()
                };
                return EnterAction::SplitBlock {
                    left: text[..start].to_string(),
                    right,
                };
            }
            return insert_newline_in_place(start, end, "");
        }
        let indent = leading_indent(&line[..col]);
        return insert_newline_in_place(start, end, indent);
    }

    if let Some((_, open_end)) = parse_opening_fence(line)
        && col >= open_end
    {
        return insert_newline_in_place(start, end, "");
    }

    // 2. Blockquote (`> `) and/or list item (`- `, `* `, `+ `, `1. `, `1) `, `- [ ] `)
    if let Some(container) = parse_line_container(line) {
        if col < container.prefix_len {
            if line_start > 0 {
                return insert_newline_in_place(start, end, "");
            }
            return EnterAction::SplitBlock {
                left: text[..start].to_string(),
                right: text[end..].to_string(),
            };
        }

        let body = &line[container.prefix_len..];
        let is_empty_item = start == end && body.trim().is_empty();
        if !is_empty_item {
            let continuation = container.continuation_prefix();
            return insert_newline_in_place(start, end, &continuation);
        }

        // Pressing Enter on an empty container line first steps out one nesting level.
        if let Some(reduced) = container.reduced_prefix() {
            let new_cursor = line_start + reduced.len();
            return EnterAction::EditInPlace {
                replace_range: line_start..line_end,
                insert: reduced,
                new_cursor,
            };
        }

        // Top-level empty container line:
        // - If it is line 0, strip the marker in place so this block becomes plain text.
        // - If preceding lines exist, drop the empty marker line and exit to a new block below.
        if line_start == 0 {
            return EnterAction::EditInPlace {
                replace_range: 0..line_end,
                insert: String::new(),
                new_cursor: 0,
            };
        }

        let left = text[..line_start - 1].to_string();
        let right = if line_end < text.len() {
            text[line_end + 1..].to_string()
        } else {
            String::new()
        };
        return EnterAction::SplitBlock { left, right };
    }

    // 3. Plain paragraph / heading / horizontal rule -> split into the next block
    EnterAction::SplitBlock {
        left: text[..start].to_string(),
        right: text[end..].to_string(),
    }
}

/// Handle `Tab` / `Shift+Tab` indentation inside list items and fenced code blocks.
/// Returns `None` outside those containers so default focus traversal remains intact.
pub fn resolve_tab(text: &str, sel_start: usize, sel_end: usize, shift: bool) -> Option<TabEdit> {
    let (start, end) = normalized_selection(text, sel_start, sel_end);
    let line_start = text[..start].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let line_end = text[start..].find('\n').map(|p| start + p).unwrap_or(text.len());
    let line = &text[line_start..line_end];

    // 1. Inside an open fenced code block (body lines only)
    if let Some(fence) = open_fence_before_line(text, line_start) {
        if closing_fence_end(line, fence).is_some() {
            return None;
        }
        if !shift {
            return Some(TabEdit {
                replace_range: start..end,
                insert: INDENT_SPACES.to_string(),
                new_cursor: start + INDENT_SPACES.len(),
            });
        }
        return outdent_at(text, line_start, start);
    }

    // 2. List item (top-level or inside blockquote)
    let container = parse_line_container(line)?;
    container.list.as_ref()?;
    let indent_pos = line_start + container.quote_prefix_len;
    if !shift {
        let delta = INDENT_SPACES.len();
        return Some(TabEdit {
            replace_range: indent_pos..indent_pos,
            insert: INDENT_SPACES.to_string(),
            new_cursor: end + delta,
        });
    }
    outdent_at(text, indent_pos, end)
}

fn outdent_at(text: &str, indent_pos: usize, cursor: usize) -> Option<TabEdit> {
    let rest = &text[indent_pos..];
    let remove = if rest.starts_with('\t') {
        1
    } else if rest.starts_with("  ") {
        2
    } else if rest.starts_with(' ') {
        1
    } else {
        0
    };
    if remove == 0 {
        return Some(TabEdit {
            replace_range: indent_pos..indent_pos,
            insert: String::new(),
            new_cursor: cursor,
        });
    }
    let new_cursor = if cursor >= indent_pos + remove {
        cursor - remove
    } else if cursor > indent_pos {
        indent_pos
    } else {
        cursor
    };
    Some(TabEdit {
        replace_range: indent_pos..indent_pos + remove,
        insert: String::new(),
        new_cursor,
    })
}

fn insert_newline_in_place(start: usize, end: usize, prefix: &str) -> EnterAction {
    let mut insert = String::with_capacity(1 + prefix.len());
    insert.push('\n');
    insert.push_str(prefix);
    let new_cursor = start + insert.len();
    EnterAction::EditInPlace {
        replace_range: start..end,
        insert,
        new_cursor,
    }
}

fn normalized_selection(text: &str, sel_start: usize, sel_end: usize) -> (usize, usize) {
    let a = text.floor_char_boundary(sel_start.min(text.len()));
    let b = text.floor_char_boundary(sel_end.min(text.len()));
    if a <= b { (a, b) } else { (b, a) }
}

fn leading_indent(s: &str) -> &str {
    let len = s
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    &s[..len]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FenceSpec {
    byte: u8,
    len: usize,
}

fn open_fence_before_line(text: &str, line_start: usize) -> Option<FenceSpec> {
    let mut open: Option<FenceSpec> = None;
    for prev_line in text[..line_start].split('\n') {
        if let Some(fence) = open {
            if closing_fence_end(prev_line, fence).is_some() {
                open = None;
            }
        } else if let Some((fence, _)) = parse_opening_fence(prev_line) {
            open = Some(fence);
        }
    }
    open
}

fn parse_opening_fence(line: &str) -> Option<(FenceSpec, usize)> {
    let bytes = line.as_bytes();
    let spaces = bytes.iter().take(4).take_while(|&&b| b == b' ').count();
    if spaces > 3 || spaces >= bytes.len() {
        return None;
    }
    let ch = bytes[spaces];
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let count = bytes[spaces..].iter().take_while(|&&b| b == ch).count();
    if count < 3 {
        return None;
    }
    let marker_end = spaces + count;
    if ch == b'`' && bytes[marker_end..].contains(&b'`') {
        return None;
    }
    Some((FenceSpec { byte: ch, len: count }, marker_end))
}

fn closing_fence_end(line: &str, fence: FenceSpec) -> Option<usize> {
    let bytes = line.as_bytes();
    let spaces = bytes.iter().take(4).take_while(|&&b| b == b' ').count();
    if spaces > 3 || spaces >= bytes.len() {
        return None;
    }
    let count = bytes[spaces..]
        .iter()
        .take_while(|&&b| b == fence.byte)
        .count();
    if count < fence.len {
        return None;
    }
    let marker_end = spaces + count;
    if bytes[marker_end..].iter().all(|&b| b == b' ' || b == b'\t') {
        Some(marker_end)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LineContainer<'a> {
    prefix_len: usize,
    quote_layers: usize,
    quote_prefix_len: usize,
    prev_quote_prefix_len: usize,
    quote_raw: &'a str,
    list: Option<ListMarker<'a>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ListMarker<'a> {
    indent: &'a str,
    kind: ListMarkerKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListMarkerKind {
    Bullet(char),
    Task(char),
    Ordered(u64, char),
}

impl<'a> LineContainer<'a> {
    fn continuation_prefix(&self) -> String {
        let mut out = String::new();
        if self.quote_layers > 0 {
            out.push_str(self.quote_raw);
            if !out.ends_with(' ') && !out.ends_with('\t') {
                out.push(' ');
            }
        }
        if let Some(list) = &self.list {
            out.push_str(list.indent);
            match list.kind {
                ListMarkerKind::Bullet(ch) => {
                    out.push(ch);
                    out.push(' ');
                }
                ListMarkerKind::Task(ch) => {
                    out.push(ch);
                    out.push_str(" [ ] ");
                }
                ListMarkerKind::Ordered(num, delim) => {
                    out.push_str(&num.saturating_add(1).to_string());
                    out.push(delim);
                    out.push(' ');
                }
            }
        }
        out
    }

    /// Reduce one nesting level for an empty container line (`  - ` -> `- `, `> - ` -> `> `, `> > ` -> `> `).
    /// Returns `None` when already at top level.
    fn reduced_prefix(&self) -> Option<String> {
        if let Some(list) = &self.list {
            if !list.indent.is_empty() {
                let shrunk = shrink_one_indent(list.indent);
                let mut out = String::new();
                if self.quote_layers > 0 {
                    out.push_str(self.quote_raw);
                    if !out.ends_with(' ') && !out.ends_with('\t') {
                        out.push(' ');
                    }
                }
                out.push_str(shrunk);
                match list.kind {
                    ListMarkerKind::Bullet(ch) => {
                        out.push(ch);
                        out.push(' ');
                    }
                    ListMarkerKind::Task(ch) => {
                        out.push(ch);
                        out.push_str(" [ ] ");
                    }
                    ListMarkerKind::Ordered(num, delim) => {
                        out.push_str(&num.to_string());
                        out.push(delim);
                        out.push(' ');
                    }
                }
                return Some(out);
            }
            if self.quote_layers > 0 {
                let mut out = self.quote_raw.to_string();
                if !out.ends_with(' ') && !out.ends_with('\t') {
                    out.push(' ');
                }
                return Some(out);
            }
            return None;
        }

        if self.quote_layers > 1 {
            let mut out = self.quote_raw[..self.prev_quote_prefix_len].to_string();
            if !out.ends_with(' ') && !out.ends_with('\t') {
                out.push(' ');
            }
            return Some(out);
        }

        None
    }
}

fn shrink_one_indent(indent: &str) -> &str {
    indent
        .strip_suffix('\t')
        .or_else(|| indent.strip_suffix("  "))
        .or_else(|| indent.strip_suffix(' '))
        .unwrap_or("")
}

fn parse_line_container(line: &str) -> Option<LineContainer<'_>> {
    let bytes = line.as_bytes();
    let mut pos = 0usize;
    let mut quote_layers = 0usize;
    let mut prev_quote_prefix_len = 0usize;

    loop {
        let spaces = bytes[pos..]
            .iter()
            .take(4)
            .take_while(|&&b| b == b' ')
            .count();
        if spaces <= 3 && pos + spaces < bytes.len() && bytes[pos + spaces] == b'>' {
            prev_quote_prefix_len = pos;
            pos += spaces + 1;
            if pos < bytes.len() && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
                pos += 1;
            }
            quote_layers += 1;
        } else {
            break;
        }
    }

    let quote_prefix_len = pos;
    let quote_raw = &line[..quote_prefix_len];
    let list_parsed = parse_list_marker(&line[quote_prefix_len..]);

    if quote_layers == 0 && list_parsed.is_none() {
        return None;
    }

    let (list, list_len) = match list_parsed {
        Some((marker, len)) => (Some(marker), len),
        None => (None, 0),
    };

    Some(LineContainer {
        prefix_len: quote_prefix_len + list_len,
        quote_layers,
        quote_prefix_len,
        prev_quote_prefix_len,
        quote_raw,
        list,
    })
}

fn parse_list_marker(s: &str) -> Option<(ListMarker<'_>, usize)> {
    let indent = leading_indent(s);
    let rest = &s[indent.len()..];
    let bytes = rest.as_bytes();
    if bytes.len() < 2 {
        return None;
    }

    // Bullet or task item: `- `, `* `, `+ `, `- [ ] `, `- [x] `
    if matches!(bytes[0], b'-' | b'*' | b'+') && matches!(bytes[1], b' ' | b'\t') {
        let ch = bytes[0] as char;
        let after_bullet = &rest[2..];
        if after_bullet.starts_with("[ ] ")
            || after_bullet.starts_with("[x] ")
            || after_bullet.starts_with("[X] ")
        {
            return Some((
                ListMarker {
                    indent,
                    kind: ListMarkerKind::Task(ch),
                },
                indent.len() + 2 + 4,
            ));
        }
        return Some((
            ListMarker {
                indent,
                kind: ListMarkerKind::Bullet(ch),
            },
            indent.len() + 2,
        ));
    }

    // Ordered list item: `1. `, `12) ` (CommonMark allows 1..=9 digits)
    let digit_count = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digit_count)
        && digit_count + 1 < bytes.len()
        && matches!(bytes[digit_count], b'.' | b')')
        && matches!(bytes[digit_count + 1], b' ' | b'\t')
    {
        let num = rest[..digit_count].parse::<u64>().ok()?;
        let delim = bytes[digit_count] as char;
        return Some((
            ListMarker {
                indent,
                kind: ListMarkerKind::Ordered(num, delim),
            },
            indent.len() + digit_count + 2,
        ));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_enter(text: &str, caret: usize) -> Result<(String, usize), (String, String)> {
        match resolve_enter(text, caret, caret) {
            EnterAction::EditInPlace {
                replace_range,
                insert,
                new_cursor,
            } => {
                let mut out = text.to_string();
                out.replace_range(replace_range, &insert);
                Ok((out, new_cursor))
            }
            EnterAction::SplitBlock { left, right } => Err((left, right)),
        }
    }

    #[test]
    fn list_enter_continues_and_double_enter_exits() {
        assert_eq!(
            apply_enter("- 第一项", "- 第一项".len()),
            Ok(("- 第一项\n- ".to_string(), "- 第一项\n- ".len()))
        );
        assert_eq!(
            apply_enter("- 第一项\n- ", "- 第一项\n- ".len()),
            Err(("- 第一项".to_string(), String::new()))
        );
        assert_eq!(
            apply_enter("1. 第一步", "1. 第一步".len()),
            Ok(("1. 第一步\n2. ".to_string(), "1. 第一步\n2. ".len()))
        );
        assert_eq!(
            apply_enter("- [x] 完成", "- [x] 完成".len()),
            Ok(("- [x] 完成\n- [ ] ".to_string(), "- [x] 完成\n- [ ] ".len()))
        );
    }

    #[test]
    fn nested_list_empty_enter_outdents_before_exiting() {
        assert_eq!(
            apply_enter("- 父项\n  - ", "- 父项\n  - ".len()),
            Ok(("- 父项\n- ".to_string(), "- 父项\n- ".len()))
        );
        assert_eq!(
            apply_enter("- ", "- ".len()),
            Ok((String::new(), 0))
        );
    }

    #[test]
    fn blockquote_enter_continues_and_double_enter_exits() {
        assert_eq!(
            apply_enter("> 第一句", "> 第一句".len()),
            Ok(("> 第一句\n> ".to_string(), "> 第一句\n> ".len()))
        );
        assert_eq!(
            apply_enter("> 第一句\n> ", "> 第一句\n> ".len()),
            Err(("> 第一句".to_string(), String::new()))
        );
        assert_eq!(
            apply_enter("> - 引用列表", "> - 引用列表".len()),
            Ok(("> - 引用列表\n> - ".to_string(), "> - 引用列表\n> - ".len()))
        );
        assert_eq!(
            apply_enter("> - 引用列表\n> - ", "> - 引用列表\n> - ".len()),
            Ok(("> - 引用列表\n> ".to_string(), "> - 引用列表\n> ".len()))
        );
    }

    #[test]
    fn code_fence_enter_stays_in_block_until_closed() {
        assert_eq!(
            apply_enter("```rust", "```rust".len()),
            Ok(("```rust\n".to_string(), "```rust\n".len()))
        );
        assert_eq!(
            apply_enter("```rust\n    let x = 1;", "```rust\n    let x = 1;".len()),
            Ok((
                "```rust\n    let x = 1;\n    ".to_string(),
                "```rust\n    let x = 1;\n    ".len()
            ))
        );
        assert_eq!(
            apply_enter("```rust\nlet x = 1;\n```", "```rust\nlet x = 1;\n```".len()),
            Err(("```rust\nlet x = 1;\n```".to_string(), String::new()))
        );
        // Inline triple backticks on one line do not open a fenced code block.
        assert_eq!(
            apply_enter("```inline```", "```inline```".len()),
            Err(("```inline```".to_string(), String::new()))
        );
    }

    #[test]
    fn plain_paragraph_and_heading_still_split_blocks() {
        assert_eq!(
            apply_enter("# 标题", "# 标题".len()),
            Err(("# 标题".to_string(), String::new()))
        );
        assert_eq!(
            apply_enter("普通段落", "普通段落".len()),
            Err(("普通段落".to_string(), String::new()))
        );
        assert_eq!(
            apply_enter("前半后半", "前半".len()),
            Err(("前半".to_string(), "后半".to_string()))
        );
    }
}
