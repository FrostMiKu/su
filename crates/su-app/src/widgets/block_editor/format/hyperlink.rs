use super::{Change, Formatting, Part, Status, apply_change};
use crate::models::Document;
use std::ops::Range;
use su_core::parser::{InlineKind, InlineMarkup, MarkdownDocument, markdown_destination};

pub(super) enum Target<'a> {
    New(Range<usize>),
    Existing(&'a InlineMarkup),
}

impl<'a> Target<'a> {
    pub(super) fn from_selection(
        source: &'a str,
        syntax: &'a MarkdownDocument,
        range: Range<usize>,
        parts: &[Part<'_>],
    ) -> Option<Self> {
        let raw = source.get(range.clone())?;
        let text = raw.trim();
        if text.is_empty() {
            return None;
        }
        let start = range.start + raw.len() - raw.trim_start().len();
        let end = start + text.len();
        if let Some(mark) = syntax.markup.iter().find(|mark| {
            mark.kind == InlineKind::MarkdownLink
                && mark.source.start < end
                && start < mark.source.end
        }) {
            return (mark.hyperlink.is_some()
                && start >= mark.source.start
                && end <= mark.source.end)
                .then_some(Self::Existing(mark));
        }
        let [part] = parts else { return None };
        if text.contains('\n') || !part.can_add(InlineKind::MarkdownLink, source) {
            return None;
        }
        Some(Self::New(part.body.clone()))
    }

    pub(super) fn status(&self) -> Status {
        match self {
            Self::New(_) => Status::Available,
            Self::Existing(_) => Status::Active,
        }
    }

    fn change(&self, source: &str, url: Option<&str>) -> Option<Change> {
        let (range, content) = match self {
            Self::Existing(mark) => (mark.source.clone(), mark.content.clone()),
            Self::New(range) => (range.clone(), range.clone()),
        };
        let label = &source[content.clone()];
        let Some(url) = url else {
            return (range != content).then(|| Change {
                result: label.into(),
                selected: range.start..range.start + label.len(),
                range,
            });
        };
        let destination = markdown_destination(url)?;
        if let Self::Existing(mark) = self
            && let Some(dest) = &mark.hyperlink.as_ref()?.destination
        {
            if *dest == content {
                return Some(replace_visible_url(range, content, url, &destination));
            }
            return Some(Change {
                range: dest.clone(),
                result: destination,
                selected: content,
            });
        }
        let start = range.start + 1;
        Some(Change {
            range,
            result: format!("[{label}]({destination})"),
            selected: start..start + label.len(),
        })
    }
}

/// Keep a bare or angle-bracket link when the new target supports that form.
/// Otherwise give it an explicit Markdown label so the result stays clickable.
fn replace_visible_url(
    range: Range<usize>,
    content: Range<usize>,
    url: &str,
    destination: &str,
) -> Change {
    let is_link = |text: &str| {
        MarkdownDocument::parse(text).markup.iter().any(|mark| {
            mark.source == (0..text.len())
                && mark.hyperlink.as_ref().is_some_and(|link| link.url == url)
        })
    };
    let (result, selected) = if range == content && is_link(url) {
        (url.to_owned(), range.start..range.start + url.len())
    } else {
        let angle = format!("<{url}>");
        let start = range.start + 1;
        if is_link(&angle) {
            (angle, start..start + url.len())
        } else {
            let label = url
                .replace('\\', "\\\\")
                .replace('[', "\\[")
                .replace(']', "\\]");
            (
                format!("[{label}]({destination})"),
                start..start + label.len(),
            )
        }
    };
    Change {
        range,
        result,
        selected,
    }
}

/// Existing URL and whether removing Markdown will leave a distinct label.
pub fn selected_hyperlink(doc: &Document) -> Option<(String, bool)> {
    doc.buffer.read_str(|source| {
        let selected = Formatting::new(source, &doc.syntax, doc.selection.range());
        match selected.link? {
            Target::New(_) => Some((String::new(), false)),
            Target::Existing(mark) => Some((
                mark.hyperlink.as_ref()?.url.clone(),
                source[mark.source.clone()].starts_with('['),
            )),
        }
    })
}

pub fn edit_hyperlink(doc: &mut Document, url: Option<&str>) -> bool {
    if doc.selection.is_empty() || doc.preedit.is_some() || doc.drag_line.is_some() {
        return false;
    }
    let change = doc.buffer.read_str(|source| {
        Formatting::new(source, &doc.syntax, doc.selection.range())
            .link?
            .change(source, url)
    });
    let Some(change) = change else { return false };
    apply_change(doc, change);
    true
}
