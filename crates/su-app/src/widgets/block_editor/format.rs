//! Format source ranges while keeping the visible text selected. Each line
//! or table cell contributes its own range, so block markers stay intact.
use crate::models::{Document, format_completion};
use crate::widgets::lucide::Lucide;
use mirui::prelude::PhysicalKey;
use mirui::ui::widgets::{EditorCursor, TextEditKind};
use std::ops::Range;
use su_core::model::SuggestMode;
use su_core::parser::{
    InlineKind, InlineMarkup, MarkdownDocument, RenderedText, is_valid_hashtag_left_boundary,
    is_valid_hashtag_name, is_valid_tag_char, is_valid_wikilink_target,
};

use InlineKind::*;

mod hyperlink;
pub use hyperlink::{edit_hyperlink, selected_hyperlink};

#[derive(Clone, Copy)]
pub struct Tool {
    pub kind: InlineKind,
    pub label: &'static str,
    pub icon: Lucide,
    pub shortcut: Option<(PhysicalKey, bool, &'static str)>,
}

macro_rules! shortcut {
    ($key:ident, $shift:literal, $keys:literal) => {
        Some((
            PhysicalKey::$key,
            $shift,
            if cfg!(target_os = "macos") {
                concat!("Cmd+", $keys)
            } else {
                concat!("Ctrl+", $keys)
            },
        ))
    };
}

pub const TOOLS: &[Tool] = &[
    Tool {
        kind: Bold,
        label: "加粗",
        icon: Lucide::Bold,
        shortcut: shortcut!(KeyB, false, "B"),
    },
    Tool {
        kind: Italic,
        label: "斜体",
        icon: Lucide::Italic,
        shortcut: shortcut!(KeyI, false, "I"),
    },
    Tool {
        kind: Strike,
        label: "删除线",
        icon: Lucide::Strikethrough,
        shortcut: shortcut!(KeyX, true, "Shift+X"),
    },
    Tool {
        kind: Code,
        label: "行内代码",
        icon: Lucide::Code,
        shortcut: shortcut!(KeyE, false, "E"),
    },
    Tool {
        kind: MarkdownLink,
        label: "超链接",
        icon: Lucide::Link,
        shortcut: None,
    },
    Tool {
        kind: WikiLink,
        label: "页面双链",
        icon: Lucide::Brackets,
        shortcut: None,
    },
    Tool {
        kind: Hashtag,
        label: "标签",
        icon: Lucide::Hash,
        shortcut: None,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Active,
    Available,
    Disabled,
}

struct Part<'a> {
    body: Range<usize>,
    outer: Range<usize>,
    wraps: Vec<&'a InlineMarkup>,
    inside: Vec<&'a InlineMarkup>,
    rich: bool,
}

impl<'a> Part<'a> {
    fn selected(
        text: &str,
        rendered: &RenderedText,
        range: &Range<usize>,
        marks: &'a [InlineMarkup],
    ) -> Option<Self> {
        let mut positions = rendered.positions.iter().filter(|p| {
            p.start < range.end && range.start < p.end && !text[p.start..p.end].trim().is_empty()
        });
        let first = positions.next()?;
        let mut body = first.start..positions.next_back().unwrap_or(first).end;
        let mut outer = body.clone();
        let mut wraps = vec![];
        let mut inside = vec![];
        let mut rich = false;

        // Expand a fully selected construct, innermost first. A partial
        // selection must never move delimiters across another construct.
        for mark in marks.iter().rev() {
            let span = &mark.source;
            if span.end <= body.start || body.end <= span.start {
                continue;
            }
            let content = &mark.content;
            if mark.kind == MarkdownLink {
                return None;
            }
            if mark.kind == Hashtag && body.start == span.start && body.end == span.end {
                body = content.clone();
            }
            if content.start >= outer.start && content.end <= outer.end {
                if content.start <= body.start && body.end <= content.end {
                    wraps.push(mark);
                } else {
                    rich = true;
                }
                outer.start = outer.start.min(span.start);
                outer.end = outer.end.max(span.end);
            } else if content.start <= body.start && body.end <= content.end {
                if matches!(mark.kind, Code | WikiLink | Hashtag) {
                    return None;
                }
                inside.push(mark);
            } else {
                return None;
            }
        }
        Some(Self {
            body,
            outer,
            wraps,
            inside,
            rich,
        })
    }

