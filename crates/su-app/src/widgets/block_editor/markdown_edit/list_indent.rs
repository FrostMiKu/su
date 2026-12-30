use super::{
    EnterAction, LineContainer, ListMarkerKind, TabEdit, insert_newline_in_place,
    parse_line_container,
};

#[derive(Clone, Debug)]
struct ListItemDraft {
    line_start: usize,
    line_end: usize,
    quote_raw: String,
    indent_cols: usize,
    old_prefix_len: usize,
    kind: ListMarkerKind,
    body: String,
}

impl ListItemDraft {
    fn render_prefix(&self) -> String {
        let mut out = String::with_capacity(self.quote_raw.len() + self.indent_cols + 8);
        out.push_str(&self.quote_raw);
        for _ in 0..self.indent_cols {
            out.push(' ');
        }
        match self.kind {
            ListMarkerKind::Bullet(ch) => {
                out.push(ch);
                out.push(' ');
            }
            ListMarkerKind::Task(ch, state) => {
                out.push(ch);
                out.push_str(" [");
                out.push(state);
                out.push_str("] ");
            }
            ListMarkerKind::Ordered(num, delim) => {
                out.push_str(&num.to_string());
                out.push(delim);
                out.push(' ');
            }
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LevelListKind {
    Unordered,
    Ordered { next_num: u64, delim: char },
}

struct LevelState {
    orig_indent: usize,
    emit_indent: usize,
    child_col: usize,
    list_kind: LevelListKind,
}

fn indent_columns(indent: &str) -> usize {
    indent
        .bytes()
        .map(|b| if b == b'\t' { 4 } else { 1 })
        .sum()
}

/// Extract the contiguous block of list lines (sharing `quote_raw`) surrounding `target_line_start`.
fn collect_contiguous_list(
    text: &str,
    target_line_start: usize,
) -> Option<(Vec<ListItemDraft>, usize)> {
    let mut lines: Vec<(usize, usize, &str)> = Vec::new();
    let mut pos = 0usize;
    for part in text.split('\n') {
        let end = pos + part.len();
        lines.push((pos, end, part));
        pos = end + 1;
    }

    let target_idx = lines.iter().position(|(s, _, _)| *s == target_line_start)?;
    let target_container = parse_line_container(lines[target_idx].2)?;
    target_container.list.as_ref()?;
    let target_quote = target_container.quote_raw;

    let parse_draft = |idx: usize| -> Option<ListItemDraft> {
        let (ls, le, raw) = lines[idx];
        let c = parse_line_container(raw)?;
        let list = c.list?;
        if c.quote_raw != target_quote {
            return None;
        }
        Some(ListItemDraft {
            line_start: ls,
            line_end: le,
            quote_raw: c.quote_raw.to_string(),
            indent_cols: indent_columns(list.indent),
            old_prefix_len: c.prefix_len,
            kind: list.kind,
            body: raw[c.prefix_len..].to_string(),
        })
    };

    let mut first = target_idx;
    while first > 0 && parse_draft(first - 1).is_some() {
        first -= 1;
    }
    let mut last = target_idx;
    while last + 1 < lines.len() && parse_draft(last + 1).is_some() {
        last += 1;
    }

    let mut items = Vec::with_capacity(last - first + 1);
    for idx in first..=last {
        items.push(parse_draft(idx)?);
    }
    Some((items, target_idx - first))
}

/// Normalize nested indents to valid CommonMark child columns and renumber ordered lists per level.
fn normalize_and_renumber(items: &mut [ListItemDraft]) {
    let mut stack: Vec<LevelState> = Vec::new();

    for item in items.iter_mut() {
        while let Some(top) = stack.last() {
            if item.indent_cols < top.orig_indent {
                stack.pop();
            } else {
                break;
            }
        }

        if stack.is_empty() {
            let orig = item.indent_cols;
            let emit = orig;
            let list_kind = match item.kind {
                ListMarkerKind::Ordered(num, delim) => LevelListKind::Ordered {
                    next_num: num.saturating_add(1),
                    delim,
                },
                ListMarkerKind::Bullet(_) | ListMarkerKind::Task(_, _) => LevelListKind::Unordered,
            };
            let child_col = emit + item.kind.marker_col_width();
            stack.push(LevelState {
                orig_indent: orig,
                emit_indent: emit,
                child_col,
                list_kind,
            });
            continue;
        }

        let top_orig = stack.last().unwrap().orig_indent;
        if item.indent_cols == top_orig {
            let is_nested = stack.len() > 1;
            let top = stack.last_mut().unwrap();
            item.indent_cols = top.emit_indent;
            match (top.list_kind, &mut item.kind) {
                (
                    LevelListKind::Ordered { next_num, delim },
                    ListMarkerKind::Ordered(num, d),
                ) if delim == *d => {
                    *num = next_num;
                    top.list_kind = LevelListKind::Ordered {
                        next_num: next_num.saturating_add(1),
                        delim,
                    };
                }
                (_, ListMarkerKind::Ordered(num, d)) => {
                    let start_num = if is_nested { 1 } else { *num };
                    *num = start_num;
                    top.list_kind = LevelListKind::Ordered {
                        next_num: start_num.saturating_add(1),
                        delim: *d,
                    };
                }
                (_, ListMarkerKind::Bullet(_) | ListMarkerKind::Task(_, _)) => {
                    top.list_kind = LevelListKind::Unordered;
                }
            }
            top.child_col = top.emit_indent + item.kind.marker_col_width();
        } else {
            let orig = item.indent_cols;
            let emit = stack.last().unwrap().child_col;
            item.indent_cols = emit;
            let list_kind = match &mut item.kind {
                ListMarkerKind::Ordered(num, d) => {
                    *num = 1;
                    LevelListKind::Ordered {
                        next_num: 2,
                        delim: *d,
                    }
                }
                ListMarkerKind::Bullet(_) | ListMarkerKind::Task(_, _) => LevelListKind::Unordered,
            };
            let child_col = emit + item.kind.marker_col_width();
            stack.push(LevelState {
                orig_indent: orig,
                emit_indent: emit,
                child_col,
                list_kind,
            });
        }
    }
}

fn build_list_tab_edit(items: &[ListItemDraft], rel_idx: usize, old_col_in_line: usize) -> TabEdit {
    let block_start = items[0].line_start;
    let block_end = items.last().unwrap().line_end;
    let mut rendered = String::new();
    let mut new_cursor = block_start;

    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            rendered.push('\n');
        }
        let line_offset = block_start + rendered.len();
        let new_prefix = item.render_prefix();
        if i == rel_idx {
            new_cursor = if old_col_in_line >= item.old_prefix_len {
                line_offset + new_prefix.len() + (old_col_in_line - item.old_prefix_len)
            } else {
                line_offset + new_prefix.len()
            };
        }
        rendered.push_str(&new_prefix);
        rendered.push_str(&item.body);
    }

    TabEdit {
        replace_range: block_start..block_end,
        insert: rendered,
        new_cursor,
    }
}

pub(super) fn indent_list_in_text(
    text: &str,
    line_start: usize,
    sel_end: usize,
) -> Option<TabEdit> {
    let (mut items, rel_idx) = collect_contiguous_list(text, line_start)?;
    let old_indent = items[rel_idx].indent_cols;
    let old_col = sel_end.saturating_sub(items[rel_idx].line_start);

    // Find the parent item this line can nest under (preceding sibling at same level,
    // or shallow ancestor if this line's indent was still short of CommonMark's child column).
    let mut target_indent: Option<usize> = None;
    for i in (0..rel_idx).rev() {
        let prev_indent = items[i].indent_cols;
        let prev_child_col = prev_indent + items[i].kind.marker_col_width();
        if prev_indent == old_indent {
            target_indent = Some(prev_child_col);
            break;
        }
        if prev_indent < old_indent {
            if old_indent < prev_child_col {
                target_indent = Some(prev_child_col);
            }
            break;
        }
    }

    let Some(new_indent) = target_indent else {
        return Some(TabEdit {
            replace_range: sel_end..sel_end,
            insert: String::new(),
            new_cursor: sel_end,
        });
    };

    let delta = new_indent.saturating_sub(old_indent);
    items[rel_idx].indent_cols = new_indent;
    for child in &mut items[rel_idx + 1..] {
        if child.indent_cols > old_indent {
            child.indent_cols += delta;
        } else {
            break;
        }
    }

    normalize_and_renumber(&mut items);
    Some(build_list_tab_edit(&items, rel_idx, old_col))
}

pub(super) fn outdent_list_in_text(
    text: &str,
    line_start: usize,
    sel_end: usize,
) -> Option<TabEdit> {
    let (mut items, rel_idx) = collect_contiguous_list(text, line_start)?;
    let old_indent = items[rel_idx].indent_cols;
    let old_col = sel_end.saturating_sub(items[rel_idx].line_start);

    if old_indent == 0 {
        return Some(TabEdit {
            replace_range: sel_end..sel_end,
            insert: String::new(),
            new_cursor: sel_end,
        });
    }

    let new_indent = items[..rel_idx]
        .iter()
        .rev()
        .find(|item| item.indent_cols < old_indent)
        .map_or(0, |ancestor| ancestor.indent_cols);

    let delta = old_indent.saturating_sub(new_indent);
    items[rel_idx].indent_cols = new_indent;
    for child in &mut items[rel_idx + 1..] {
        if child.indent_cols > old_indent {
            child.indent_cols = child.indent_cols.saturating_sub(delta);
        } else {
            break;
        }
    }

    normalize_and_renumber(&mut items);
    Some(build_list_tab_edit(&items, rel_idx, old_col))
}

pub(super) fn continue_list_item(
    text: &str,
    line_start: usize,
    sel_start: usize,
    sel_end: usize,
    container: &LineContainer<'_>,
) -> EnterAction {
    let continuation = container.continuation_prefix();
    let Some((mut items, rel_idx)) = collect_contiguous_list(text, line_start) else {
        return insert_newline_in_place(sel_start, sel_end, &continuation);
    };

    let block_start = items[0].line_start;
    let block_end = items.last().unwrap().line_end;
    let current = &items[rel_idx];
    if sel_end > current.line_end {
        return insert_newline_in_place(sel_start, sel_end, &continuation);
    }

    let split_in_body = sel_start.saturating_sub(current.line_start + current.old_prefix_len);
    let tail_start = sel_end.saturating_sub(current.line_start + current.old_prefix_len);
    let body_len = current.body.len();
    let left_body = current.body[..split_in_body.min(body_len)].to_string();
    let right_body = current.body[tail_start.min(body_len)..].to_string();
    let quote_raw = current.quote_raw.clone();
    let indent_cols = current.indent_cols;
    let next_kind = match current.kind {
        ListMarkerKind::Bullet(ch) => ListMarkerKind::Bullet(ch),
        ListMarkerKind::Task(ch, _) => ListMarkerKind::Task(ch, ' '),
        ListMarkerKind::Ordered(num, delim) => ListMarkerKind::Ordered(num.saturating_add(1), delim),
    };

    items[rel_idx].body = left_body;
    items.insert(
        rel_idx + 1,
        ListItemDraft {
            line_start: 0,
            line_end: 0,
            quote_raw,
            indent_cols,
            old_prefix_len: 0,
            kind: next_kind,
            body: right_body,
        },
    );

    normalize_and_renumber(&mut items);

    let mut rendered = String::new();
    let mut new_cursor = block_start;
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            rendered.push('\n');
        }
        let line_offset = block_start + rendered.len();
        let prefix = item.render_prefix();
        if i == rel_idx + 1 {
            new_cursor = line_offset + prefix.len();
        }
        rendered.push_str(&prefix);
        rendered.push_str(&item.body);
    }

    EnterAction::EditInPlace {
        replace_range: block_start..block_end,
        insert: rendered,
        new_cursor,
    }
}
