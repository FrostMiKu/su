use crate::models::{Document, DocumentKey};
use std::ops::Range;

const SLASHES: [char; 2] = ['/', '／'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Empty,
    Paragraph,
    Inline,
}

/// The position relative to the end of the commit also works on the virtual
/// continuation row, where inserting text first materializes a paragraph break.
pub struct SlashInput {
    bytes_to_caret: usize,
    inline_only: bool,
}

impl SlashInput {
    pub fn from_commit(doc: &Document, text: &str) -> Option<Self> {
        let index = text.rfind(SLASHES)?;
        if !doc.selection.is_empty() || (!doc.appending && doc.syntax.lines[doc.line()].code) {
            return None;
        }
        Some(Self {
            bytes_to_caret: text.len() - index,
            inline_only: index == 0 && SlashQuery::in_container(doc),
        })
    }

    pub fn query(self, doc: &Document) -> Option<SlashQuery> {
        let start = doc.selection.cursor.checked_sub(self.bytes_to_caret)?;
        SlashQuery::detect(doc, start, self.inline_only)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashQuery {
    key: DocumentKey,
    revision: u64,
    pub range: Range<usize>,
    pub text: String,
    pub scope: Scope,
}

impl SlashQuery {
    /// Only a committed slash can start a query. Later edits may refine it,
    /// including backspacing from an unmatched query to a matching one.
    fn detect(doc: &Document, start: usize, inline_only: bool) -> Option<Self> {
        let end = doc.selection.cursor;
        let line = &doc.syntax.lines[doc.line()];
        if !doc.selection.is_empty()
            || doc.preedit.is_some()
            || line.code
            || start < line.source.start
            || start >= end
            || !doc.syntax.allows_suggestions_at(start)
        {
            return None;
        }
        doc.buffer.read_str(|source| {
            let prefix = source.get(line.source.start..start)?;
            if prefix
                .chars()
                .next_back()
                .is_some_and(|ch| !ch.is_whitespace())
            {
                return None;
            }
            let text = source.get(start..end)?.strip_prefix(SLASHES)?;
            if !text
                .chars()
                .all(|ch| ch.is_alphanumeric() || matches!(ch, '+' | '-' | '＋' | '－' | '−'))
            {
                return None;
            }

            let scope = if inline_only || !prefix.is_empty() || Self::in_container(doc) {
                Scope::Inline
            } else {
                // A soft line break keeps the following prose in the same block.
                let blocks = &doc.syntax.blocks;
                match blocks.binary_search_by_key(&start, |block| block.start) {
                    Ok(i) if blocks[i].end == end && line.source.end == end => Scope::Empty,
                    Ok(_) => Scope::Paragraph,
                    Err(_) => Scope::Inline,
                }
            };
            Some(Self {
                key: doc.key.clone(),
                revision: doc.buffer.revision(),
                range: start..end,
                text: text.to_owned(),
                scope,
            })
        })
    }

    /// Check the original line as well. Typing before a list marker can
    /// temporarily make the Markdown parser interpret it as plain prose.
    fn in_container(doc: &Document) -> bool {
        let line = &doc.syntax.lines[doc.line()];
        !doc.appending
            && (line.quote > 0
                || line.indent > 0
                || line.heading > 0
                || line.marker.is_some()
                || !line.cells.is_empty())
    }

    pub fn is_current(&self, doc: &Document) -> bool {
        !doc.appending && self.resume(doc).as_ref() == Some(self)
    }

    pub fn resume(&self, doc: &Document) -> Option<Self> {
        if self.key != doc.key {
            return None;
        }
        Self::detect(doc, self.range.start, self.scope == Scope::Inline)
    }
}