    fn wrapper(&self, kind: InlineKind) -> Option<&InlineMarkup> {
        self.wraps.iter().copied().find(|mark| mark.kind == kind)
    }

    fn can_add(&self, kind: InlineKind, source: &str) -> bool {
        if self.inside.iter().any(|m| m.kind == kind) {
            return false;
        }
        let value = &source[self.body.clone()];
        match kind {
            Bold | Italic | Strike => true,
            Code | WikiLink | Hashtag | MarkdownLink
                if self.rich
                    || self
                        .wraps
                        .iter()
                        .any(|m| matches!(m.kind, Code | WikiLink | Hashtag)) =>
            {
                false
            }
            Code => true,
            WikiLink => is_valid_wikilink_target(value),
            Hashtag => {
                is_valid_hashtag_name(value)
                    && is_valid_hashtag_left_boundary(source, self.body.start)
                    && !source[self.body.end..].starts_with(is_valid_tag_char)
            }
            MarkdownLink => {
                !value.contains(['[', ']', '\n', '\r'])
                    && !value.ends_with('\\')
                    && !source[..self.body.start].ends_with(['!', '\\'])
            }
        }
    }
}

pub struct Formatting<'a> {
    source: &'a str,
    parts: Vec<Part<'a>>,
    link: Option<hyperlink::Target<'a>>,
}

impl<'a> Formatting<'a> {
    pub fn new(source: &'a str, syntax: &'a MarkdownDocument, range: Range<usize>) -> Self {
        let mut parts = vec![];
        let start = syntax
            .lines
            .partition_point(|l| l.source.end <= range.start);
        let mut marks = syntax.markup.as_slice();
        for line in syntax.lines[start..]
            .iter()
            .take_while(|l| l.source.start < range.end)
        {
            if line.code {
                continue;
            }
            while marks
                .first()
                .is_some_and(|m| m.source.end <= line.source.start)
            {
                marks = &marks[1..];
            }
            let end = marks.partition_point(|m| m.source.start < line.source.end);
            let cells = if line.cells.is_empty() {
                std::slice::from_ref(&line.text)
            } else {
                line.cells.as_slice()
            };
            for cell in cells {
                if let Some(part) = Part::selected(source, cell, &range, &marks[..end]) {
                    parts.push(part);
                }
            }
        }
        let link = hyperlink::Target::from_selection(source, syntax, range, &parts);
        Self {
            source,
            parts,
            link,
        }
    }

    pub fn status(&self, kind: InlineKind) -> Status {
        if kind == MarkdownLink {
            return self
                .link
                .as_ref()
                .map_or(Status::Disabled, |target| target.status());
        }
        if self.parts.is_empty() || (matches!(kind, WikiLink | Hashtag) && self.parts.len() != 1) {
            return Status::Disabled;
        }
        if self.partial(kind).is_some()
            || self.parts.iter().all(|part| part.wrapper(kind).is_some())
        {
            Status::Active
        } else if self
            .parts
            .iter()
            .all(|part| part.wrapper(kind).is_some() || part.can_add(kind, self.source))
        {
            Status::Available
        } else {
            Status::Disabled
        }
    }

    /// A selection inside one style run can turn off just that portion.
    /// Keep its neighbours styled and leave spaces outside the delimiters.
    fn partial(&self, kind: InlineKind) -> Option<(&Part<'a>, &InlineMarkup)> {
        let [part] = self.parts.as_slice() else {
            return None;
        };
        let mark = part.inside.first()?;
        (mark.kind == kind && !self.source[mark.content.clone()].contains('\n'))
            .then_some((part, mark))
    }

