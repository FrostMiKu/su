use super::{
    InlineKind, InlineMarkup, MARKDOWN_OPTIONS, Reference, collect_scannable_text_runs,
    scan_text_run,
};
use crate::model::{Block, InlineSpan, InlineStyle, LinkStyle, RichSpan};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use std::ops::Range;

pub const BLOCK_BREAK: &str = "\n\n";

pub fn page_source(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(|b| b.content.as_str())
        .collect::<Vec<_>>()
        .join(BLOCK_BREAK)
}

/// Top-level syntax ranges, and the visual content of each logical line.
/// Every position is a UTF-8 byte offset into the original page.
#[derive(Debug, Default)]
pub struct MarkdownDocument {
    pub blocks: Vec<Range<usize>>,
    pub lines: Vec<MarkdownLine>,
    fences: Vec<FencedCode>,
    heading_lines: Vec<Range<usize>>,
    /// Inline constructs in source order, outermost first at equal offsets.
    pub markup: Vec<InlineMarkup>,
}

#[derive(Debug)]
pub struct FencedCode {
    /// Logical lines including the opening and any closing fence.
    pub lines: Range<usize>,
    /// Bytes of the opening backticks or tildes, excluding indentation and info.
    pub delimiter: Range<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkdownLine {
    pub source: Range<usize>,
    pub text: RenderedText,
    pub heading: u8,
    pub quote: usize,
    pub indent: usize,
    pub marker: Option<LineMarker>,
    pub code: bool,
    pub table_header: bool,
    pub cells: Vec<RenderedText>,
}

impl MarkdownLine {
    /// An empty line within code belongs to the code block.
    pub fn is_empty_prose(&self) -> bool {
        self.source.is_empty() && !self.code
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineMarker {
    Bullet,
    Ordered(u64),
    Task { checked: bool, byte: usize },
    Rule,
    BlockSeparator,
    FenceStart,
    FenceEnd,
    TableDivider,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderedText {
    /// Insertion point for an empty table cell or a cell with leading markup.
    pub start: usize,
    pub spans: Vec<RichSpan>,
    pub positions: Vec<Range<usize>>,
}

impl RenderedText {
    pub fn plain(text: &str, offset: usize, style: InlineStyle) -> Self {
        let mut out = Self {
            start: offset,
            ..Self::default()
        };
        out.push(text, offset..offset + text.len(), style);
        out
    }

    fn locate(&mut self, value: &str, range: Range<usize>) {
        if range.len() == value.len() {
            self.positions.extend(
                value
                    .char_indices()
                    .map(|(i, c)| range.start + i..range.start + i + c.len_utf8()),
            );
        } else {
            self.positions.extend(value.chars().map(|_| range.clone()));
        }
    }

    fn push(&mut self, value: &str, range: Range<usize>, style: InlineStyle) {
        if value.is_empty() {
            return;
        }
        self.locate(value, range);
        if let Some(RichSpan::Text { text, style: prev }) = self.spans.last_mut()
            && *prev == style
        {
            text.push_str(value);
        } else {
            self.spans.push(RichSpan::Text {
                text: value.into(),
                style,
            });
        }
    }

    fn push_link(&mut self, raw: &str, link: &InlineSpan, style: InlineStyle) {
        let range = link.byte_start..link.byte_end;
        match link.style {
            LinkStyle::WikiLink => {
                let display = link.display_text.as_ref().unwrap_or(&link.target);
                self.locate(display, link.display_range(raw));
                self.spans.push(RichSpan::WikiLink {
                    target: link.target.clone(),
                    display: display.clone(),
                    style,
                });
            }
            LinkStyle::Hashtag => {
                self.locate(&raw[range.clone()], range);
                self.spans.push(RichSpan::Hashtag {
                    tag: link.target.clone(),
                    style,
                });
            }
        }
    }

    fn push_hyperlink(
        &mut self,
        display: &str,
        range: Range<usize>,
        style: InlineStyle,
        url: &str,
    ) {
        self.locate(display, range);
        self.spans.push(RichSpan::Hyperlink {
            url: url.to_owned(),
            display: display.to_owned(),
            style,
        });
    }

    // pulldown-cmark may emit the brackets of a WikiLink as separate events.
    fn append_fragment(
        &mut self,
        raw: &str,
        range: Range<usize>,
        style: InlineStyle,
        links: &[Reference],
    ) {
        let mut pos = range.start;
        for link in &links[links.partition_point(|l| l.range().end <= pos)..] {
            let span = link.range();
            if span.start >= range.end {
                break;
            }
            if span.start >= pos {
                self.push(&raw[pos..span.start], pos..span.start, style);
                match link {
                    Reference::Page(link) => self.push_link(raw, link, style),
                    Reference::BareUrl(_) => {
                        let url = &raw[span.clone()];
                        self.push_hyperlink(url, span.clone(), style, url);
                    }
                }
            }
            pos = span.end;
        }
        if pos < range.end {
            self.push(&raw[pos..range.end], pos..range.end, style);
        }
    }
}

impl MarkdownDocument {
    pub fn parse(source: &str) -> Self {
        let mut start = 0;
        let mut lines: Vec<_> = source
            .split('\n')
            .map(|line| {
                let end = start + line.len();
                let source = start..end;
                start = end + 1;
                MarkdownLine {
                    source,
                    ..Default::default()
                }
            })
            .collect();
        let mut links = Vec::new();
        for run in collect_scannable_text_runs(source) {
            scan_text_run(source, run, |link| links.push(link));
        }
        let mut active_url = None;
        let mut blocks: Vec<Range<usize>> = Vec::new();
        let mut fences = Vec::new();
        let mut heading_lines = Vec::new();
        let mut markup = Vec::new();
        let mut depth = 0usize;
        let mut lists: Vec<Option<u64>> = vec![];
        let mut style = InlineStyle::default();
        let mut in_cell = false;
        for (event, range) in Parser::new_ext(source, MARKDOWN_OPTIONS).into_offset_iter() {
            let index = lines
                .partition_point(|l| l.source.start <= range.start)
                .saturating_sub(1);
            let last = lines
                .partition_point(|l| l.source.start < range.end)
                .max(index + 1);
            if depth == 0 && matches!(event, Event::Start(_) | Event::Rule) {
                let end = source[..range.end].trim_end_matches(['\n', '\r']).len();
                let start = lines[index].source.start;
                if end > start {
                    blocks.push(start..end);
                }
            }
            let code = matches!(event, Event::Code(_));
            if let Some(mark) = InlineMarkup::markdown(&event, source, &range) {
                if matches!(event, Event::Start(Tag::Link { .. })) {
                    active_url = mark
                        .hyperlink
                        .as_ref()
                        .filter(|link| !link.url.trim().is_empty())
                        .map(|link| link.url.clone());
                }
                markup.push(mark);
            }
            match event {
                Event::Start(tag) => {
                    depth += 1;
                    match tag {
                        Tag::Heading { level, .. } => {
                            heading_lines.push(index..last);
                            for l in &mut lines[index..last] {
                                l.heading = level as u8;
                            }
                        }
                        Tag::BlockQuote(_) => {
                            for l in &mut lines[index..last] {
                                l.quote += 1;
                            }
                        }
                        Tag::CodeBlock(kind) => {
                            let mut end = last;
                            if kind.is_fenced() {
                                let ch = source.as_bytes()[range.start];
                                let count = source[range.clone()]
                                    .bytes()
                                    .take_while(|&b| b == ch)
                                    .count();
                                let delimiter = range.start..range.start + count;
                                lines[index].marker = Some(LineMarker::FenceStart);
                                let info = &source[delimiter.end..lines[index].source.end];
                                if let Some(language) = info.split_whitespace().next() {
                                    lines[index].text = RenderedText::plain(
                                        language,
                                        delimiter.end + info.len() - info.trim_start().len(),
                                        InlineStyle::default(),
                                    );
                                }
                                // A closing fence ends before its newline. An open fence
                                // extends through EOF, including a final empty editing line.
                                if range.end == source.len() && source.ends_with('\n') {
                                    end = lines.len();
                                } else if last > index + 1
                                    && source[lines[last - 1].source.clone()]
                                        .trim_end()
                                        .ends_with(&source[delimiter.clone()])
                                {
                                    // Text events below clear this marker for literal code.
                                    lines[last - 1].marker = Some(LineMarker::FenceEnd);
                                }
                                fences.push(FencedCode {
                                    lines: index..end,
                                    delimiter,
                                });
                            }
                            for l in &mut lines[index..end] {
                                l.code = true;
                            }
                        }
                        Tag::List(first) => lists.push(first),
                        Tag::Item => {
                            for l in &mut lines[index..last] {
                                l.indent = lists.len();
                            }
                            lines[index].marker = Some(if let Some(Some(num)) = lists.last_mut() {
                                let current = *num;
                                *num = num.saturating_add(1);
                                LineMarker::Ordered(current)
                            } else {
                                LineMarker::Bullet
                            });
                        }
                        Tag::Strong => style.bold = true,
                        Tag::Emphasis => style.italic = true,
                        Tag::Strikethrough => style.strikethrough = true,
                        Tag::TableHead => {
                            lines[index].table_header = true;
                            if let Some(divider) = lines.get_mut(index + 1) {
                                divider.marker = Some(LineMarker::TableDivider);
                            }
                        }
                        Tag::TableCell => {
                            let raw = &source[range.clone()];
                            let start = range.start + raw.len() - raw.trim_start().len();
                            lines[index].cells.push(RenderedText {
                                start,
                                ..Default::default()
                            });
                            in_cell = true;
                        }
                        _ => {}
                    }
                }
                Event::End(tag) => {
                    depth = depth.saturating_sub(1);
                    match tag {
                        TagEnd::List(_) => {
                            lists.pop();
                        }
                        TagEnd::Link => active_url = None,
                        TagEnd::Strong => style.bold = false,
                        TagEnd::Emphasis => style.italic = false,
                        TagEnd::Strikethrough => style.strikethrough = false,
                        TagEnd::TableCell => in_cell = false,
                        _ => {}
                    }
                }
                Event::Rule => lines[index].marker = Some(LineMarker::Rule),
                Event::TaskListMarker(checked) => {
                    lines[index].marker = Some(LineMarker::Task {
                        checked,
                        byte: range.start,
                    });
                }
                Event::Text(value)
                | Event::Html(value)
                | Event::InlineHtml(value)
                | Event::Code(value) => {
                    for l in &mut lines[index..last] {
                        let fragment = range.start.max(l.source.start)..range.end.min(l.source.end);
                        if fragment.is_empty() {
                            continue;
                        }
                        if l.code {
                            l.marker = None;
                        }
                        let out = if in_cell && !l.cells.is_empty() {
                            l.cells.last_mut().unwrap()
                        } else {
                            &mut l.text
                        };
                        let original = &source[fragment.clone()];
                        if let Some(url) = &active_url {
                            let label = if last == index + 1 {
                                value.as_ref()
                            } else {
                                original
                            };
                            out.push_hyperlink(label, fragment, InlineStyle { code, ..style }, url);
                        } else if code && last == index + 1 {
                            let offset =
                                fragment.start + original.find(value.as_ref()).unwrap_or(0);
                            let span = if original.contains(value.as_ref()) {
                                offset..offset + value.len()
                            } else {
                                fragment
                            };
                            out.push(
                                &value,
                                span,
                                InlineStyle {
                                    code: true,
                                    ..style
                                },
                            );
                        } else if l.code {
                            out.push(
                                original,
                                fragment,
                                InlineStyle {
                                    code: true,
                                    ..style
                                },
                            );
                        } else if last == index + 1 && original != value.as_ref() {
                            out.push(&value, fragment, style);
                        } else {
                            out.append_fragment(source, fragment, style, &links);
                        }
                    }
                }
                _ => {}
            }
        }
        // Only mark breaks outside Markdown containers. Two consecutive
        // paragraph breaks leave a real, editable empty paragraph between them.
        let mut gap_start = 0;
        for block in blocks
            .iter()
            .chain(std::iter::once(&(source.len()..source.len())))
        {
            if let Some(gap) = source.get(gap_start..block.start) {
                for (offset, _) in gap.match_indices(BLOCK_BREAK) {
                    let index = lines.partition_point(|l| l.source.start <= gap_start + offset);
                    let line = &mut lines[index];
                    if line.is_empty_prose() {
                        line.marker = Some(LineMarker::BlockSeparator);
                    }
                }
            }
            gap_start = block.end;
        }
        if !links.is_empty() {
            markup.extend(links.iter().map(|link| match link {
                Reference::Page(page) => InlineMarkup::reference(page, source),
                Reference::BareUrl(range) => InlineMarkup::bare_url(range.clone(), source),
            }));
            markup.sort_by_key(|mark| mark.source.start);
        }
        Self {
            blocks,
            lines,
            fences,
            heading_lines,
            markup,
        }
    }

    /// First logical line and visible title of each heading, including multiline
    /// Setext headings. Inline markup contributes its displayed text.
    pub fn headings(&self) -> impl Iterator<Item = (usize, String)> + '_ {
        self.heading_lines.iter().map(|range| {
            let mut title = String::new();
            for line in &self.lines[range.clone()] {
                if !title.is_empty() && !line.text.spans.is_empty() {
                    title.push(' ');
                }
                for span in &line.text.spans {
                    match span {
                        RichSpan::Text { text, .. } => title.push_str(text),
                        RichSpan::Hyperlink { display, .. }
                        | RichSpan::WikiLink { display, .. } => {
                            title.push_str(display);
                        }
                        RichSpan::Hashtag { tag, .. } => {
                            title.push('#');
                            title.push_str(tag);
                        }
                    }
                }
            }
            (range.start, title)
        })
    }

    /// Page and command suggestions only apply to ordinary prose. Links can
    /// contain nested emphasis, so also check enclosing marks.
    pub fn allows_suggestions_at(&self, byte: usize) -> bool {
        self.markup
            .iter()
            .take_while(|mark| mark.source.start <= byte)
            .all(|mark| {
                !matches!(mark.kind, InlineKind::Code | InlineKind::MarkdownLink)
                    || byte >= mark.source.end
            })
    }

    pub fn code_body(&self, fence: &FencedCode) -> &[MarkdownLine] {
        let end = self.closing_fence(fence).unwrap_or(fence.lines.end);
        &self.lines[fence.lines.start + 1..end]
    }

    /// Literal code as displayed, without Markdown container prefixes or fences.
    pub fn code_content(&self, fence: &FencedCode) -> String {
        let mut code = String::new();
        for (i, line) in self.code_body(fence).iter().enumerate() {
            if i > 0 {
                code.push('\n');
            }
            for span in &line.text.spans {
                if let RichSpan::Text { text, .. } = span {
                    code.push_str(text);
                }
            }
        }
        code
    }

    pub fn closing_fence(&self, fence: &FencedCode) -> Option<usize> {
        let last = fence.lines.end - 1;
        (self.lines[last].marker == Some(LineMarker::FenceEnd)).then_some(last)
    }

    pub fn fenced_code(&self, line: usize) -> Option<&FencedCode> {
        let i = self.fences.partition_point(|f| f.lines.end <= line);
        self.fences.get(i).filter(|f| f.lines.contains(&line))
    }

    /// Remove one block and its separator, preferring the following gap.
    pub fn removal(&self, index: usize, source_len: usize) -> Option<Range<usize>> {
        let range = self.blocks.get(index)?;
        Some(if let Some(next) = self.blocks.get(index + 1) {
            range.start..next.start
        } else if index > 0 {
            self.blocks[index - 1].end..range.end
        } else {
            0..source_len
        })
    }

    /// Storage uses two newlines between records. Only cut at a real top-level
    /// boundary with that separator, so joining the records is lossless.
    pub fn records<'a>(&self, source: &'a str) -> Vec<&'a str> {
        if source.is_empty() {
            return vec![];
        }
        let mut start = 0;
        let mut out = vec![];
        for block in self.blocks.iter().skip(1) {
            if source[start..block.start].ends_with(BLOCK_BREAK) {
                out.push(&source[start..block.start - BLOCK_BREAK.len()]);
                start = block.start;
            }
        }
        out.push(&source[start..]);
        out
    }
}
