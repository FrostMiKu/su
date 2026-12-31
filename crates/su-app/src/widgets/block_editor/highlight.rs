use super::markdown_edit::parse_line_container;
use mirui::ui::widgets::{
    HighlightKind, HighlightSpan, LexState, SyntaxHighlighter, SyntaxLanguage,
};
use su_core::model::RichSpan;
use su_core::parser::{InlineKind, InlineMarkup, LineMarker, MarkdownDocument, MarkdownLine};

fn language(info: &str) -> SyntaxLanguage {
    use SyntaxLanguage::*;
    match info.to_ascii_lowercase().as_str() {
        "rust" | "rs" => Rust,
        "python" | "py" | "python3" | "py3" => Python,
        "json" => Json,
        "toml" => Toml,
        "markdown" | "md" => Markdown,
        "diff" | "patch" => Diff,
        "c" | "h" | "cpp" | "c++" | "cc" | "hpp" | "js" | "javascript" | "jsx" | "ts"
        | "typescript" | "tsx" | "go" | "golang" | "java" | "zig" => CLike,
        _ => Plain,
    }
}

/// A row can reuse its colours when both its text and incoming lexer state match.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct CodeState {
    language: SyntaxLanguage,
    pub lex: LexState,
}

/// Scratch buffers are shared by all rebuilt rows in one layout pass.
#[derive(Default)]
pub(super) struct Highlighter<'a> {
    markup: &'a [InlineMarkup],
    pub state: CodeState,
    line: usize,
    fence_end: usize,
    spans: Vec<HighlightSpan>,
    kinds: Vec<HighlightKind>,
}

impl<'a> Highlighter<'a> {
    pub fn begin(&mut self, index: usize, line: &MarkdownLine, doc: &'a MarkdownDocument) {
        self.markup = &doc.markup;
        self.line = index;
        if line.marker == Some(LineMarker::FenceStart) {
            let info = match line.text.spans.first() {
                Some(RichSpan::Text { text, .. }) => text.as_str(),
                _ => "",
            };
            self.state = CodeState {
                language: language(info),
                lex: LexState::default(),
            };
            self.fence_end = doc.fenced_code(index).map_or(index, |f| f.lines.end);
        } else if index >= self.fence_end || line.marker == Some(LineMarker::FenceEnd) {
            self.state = CodeState::default();
        }
    }

    /// One category per UTF-8 byte. Source offsets stay local to the displayed line,
    /// including any in-progress input method composition.
    pub fn highlight(&mut self, line: &MarkdownLine, text: &str, active: bool) -> &[HighlightKind] {
        use HighlightKind::*;
        self.kinds.clear();
        self.spans.clear();
        if !line.code {
            self.markdown(line, text);
        } else if line.marker.is_some() {
            self.kinds.resize(text.len(), Attribute);
            if active
                && line.marker == Some(LineMarker::FenceStart)
                && let (Some(first), Some(last)) =
                    (line.text.positions.first(), line.text.positions.last())
            {
                let start = first.start - line.source.start;
                let end = last.end - line.source.start;
                if let Some(label) = self.kinds.get_mut(start..end) {
                    label.fill(Keyword);
                }
            }
        } else if self.state.language != SyntaxLanguage::Plain {
            // The editor shows the Markdown container prefix on the active line.
            // Keep it outside the lexer, even inside a multiline string or comment.
            let prefix = if active {
                line.text
                    .positions
                    .first()
                    .map_or(line.source.len(), |p| p.start - line.source.start)
            } else {
                0
            };
            let start = text.floor_char_boundary(prefix.min(text.len()));
            self.state.lex = self.state.language.highlight_line(
                self.line,
                &text[start..],
                self.state.lex,
                &mut self.spans,
            );
            self.kinds.resize(text.len(), Plain);
            self.kinds[..start].fill(Attribute);
            for span in &self.spans {
                self.kinds[start + span.start as usize..start + span.end as usize].fill(span.kind);
            }
        }
        &self.kinds
    }

    fn markdown(&mut self, line: &MarkdownLine, text: &str) {
        use HighlightKind::*;
        self.kinds.resize(text.len(), Plain);
        let mut start = 0;
        if let Some(container) = parse_line_container(text) {
            let quote = container.quote_raw.len();
            start = container.prefix_len;
            self.kinds[..quote].fill(Comment);
            self.kinds[quote..start].fill(Property);
        }
        // Mirui otherwise treats a leading hashtag as a full-line heading,
        // masking further inline markup. Let Su identify the tag below.
        let body = text[start..].trim_start();
        if line.heading == 0 && body.starts_with('#') {
            start = text.len() - body.trim_start_matches('#').len();
        }
        SyntaxLanguage::Markdown.highlight_line(
            self.line,
            &text[start..],
            LexState::default(),
            &mut self.spans,
        );
        for span in &self.spans {
            self.kinds[start + span.start as usize..start + span.end as usize].fill(span.kind);
        }
        // During IME composition the visible source may have different offsets.
        let preview;
        let (markup, offset) = if line.source.len() == text.len() {
            (self.markup, line.source.start)
        } else {
            preview = MarkdownDocument::parse(text);
            (preview.markup.as_slice(), 0)
        };
        for mark in markup
            .iter()
            .take_while(|m| m.source.start < offset + text.len())
        {
            let span = match mark.kind {
                InlineKind::WikiLink | InlineKind::Hashtag => &mark.source,
                InlineKind::MarkdownLink => {
                    let Some(dest) = mark
                        .hyperlink
                        .as_ref()
                        .and_then(|link| link.destination.as_ref())
                    else {
                        continue;
                    };
                    dest
                }
                _ => continue,
            };
            if span.end > offset && span.start < offset + text.len() {
                self.kinds[span.start.saturating_sub(offset)..(span.end - offset).min(text.len())]
                    .fill(Keyword);
            }
        }
    }
}