    fn remove_partial(&self, part: &Part<'_>, mark: &InlineMarkup) -> Option<Change> {
        let left = &self.source[mark.content.start..part.outer.start];
        let right = &self.source[part.outer.end..mark.content.end];
        let styled = |value: &str| -> Option<String> {
            if value.is_empty() {
                Some(String::new())
            } else {
                Some(wrap(mark.kind, value)?.0)
            }
        };
        let mut result = styled(left.trim_end())?;
        result.push_str(&left[left.trim_end().len()..]);
        let start = mark.source.start + result.len() + part.body.start - part.outer.start;
        result.push_str(&self.source[part.outer.clone()]);
        result.push_str(&right[..right.len() - right.trim_start().len()]);
        result.push_str(&styled(right.trim_start())?);
        Some(Change {
            range: mark.source.clone(),
            result,
            selected: start..start + part.body.len(),
        })
    }

    fn toggle(&self, kind: InlineKind) -> Option<Change> {
        if let Some((part, mark)) = self.partial(kind) {
            return self.remove_partial(part, mark);
        }
        let status = self.status(kind);
        if status == Status::Disabled {
            return None;
        }
        let start = self.parts.first()?.outer.start;
        let mut end = start;
        let mut result = String::new();
        let mut selected = None;
        for part in &self.parts {
            result.push_str(&self.source[end..part.outer.start]);
            let base = start + result.len();
            let mut offset = part.body.start - part.outer.start;
            if status == Status::Active {
                let mark = part.wrapper(kind)?;
                result.push_str(&self.source[part.outer.start..mark.source.start]);
                result.push_str(&self.source[mark.content.clone()]);
                result.push_str(&self.source[mark.source.end..part.outer.end]);
                offset -= mark.content.start - mark.source.start;
            } else if part.wrapper(kind).is_some() {
                result.push_str(&self.source[part.outer.clone()]);
            } else {
                // Link targets and code keep styling on the outside.
                let target = if matches!(kind, Code | WikiLink | Hashtag) {
                    &part.body
                } else {
                    &part.outer
                };
                let (wrapped, prefix) = wrap(kind, &self.source[target.clone()])?;
                result.push_str(&self.source[part.outer.start..target.start]);
                result.push_str(&wrapped);
                result.push_str(&self.source[target.end..part.outer.end]);
                offset += prefix;
            }
            selected.get_or_insert(base + offset..base + offset).end =
                base + offset + part.body.len();
            end = part.outer.end;
        }
        Some(Change {
            range: start..end,
            result,
            selected: selected?,
        })
    }
}

struct Change {
    range: Range<usize>,
    result: String,
    selected: Range<usize>,
}

fn wrap(kind: InlineKind, value: &str) -> Option<(String, usize)> {
    let delimiter = match kind {
        Bold => "**",
        Italic => "*",
        Strike => "~~",
        Code => {
            // CommonMark uses a longer fence for embedded runs of backticks.
            let longest = value.split(|ch| ch != '`').map(str::len).max().unwrap_or(0);
            let fence = "`".repeat(longest + 1);
            let pad = if value.starts_with('`') || value.ends_with('`') {
                " "
            } else {
                ""
            };
            return Some((
                format!("{fence}{pad}{value}{pad}{fence}"),
                fence.len() + pad.len(),
            ));
        }
        WikiLink | Hashtag => {
            let mode = if kind == WikiLink {
                SuggestMode::WikiLink
            } else {
                SuggestMode::Hashtag
            };
            let wrapped = format_completion(mode, value);
            let prefix = crate::models::completion_marker(mode).len();
            return Some((wrapped.trim_end().to_owned(), prefix));
        }
        MarkdownLink => return None,
    };
    Some((format!("{delimiter}{value}{delimiter}"), delimiter.len()))
}

pub fn apply(doc: &mut Document, kind: InlineKind) -> bool {
    let selection = doc.selection;
    if selection.is_empty() || doc.preedit.is_some() || doc.drag_line.is_some() {
        return false;
    }
    let change = doc
        .buffer
        .read_str(|text| Formatting::new(text, &doc.syntax, selection.range()).toggle(kind));
    let Some(change) = change else { return false };
    apply_change(doc, change);
    true
}

fn apply_change(doc: &mut Document, change: Change) {
    let selection = doc.selection;
    let range = change.selected;
    let next = if selection.cursor < selection.anchor {
        EditorCursor::new(range.end, range.start)
    } else {
        EditorCursor::new(range.start, range.end)
    };
    doc.replace(change.range, &change.result, next, TextEditKind::Other);
    doc.suggestion_pending = false;
}
