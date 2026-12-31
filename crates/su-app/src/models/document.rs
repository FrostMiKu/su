use super::editor::AUTOSAVE_DEBOUNCE_MS;
use mirui::core::history::HistoryLimits;
use mirui::ui::widgets::{EditorCursor, TextDocument, text_document::TextEditKind};
use std::{cell::RefCell, ops::Range, rc::Rc};
use su_core::model::CoreCmd;
use su_core::parser::{BLOCK_BREAK, FencedCode, MarkdownDocument};

pub type Session = Rc<RefCell<Document>>;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct DocumentKey {
    pub page: String,
    pub excerpt: Option<i64>,
}

#[derive(Clone, Copy)]
pub enum BlockAction {
    Insert,
    Delete,
    Up,
    Down,
    MoveTo(usize),
}

pub struct Document {
    pub key: DocumentKey,
    pub buffer: TextDocument,
    pub selection: EditorCursor,
    /// Explicit selection opens the toolbar. Undo may also restore a range
    /// while the user is typing, without starting a new selection gesture.
    pub show_selection_bar: bool,
    pub syntax: MarkdownDocument,
    pub generation: u64,
    /// The continuation row becomes part of the document with the first committed text.
    pub appending: bool,
    pub preedit: Option<(String, usize)>,
    pub reveal: bool,
    pub drag_line: Option<usize>,
    pub suppressed: Option<char>,
    pub suggestion_pending: bool,
    pub debounce: Option<u32>,
    saved: String,
    pending: Vec<(u64, String)>,
}

impl Document {
    pub fn new(key: DocumentKey, source: String) -> Self {
        let mut buffer = TextDocument::indexed_from(&source);
        buffer.enable_history(HistoryLimits::EDITOR_DEFAULT);
        Self {
            key,
            buffer,
            selection: EditorCursor::default(),
            show_selection_bar: false,
            syntax: MarkdownDocument::parse(&source),
            generation: 1,
            appending: false,
            preedit: None,
            reveal: false,
            drag_line: None,
            suppressed: None,
            suggestion_pending: false,
            debounce: None,
            saved: source,
            pending: vec![],
        }
    }

    pub fn text(&self) -> String {
        self.buffer.read(|s| s.to_string())
    }
    pub fn line(&self) -> usize {
        self.buffer.read(|s| s.byte_to_line(self.selection.cursor))
    }

    /// A page reuses its final empty line for the continuation. Otherwise the
    /// continuation sits one row past the source until text is committed.
    pub fn continuation_row(&self) -> Option<usize> {
        if self.key.excerpt.is_some() {
            return None;
        }
        let lines = &self.syntax.lines;
        let last = lines.last()?;
        Some(lines.len() - usize::from(last.is_empty_prose()))
    }

    /// Keep quote markers and the width of any enclosing list marker.
    pub fn code_prefix(&self, fence: &FencedCode) -> String {
        let first = &self.syntax.lines[fence.lines.start];
        self.buffer.read_str(|text| {
            text[first.source.start..fence.delimiter.start]
                .chars()
                .map(|ch| if matches!(ch, '>' | '\t') { ch } else { ' ' })
                .collect()
        })
    }

    pub fn paragraph_after_fence(&self, fence: &FencedCode) -> String {
        if self.syntax.closing_fence(fence).is_some() {
            return BLOCK_BREAK.into();
        }
        let last = &self.syntax.lines[fence.lines.end - 1];
        let newline = if last.source.is_empty() { "" } else { "\n" };
        let prefix = self.code_prefix(fence);
        self.buffer.read_str(|text| {
            format!(
                "{newline}{prefix}{}{BLOCK_BREAK}",
                &text[fence.delimiter.clone()]
            )
        })
    }

    fn continuation_prefix(&self) -> String {
        self.syntax
            .fenced_code(self.syntax.lines.len() - 1)
            .map_or_else(
                || BLOCK_BREAK.into(),
                |fence| self.paragraph_after_fence(fence),
            )
    }

    pub fn selected(&self) -> String {
        self.buffer
            .read_str(|s| s[self.selection.range()].to_owned())
    }

    pub fn select(&mut self, selection: EditorCursor) {
        self.buffer.seal_history();
        self.appending = false;
        self.selection = selection;
        self.show_selection_bar = !selection.is_empty();
        self.touch();
    }

    pub fn touch(&mut self) {
        self.show_selection_bar &= !self.selection.is_empty();
        self.generation = self.generation.wrapping_add(1);
        self.reveal = true;
    }

    fn changed(&mut self) {
        self.syntax = self.buffer.read_str(MarkdownDocument::parse);
        self.suggestion_pending = true;
        self.debounce = Some(AUTOSAVE_DEBOUNCE_MS);
        self.touch();
    }

    pub fn insert(&mut self, text: &str, kind: TextEditKind) {
        let range = self.selection.range();
        if self.appending {
            if text.is_empty() {
                return;
            }
            let value = format!("{}{text}", self.continuation_prefix());
            self.edit(range.clone(), &value, range.start + value.len());
        } else {
            self.replace(
                range.clone(),
                text,
                EditorCursor::caret(range.start + text.len()),
                kind,
            );
        }
    }

