use super::Hyperlink;
use crate::model::{InlineSpan, LinkStyle};
use pulldown_cmark::{Event, Tag};
use std::ops::Range;

impl InlineSpan {
    pub(super) fn display_range(&self, source: &str) -> Range<usize> {
        let display = self.display_text.as_ref().unwrap_or(&self.target);
        let at = source[self.byte_start..self.byte_end]
            .rfind(display)
            .unwrap_or(2)
            + self.byte_start;
        at..at + display.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InlineKind {
    Bold,
    Italic,
    Strike,
    Code,
    WikiLink,
    Hashtag,
    MarkdownLink,
}

/// Ranges in the original Markdown. Removing the delimiters preserves the
/// content, including nested formatting or the visible name of a page link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineMarkup {
    pub kind: InlineKind,
    pub source: Range<usize>,
    pub content: Range<usize>,
    pub hyperlink: Option<Box<Hyperlink>>,
}

impl InlineMarkup {
    pub(super) fn markdown(event: &Event<'_>, text: &str, span: &Range<usize>) -> Option<Self> {
        let raw = &text[span.clone()];
        let (kind, width) = match event {
            Event::Start(Tag::Strong) => (InlineKind::Bold, 2),
            Event::Start(Tag::Emphasis) => (InlineKind::Italic, 1),
            Event::Start(Tag::Strikethrough) => (
                InlineKind::Strike,
                if raw.starts_with("~~") { 2 } else { 1 },
            ),
            Event::Code(_) => {
                let ticks = raw.bytes().take_while(|b| *b == b'`').count();
                let inner = raw.get(ticks..raw.len().checked_sub(ticks)?)?;
                let padded =
                    inner.starts_with(' ') && inner.ends_with(' ') && !inner.trim().is_empty();
                (InlineKind::Code, ticks + usize::from(padded))
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) => {
                return Some(Self::markdown_link(
                    span.clone(),
                    text,
                    *link_type,
                    dest_url,
                ));
            }
            Event::Start(Tag::Image { .. }) => (InlineKind::MarkdownLink, 0),
            _ => return None,
        };
        let content = span.start + width..span.end.checked_sub(width)?;
        (!content.is_empty()).then(|| Self {
            kind,
            source: span.clone(),
            content,
            hyperlink: None,
        })
    }

    pub(super) fn reference(link: &InlineSpan, text: &str) -> Self {
        let source = link.byte_start..link.byte_end;
        let (kind, content) = match link.style {
            LinkStyle::WikiLink => (InlineKind::WikiLink, link.display_range(text)),
            LinkStyle::Hashtag => (InlineKind::Hashtag, source.start + 1..source.end),
        };
        Self {
            kind,
            source,
            content,
            hyperlink: None,
        }
    }
}
