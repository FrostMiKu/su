use super::{PageEditor, page_for};
use crate::models::Document;
use crate::theme::tokens;
use crate::widgets::lucide::{Lucide, LucideIcon};
use mirui::prelude::*;
use mirui::ui::Parent;
use mirui::ui::clipboard::{
    ClipboardData, ClipboardError, ClipboardFinished, ClipboardOutcome, CopySelection,
    InspectSelection, SelectionState,
};
use mirui::ui::widgets::ButtonSize;
use mirui::ui::widgets::{EditorCursor, TextEditKind};
use su_core::parser::{BLOCK_BREAK, LineMarker};

const INDENT: &str = "  ";

/// Start a paragraph after the entire fence, keeping any following prose separate.
pub fn exit(doc: &mut Document) -> bool {
    if doc.appending {
        return false;
    }
    let Some(fence) = doc.syntax.fenced_code(doc.line()) else {
        return false;
    };
    let last = &doc.syntax.lines[fence.lines.end - 1];
    let at = last.source.end;
    let mut insert = doc.paragraph_after_fence(fence);
    let caret = at + insert.len();
    // Reuse an existing empty paragraph. A single newline before existing
    // text needs an extra newline to keep it separate from the new paragraph.
    let gap = doc
        .buffer
        .read_str(|text| text[at..].bytes().take_while(|&b| b == b'\n').count());
    let rest = at + gap < doc.buffer.len();
    if rest && gap == 1 {
        insert.push('\n');
    }
    let reuse = if rest {
        gap.saturating_sub(BLOCK_BREAK.len())
    } else {
        gap
    }
    .min(BLOCK_BREAK.len());
    if reuse == insert.len() {
        doc.select(EditorCursor::caret(caret));
    } else {
        doc.edit(at..at + reuse, &insert, caret);
    }
    true
}

pub fn enter(doc: &mut Document, soft: bool) -> bool {
    let i = doc.line();
    let Some(fence) = doc.syntax.fenced_code(i) else {
        return false;
    };
    let range = doc.selection.range();
    let first = &doc.syntax.lines[fence.lines.start];
    let last = &doc.syntax.lines[fence.lines.end - 1];
    if range.start < first.source.start || range.end > last.source.end {
        return false;
    }
    let line = &doc.syntax.lines[i];
    let end_of_line = range.is_empty() && range.start == line.source.end;
    match line.marker {
        Some(LineMarker::FenceStart) if end_of_line => {
            let prefix = doc.code_prefix(fence);
            let caret = range.start + 1 + prefix.len();
            let mut insert = format!("\n{prefix}");
            if doc.syntax.closing_fence(fence).is_none() {
                insert.push('\n');
                insert.push_str(&prefix);
                doc.buffer
                    .read_str(|text| insert.push_str(&text[fence.delimiter.clone()]));
            }
            doc.edit(range, &insert, caret);
        }
        Some(LineMarker::FenceEnd) if end_of_line && !soft => return exit(doc),
        Some(LineMarker::FenceStart | LineMarker::FenceEnd) => {
            doc.insert("\n", TextEditKind::Other)
        }
        _ => {
            let prefix = doc.buffer.read_str(|text| {
                let start = text[..range.start].rfind('\n').map_or(0, |at| at + 1);
                let before = &text[start..range.start];
                let quote = if line.quote > 0 {
                    super::markdown_edit::parse_line_container(before)
                        .map_or(0, |c| c.quote_raw.len())
                } else {
                    0
                };
                let indent =
                    &before[..before.len() - before[quote..].trim_start_matches([' ', '\t']).len()];
                format!("\n{indent}")
            });
            doc.insert(&prefix, TextEditKind::Other);
        }
    }
    true
}

/// Typing the closing marker on the last code line consumes the paired one.
pub fn complete_marker(doc: &mut Document, text: &str) -> bool {
    if doc.appending || !doc.selection.is_empty() || !text.starts_with(['`', '~']) {
        return false;
    }
    let i = doc.line();
    let Some(fence) = doc.syntax.fenced_code(i) else {
        return false;
    };
    let line = &doc.syntax.lines[i];
    let at = doc.selection.cursor;
    if i == fence.lines.start
        || doc.syntax.closing_fence(fence) != Some(i + 1)
        || at != line.source.end
    {
        return false;
    }
    let close = &doc.syntax.lines[i + 1].source;
    let matches = doc.buffer.read_str(|source| {
        let prefix = source[line.source.clone()].trim_start_matches(' ');
        line.source.len() - prefix.len() <= 3
            && source[close.clone()].trim().strip_prefix(prefix) == Some(text)
    });
    if matches {
        doc.edit(at..close.end, text, at + text.len());
    }
    matches
}

