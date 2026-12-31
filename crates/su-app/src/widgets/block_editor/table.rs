use crate::models::Document;
use mirui::ui::widgets::EditorCursor;
use su_core::parser::{BLOCK_BREAK, LineMarker, MarkdownLine};

/// The header separator is part of the same table, but has no editable cells.
fn adjacent(lines: &[MarkdownLine], row: usize, back: bool) -> Option<usize> {
    let delta = if back { -1 } else { 1 };
    let mut i = row.checked_add_signed(delta)?;
    if lines.get(i)?.marker == Some(LineMarker::TableDivider) {
        i = i.checked_add_signed(delta)?;
    }
    (!lines.get(i)?.cells.is_empty()).then_some(i)
}

fn append_row(doc: &mut Document, index: usize) {
    let lines = &doc.syntax.lines;
    let line = &lines[index];
    let last = if line.table_header { index + 1 } else { index };
    let end = lines[last].source.end;
    let row = format!("\n|{}", "  |".repeat(line.cells.len()));
    doc.edit(end..end, &row, end + 3);
}

pub fn tab(doc: &mut Document, back: bool) -> bool {
    let lines = &doc.syntax.lines;
    let i = doc.line();
    let cells = &lines[i].cells;
    if lines[i].quote > 0 || lines[i].indent > 0 || cells.is_empty() || !doc.selection.is_empty() {
        return false;
    }
    let current = cells
        .partition_point(|cell| cell.start <= doc.selection.cursor)
        .saturating_sub(1);
    let next = if back {
        current.checked_sub(1)
    } else {
        Some(current + 1)
    };
    let target = next.and_then(|j| cells.get(j)).or_else(|| {
        let other = &lines[adjacent(lines, i, back)?].cells;
        if back { other.last() } else { other.first() }
    });
    if let Some(cell) = target {
        doc.select(EditorCursor::caret(cell.start));
    } else if !back {
        append_row(doc, i);
    }
    true
}

pub fn enter(doc: &mut Document) -> bool {
    let lines = &doc.syntax.lines;
    let i = doc.line();
    let row = &lines[i];
    if row.cells.is_empty() || !doc.selection.is_empty() || row.quote > 0 || row.indent > 0 {
        return false;
    }
    let empty = row.cells.iter().all(|cell| cell.spans.is_empty());
    if !row.table_header && empty && adjacent(lines, i, false).is_none() {
        let end = lines[i - 1].source.end;
        doc.edit(end..row.source.end, BLOCK_BREAK, end + BLOCK_BREAK.len());
    } else if row.source.end == doc.selection.cursor {
        append_row(doc, i);
    } else {
        return false;
    }
    true
}