    pub fn edit(&mut self, range: Range<usize>, text: &str, caret: usize) {
        self.replace(range, text, EditorCursor::caret(caret), TextEditKind::Other);
    }

    pub fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        next: EditorCursor,
        kind: TextEditKind,
    ) {
        let prev = self.selection;
        let timestamp = su_core::model::now_millis() as u64;
        let revision = self.buffer.revision();
        if self
            .buffer
            .replace_with_history(
                range,
                text,
                kind,
                vec![(prev.anchor, prev.cursor)],
                vec![(next.anchor, next.cursor)],
                Some(timestamp),
            )
            .is_ok()
        {
            self.appending = false;
            self.selection = next;
            self.preedit = None;
            if self.buffer.revision() != revision {
                self.changed();
            } else {
                self.touch();
            }
        }
    }

    pub fn history(&mut self, redo: bool) {
        let mut selections = Vec::new();
        self.buffer.seal_history();
        let result = if redo {
            self.buffer.redo_into(&mut selections)
        } else {
            self.buffer.undo_into(&mut selections)
        };
        if result.is_ok()
            && let Some(&(anchor, cursor)) = selections.first()
        {
            self.appending = false;
            self.selection = EditorCursor::new(anchor, cursor);
            self.changed();
            self.suggestion_pending = false;
        }
    }

    pub fn block_action(&mut self, index: usize, action: BlockAction) {
        let blocks = &self.syntax.blocks;
        let Some(r) = blocks.get(index).cloned() else {
            return;
        };
        let text = self.text();
        match action {
            BlockAction::Insert => {
                let gap = if blocks
                    .get(index + 1)
                    .is_some_and(|next| !text[r.end..next.start].contains(BLOCK_BREAK))
                {
                    "\n\n\n"
                } else {
                    BLOCK_BREAK
                };
                self.edit(r.end..r.end, gap, r.end + BLOCK_BREAK.len());
            }
            BlockAction::Delete => {
                let range = self.syntax.removal(index, text.len()).unwrap();
                self.edit(range.clone(), "", range.start);
            }
            _ => {
                let dest = match action {
                    BlockAction::Up => index.saturating_sub(1),
                    BlockAction::Down => (index + 1).min(blocks.len() - 1),
                    BlockAction::MoveTo(dest) => dest.min(blocks.len() - 1),
                    _ => unreachable!(),
                };
                if dest == index {
                    return;
                }
                let first = index.min(dest);
                let last = index.max(dest);
                let replaced = blocks[first].start..blocks[last].end;
                let mut ordered: Vec<_> = blocks[first..=last].to_vec();
                ordered.remove(index - first);
                ordered.insert(dest - first, r.clone());
                let mut result = String::new();
                let mut caret = 0;
                for (i, part) in ordered.iter().enumerate() {
                    if i > 0 {
                        let sep = &text[blocks[first + i - 1].end..blocks[first + i].start];
                        result.push_str(sep);
                        if !sep.contains(BLOCK_BREAK) {
                            result.push('\n');
                        }
                    }
                    if *part == r {
                        caret = replaced.start + result.len();
                    }
                    result.push_str(&text[part.clone()]);
                }
                self.edit(replaced, &result, caret);
            }
        }
        self.suggestion_pending = false;
    }

    pub fn dirty(&self) -> bool {
        self.debounce.is_some() || !self.pending.is_empty()
    }

    pub fn reconcile(&mut self, source: String) {
        if !self.dirty() && source != self.saved {
            let generation = self.generation;
            *self = Self::new(self.key.clone(), source);
            self.generation = generation.wrapping_add(1);
        }
    }

    pub fn save(&mut self, sequence: u64, elapsed: u32) -> Option<CoreCmd> {
        let remaining = self.debounce.as_mut()?;
        if *remaining == u32::MAX && elapsed != u32::MAX {
            return None;
        }
        *remaining = remaining.saturating_sub(elapsed);
        if *remaining != 0 {
            return None;
        }
        self.debounce = None;
        let source = self.text();
        let expected = self
            .pending
            .last()
            .map(|p| &p.1)
            .unwrap_or(&self.saved)
            .clone();
        if source == expected {
            return None;
        }
        self.pending.push((sequence, source.clone()));
        Some(CoreCmd::SaveDocument {
            page_name: self.key.page.clone(),
            excerpt: self.key.excerpt,
            source,
            expected,
            sequence,
        })
    }

    pub fn acknowledge(&mut self, sequence: u64, success: bool) -> bool {
        let Some(index) = self.pending.iter().position(|(seq, _)| *seq == sequence) else {
            return false;
        };
        let (_, value) = self.pending.remove(index);
        if success {
            self.saved = value;
        } else if self.pending.is_empty() {
            self.debounce = Some(u32::MAX);
        }
        true
    }
}