pub fn tab(doc: &mut Document, shift: bool) -> bool {
    let i = doc.line();
    let line = &doc.syntax.lines[i];
    if !line.code || line.marker.is_some() {
        return false;
    }
    let range = doc.selection.range();
    let first = doc.buffer.read(|s| s.byte_to_line(range.start));
    let last = doc.buffer.read(|s| s.byte_to_line(range.end));
    if !shift && first == last {
        doc.insert(INDENT, TextEditKind::Other);
        return true;
    }
    let last = if last > first && range.end == doc.syntax.lines[last].source.start {
        last - 1
    } else {
        last
    };
    let lines = &doc.syntax.lines[first..=last];
    if lines.iter().any(|l| !l.code || l.marker.is_some()) {
        return false;
    }
    let span = lines[0].source.start..lines.last().unwrap().source.end;
    let mut next = doc.selection;
    let replacement = doc.buffer.read_str(|text| {
        let mut result = String::new();
        for (idx, row) in lines.iter().enumerate() {
            if idx > 0 {
                result.push('\n');
            }
            let source = &text[row.source.clone()];
            let at = span.start + result.len();
            let remove = if !shift {
                0
            } else if source.starts_with(INDENT) {
                INDENT.len()
            } else {
                usize::from(source.starts_with([' ', '\t']))
            };
            if !shift {
                result.push_str(INDENT);
            }
            result.push_str(&source[remove..]);
            for pos in [&mut next.anchor, &mut next.cursor] {
                if *pos >= at {
                    *pos = if shift {
                        pos.saturating_sub(remove).max(at)
                    } else {
                        *pos + INDENT.len()
                    };
                }
            }
        }
        result
    });
    doc.replace(span, &replacement, next, TextEditKind::Other);
    true
}

pub const COPY_SIZE: i32 = 24;

#[event]
fn inspect_code(
    node: entity!(),
    _ev: event!(InspectSelection),
    index: usize,
    parents: query!(Parent),
    editors: query!(PageEditor),
) -> Result<SelectionState, ClipboardError> {
    let (_, editor) = page_for(node, |n| parents.get(n), |n| editors.get(n))
        .ok_or(ClipboardError::Unavailable)?;
    let doc = editor.session.borrow();
    let fence = doc
        .syntax
        .fenced_code(index)
        .ok_or(ClipboardError::Unavailable)?;
    let body = doc.syntax.code_body(fence);
    let has_code = body.len() > 1 || body.first().is_some_and(|line| !line.text.spans.is_empty());
    Ok(SelectionState::new(has_code, (index, doc.generation)))
}

#[event]
fn copy_code(
    node: entity!(),
    _ev: event!(CopySelection),
    index: usize,
    parents: query!(Parent),
    editors: query!(PageEditor),
) -> Result<ClipboardData, ClipboardError> {
    let (_, editor) = page_for(node, |n| parents.get(n), |n| editors.get(n))
        .ok_or(ClipboardError::Unavailable)?;
    let doc = editor.session.borrow();
    let fence = doc
        .syntax
        .fenced_code(index)
        .ok_or(ClipboardError::Unavailable)?;
    ClipboardData::text(&doc.syntax.code_content(fence))
}

#[compose]
pub fn code_copy_button(index: usize, top: i32, left: i32) -> Entity {
    let copied = Signal::new(false);
    let checked = copied.clone();
    let reset = copied.clone();
    ui! {
        Button (
            position: Position::Absolute,
            top: top, left: left, frame: COPY_SIZE,
            border_radius: 5,
            justify: JustifyContent::Center,
            align: AlignItems::Center,
            size: ButtonSize::Custom,
            normal_color: tokens::CODE_BG,
            pressed_color: tokens::NAV_ACTIVE
        ) [PointerFocus::Preserve] {
            if ${ checked.get() } {
                View (frame: 15) [LucideIcon::new(Lucide::Check, ColorToken::Success)]
            } else {
                View (frame: 15) [LucideIcon::new(Lucide::Clipboard, ColorToken::OnSurfaceVariant)]
            }
        } on Tap(|node: entity!(), commands: commands!()| {
            commands.clipboard().copy(node);
        })
        on InspectSelection(inspect_code::callback(index))
        on CopySelection(copy_code::callback(index))
        on ClipboardFinished(|event: event!(ClipboardFinished)| {
            copied.set(event.result == Ok(ClipboardOutcome::Copied));
        })
        on HoverChanged(|ev: event!(HoverChanged)| {
            if !ev.hovered { reset.set(false); }
        })
    }
}
