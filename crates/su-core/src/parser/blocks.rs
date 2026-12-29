use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::model::{InlineStyle, LinkStyle, MarkdownBlock, RichSpan};

use super::find_bare_url_ranges;
use super::syntax::{is_valid_hashtag_left_boundary, parse_hashtag_at, parse_wikilink_at};

/// Parse raw block Markdown into block-level and inline-styled AST nodes for instant rendering.
pub fn parse_markdown_blocks(content: &str) -> Vec<MarkdownBlock> {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(content, options).into_offset_iter();

    let mut builder = BlockBuilder::new(content);
    for (event, range) in parser {
        builder.push_event(event, range);
    }
    builder.finish()
}

/// Split a multi-block Markdown document into individual top-level AST block sources
/// (each heading, paragraph, list/task item, blockquote, fenced code block, or rule becomes
/// its own independent `Block` for Notion/Logseq-style block-level editing).
pub fn split_markdown_into_block_sources(content: &str) -> Vec<String> {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(content, options).into_offset_iter();

    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut list_depth = 0usize;

    for (event, range) in parser {
        match event {
            Event::Start(Tag::List(_)) => {
                list_depth += 1;
                depth += 1;
            }
            Event::End(TagEnd::List(_)) => {
                list_depth = list_depth.saturating_sub(1);
                depth = depth.saturating_sub(1);
            }
            Event::Start(Tag::Item) => {
                // Top-level list item (including task items) becomes an independent block
                if list_depth == 1 && depth == 1 {
                    push_trimmed_slice(content, range.start, range.end, &mut out);
                }
                depth += 1;
            }
            Event::End(TagEnd::Item) => {
                depth = depth.saturating_sub(1);
            }
            Event::Start(
                Tag::Heading { .. }
                | Tag::Paragraph
                | Tag::BlockQuote(_)
                | Tag::CodeBlock(_),
            ) => {
                if depth == 0 {
                    push_trimmed_slice(content, range.start, range.end, &mut out);
                }
                depth += 1;
            }
            Event::End(
                TagEnd::Heading(_)
                | TagEnd::Paragraph
                | TagEnd::BlockQuote(_)
                | TagEnd::CodeBlock,
            ) => {
                depth = depth.saturating_sub(1);
            }
            Event::Rule if depth == 0 => {
                push_trimmed_slice(content, range.start, range.end, &mut out);
            }
            _ => {}
        }
    }

    if out.is_empty() && !content.trim().is_empty() {
        out.push(content.trim().to_string());
    }
    out
}

fn push_trimmed_slice(content: &str, start: usize, end: usize, out: &mut Vec<String>) {
    let clamped_end = end.min(content.len());
    let clamped_start = start.min(clamped_end);
    if content.is_char_boundary(clamped_start) && content.is_char_boundary(clamped_end) {
        let slice = content[clamped_start..clamped_end].trim();
        if !slice.is_empty() {
            out.push(slice.to_string());
        }
    }
}

/// Toggle a Markdown task checkbox (`[ ]` <-> `[x]`) at `checkbox_byte` (the `[` byte offset).
/// Returns the updated Markdown string when `checkbox_byte` points to a valid 3-byte marker.
pub fn toggle_task_checkbox(content: &str, checkbox_byte: usize) -> Option<String> {
    let bytes = content.as_bytes();
    if checkbox_byte + 3 > bytes.len()
        || !content.is_char_boundary(checkbox_byte)
        || !content.is_char_boundary(checkbox_byte + 3)
    {
        return None;
    }
    if bytes[checkbox_byte] != b'[' || bytes[checkbox_byte + 2] != b']' {
        return None;
    }
    let replacement = match bytes[checkbox_byte + 1] {
        b' ' => "x",
        b'x' | b'X' => " ",
        _ => return None,
    };
    let mut updated = String::with_capacity(content.len());
    updated.push_str(&content[..checkbox_byte + 1]);
    updated.push_str(replacement);
    updated.push_str(&content[checkbox_byte + 2..]);
    Some(updated)
}

#[derive(Debug, Clone)]
enum ListKind {
    Unordered,
    Ordered(u64),
}

#[derive(Debug)]
enum ActiveContainer {
    Heading(u8),
    Paragraph,
    ListItem {
        depth: u8,
        ordered_num: Option<u64>,
        task: Option<(bool, usize)>,
        emitted: bool,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
    },
}

struct BlockBuilder<'a> {
    content: &'a str,
    root_blocks: Vec<MarkdownBlock>,
    quote_stack: Vec<Vec<MarkdownBlock>>,
    list_stack: Vec<ListKind>,
    container_stack: Vec<ActiveContainer>,
    style: InlineStyle,
    link_depth: usize,
    image_depth: usize,
    current_spans: Vec<RichSpan>,
    /// Contiguous raw text run buffer sharing the same `InlineStyle` so `[[...]]` / `#tag`
    /// split across multiple `Event::Text` emissions are scanned intact.
    pending_text: String,
    pending_style: InlineStyle,
    pending_source_start: Option<usize>,
    pending_source_end: usize,
}

impl<'a> BlockBuilder<'a> {
    fn new(content: &'a str) -> Self {
        Self {
            content,
            root_blocks: Vec::new(),
            quote_stack: Vec::new(),
            list_stack: Vec::new(),
            container_stack: Vec::new(),
            style: InlineStyle::default(),
            link_depth: 0,
            image_depth: 0,
            current_spans: Vec::new(),
            pending_text: String::new(),
            pending_style: InlineStyle::default(),
            pending_source_start: None,
            pending_source_end: 0,
        }
    }

    fn emit_block(&mut self, block: MarkdownBlock) {
        if let Some(quote_blocks) = self.quote_stack.last_mut() {
            quote_blocks.push(block);
        } else {
            self.root_blocks.push(block);
        }
    }

    fn push_event(&mut self, event: Event<'_>, range: std::ops::Range<usize>) {
        match event {
            Event::Start(tag) => self.handle_start(tag),
            Event::End(tag_end) => self.handle_end(tag_end),
            Event::Text(text) => {
                if let Some(ActiveContainer::CodeBlock { code, .. }) =
                    self.container_stack.last_mut()
                {
                    code.push_str(&text);
                    return;
                }
                self.push_text_fragment(&text, range);
            }
            Event::Code(code) => {
                self.flush_pending_text();
                let mut code_style = self.style;
                code_style.code = true;
                self.current_spans.push(RichSpan::Text {
                    text: code.into_string(),
                    style: code_style,
                });
            }
            Event::SoftBreak => {
                self.flush_pending_text();
                self.current_spans.push(RichSpan::Text {
                    text: "\n".to_string(),
                    style: self.style,
                });
            }
            Event::HardBreak => {
                self.flush_pending_text();
                self.current_spans.push(RichSpan::Text {
                    text: "\n".to_string(),
                    style: self.style,
                });
            }
            Event::Rule => {
                self.flush_pending_text();
                self.emit_block(MarkdownBlock::Rule);
            }
            Event::TaskListMarker(checked) => {
                if let Some(ActiveContainer::ListItem { task, .. }) =
                    self.container_stack.last_mut()
                {
                    let checkbox_byte = find_checkbox_byte(self.content, range.start, range.end);
                    *task = Some((checked, checkbox_byte));
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                self.push_text_fragment(&html, range);
            }
            _ => {}
        }
    }

    fn handle_start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Heading { level, .. } => {
                self.flush_pending_text();
                let lvl = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                };
                self.container_stack.push(ActiveContainer::Heading(lvl));
            }
            Tag::Paragraph => {
                // Inside a list item, keep spans flowing into the list item directly unless already emitted.
                if matches!(
                    self.container_stack.last(),
                    Some(ActiveContainer::ListItem { emitted: false, .. })
                ) {
                    return;
                }
                self.flush_pending_text();
                self.container_stack.push(ActiveContainer::Paragraph);
            }
            Tag::BlockQuote(_) => {
                self.flush_pending_text();
                self.quote_stack.push(Vec::new());
            }
            Tag::CodeBlock(kind) => {
                self.flush_pending_text();
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => {
                        let first = info.split_whitespace().next().unwrap_or("").trim();
                        if first.is_empty() {
                            None
                        } else {
                            Some(first.to_string())
                        }
                    }
                    CodeBlockKind::Indented => None,
                };
                self.container_stack.push(ActiveContainer::CodeBlock {
                    lang,
                    code: String::new(),
                });
            }
            Tag::List(start_num) => {
                // Flush parent list item's text before starting a nested list.
                self.flush_list_item_if_open();
                let kind = match start_num {
                    Some(n) => ListKind::Ordered(n),
                    None => ListKind::Unordered,
                };
                self.list_stack.push(kind);
            }
            Tag::Item => {
                self.flush_pending_text();
                let depth = self.list_stack.len().saturating_sub(1).min(6) as u8;
                let ordered_num = match self.list_stack.last_mut() {
                    Some(ListKind::Ordered(n)) => {
                        let current = *n;
                        *n = n.saturating_add(1);
                        Some(current)
                    }
                    _ => None,
                };
                self.container_stack.push(ActiveContainer::ListItem {
                    depth,
                    ordered_num,
                    task: None,
                    emitted: false,
                });
            }
            Tag::Strong => {
                self.flush_pending_text();
                self.style.bold = true;
            }
            Tag::Emphasis => {
                self.flush_pending_text();
                self.style.italic = true;
            }
            Tag::Strikethrough => {
                self.flush_pending_text();
                self.style.strikethrough = true;
            }
            Tag::Link { .. } => {
                self.flush_pending_text();
                self.link_depth += 1;
            }
            Tag::Image { .. } => {
                self.flush_pending_text();
                self.image_depth += 1;
            }
            _ => {}
        }
    }

    fn handle_end(&mut self, tag_end: TagEnd) {
        match tag_end {
            TagEnd::Heading(_) => {
                self.flush_pending_text();
                if let Some(ActiveContainer::Heading(level)) = self.container_stack.pop() {
                    let spans = std::mem::take(&mut self.current_spans);
                    self.emit_block(MarkdownBlock::Heading { level, spans });
                }
            }
            TagEnd::Paragraph => {
                if matches!(
                    self.container_stack.last(),
                    Some(ActiveContainer::ListItem { emitted: false, .. })
                ) {
                    return;
                }
                self.flush_pending_text();
                if matches!(
                    self.container_stack.last(),
                    Some(ActiveContainer::Paragraph)
                ) {
                    self.container_stack.pop();
                    let spans = std::mem::take(&mut self.current_spans);
                    if !spans.is_empty() {
                        self.emit_block(MarkdownBlock::Paragraph { spans });
                    }
                }
            }
            TagEnd::BlockQuote(_) => {
                self.flush_pending_text();
                if let Some(blocks) = self.quote_stack.pop() {
                    if !blocks.is_empty() {
                        self.emit_block(MarkdownBlock::BlockQuote { blocks });
                    }
                }
            }
            TagEnd::CodeBlock => {
                if let Some(ActiveContainer::CodeBlock { lang, mut code }) =
                    self.container_stack.pop()
                {
                    if code.ends_with('\n') {
                        code.pop();
                    }
                    self.emit_block(MarkdownBlock::CodeBlock { lang, code });
                }
            }
            TagEnd::List(_) => {
                self.list_stack.pop();
            }
            TagEnd::Item => {
                self.flush_pending_text();
                if let Some(ActiveContainer::ListItem {
                    depth,
                    ordered_num,
                    task,
                    emitted,
                }) = self.container_stack.pop()
                {
                    if !emitted {
                        let spans = std::mem::take(&mut self.current_spans);
                        let block = build_list_block(depth, ordered_num, task, spans);
                        self.emit_block(block);
                    }
                }
            }
            TagEnd::Strong => {
                self.flush_pending_text();
                self.style.bold = false;
            }
            TagEnd::Emphasis => {
                self.flush_pending_text();
                self.style.italic = false;
            }
            TagEnd::Strikethrough => {
                self.flush_pending_text();
                self.style.strikethrough = false;
            }
            TagEnd::Link => {
                self.flush_pending_text();
                self.link_depth = self.link_depth.saturating_sub(1);
            }
            TagEnd::Image => {
                self.flush_pending_text();
                self.image_depth = self.image_depth.saturating_sub(1);
            }
            _ => {}
        }
    }

    fn flush_list_item_if_open(&mut self) {
        self.flush_pending_text();
        if let Some(ActiveContainer::ListItem {
            depth,
            ordered_num,
            task,
            emitted,
        }) = self.container_stack.last_mut()
        {
            if !*emitted {
                let d = *depth;
                let num = *ordered_num;
                let t = *task;
                *emitted = true;
                let spans = std::mem::take(&mut self.current_spans);
                let block = build_list_block(d, num, t, spans);
                self.emit_block(block);
            }
        }
    }

    fn push_text_fragment(&mut self, text: &str, range: std::ops::Range<usize>) {
        if self.link_depth > 0 || self.image_depth > 0 {
            self.flush_pending_text();
            push_plain_span(&mut self.current_spans, text, self.style);
            return;
        }

        let is_exact_raw = range.end <= self.content.len()
            && self.content.is_char_boundary(range.start)
            && self.content.is_char_boundary(range.end)
            && &self.content[range.clone()] == text;

        if !self.pending_text.is_empty()
            && (self.pending_style != self.style
                || !is_exact_raw
                || self.pending_source_start.is_none()
                || self.pending_source_end != range.start)
        {
            self.flush_pending_text();
        }

        if is_exact_raw {
            if self.pending_text.is_empty() {
                self.pending_style = self.style;
                self.pending_source_start = Some(range.start);
            }
            self.pending_text.push_str(text);
            self.pending_source_end = range.end;
        } else {
            push_plain_span(&mut self.current_spans, text, self.style);
        }
    }

    fn flush_pending_text(&mut self) {
        if self.pending_text.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.pending_text);
        let style = self.pending_style;
        let run_start = self.pending_source_start.take().unwrap_or(0);

        scan_rich_spans(self.content, &text, run_start, style, &mut self.current_spans);
    }

    fn finish(mut self) -> Vec<MarkdownBlock> {
        self.flush_pending_text();
        if !self.current_spans.is_empty() {
            let spans = std::mem::take(&mut self.current_spans);
            self.emit_block(MarkdownBlock::Paragraph { spans });
        }
        if self.root_blocks.is_empty() && !self.content.trim().is_empty() {
            self.root_blocks.push(MarkdownBlock::Paragraph {
                spans: vec![RichSpan::Text {
                    text: self.content.to_string(),
                    style: InlineStyle::default(),
                }],
            });
        }
        self.root_blocks
    }
}

fn build_list_block(
    depth: u8,
    ordered_num: Option<u64>,
    task: Option<(bool, usize)>,
    spans: Vec<RichSpan>,
) -> MarkdownBlock {
    if let Some((checked, checkbox_byte)) = task {
        MarkdownBlock::TaskItem {
            depth,
            checked,
            checkbox_byte,
            spans,
        }
    } else if let Some(number) = ordered_num {
        MarkdownBlock::OrderedItem {
            depth,
            number,
            spans,
        }
    } else {
        MarkdownBlock::BulletItem { depth, spans }
    }
}

fn find_checkbox_byte(content: &str, start: usize, end: usize) -> usize {
    let clamped_end = end.min(content.len());
    let clamped_start = start.min(clamped_end);
    if content.is_char_boundary(clamped_start) && content.is_char_boundary(clamped_end) {
        if let Some(rel) = content[clamped_start..clamped_end].find('[') {
            return clamped_start + rel;
        }
    }
    clamped_start
}

fn push_plain_span(out: &mut Vec<RichSpan>, text: &str, style: InlineStyle) {
    if text.is_empty() {
        return;
    }
    if let Some(RichSpan::Text {
        text: prev,
        style: prev_style,
    }) = out.last_mut()
    {
        if *prev_style == style {
            prev.push_str(text);
            return;
        }
    }
    out.push(RichSpan::Text {
        text: text.to_string(),
        style,
    });
}

/// Scan a contiguous raw text run for `[[WikiLink]]` and `#hashtag`, preserving `InlineStyle`.
fn scan_rich_spans(
    full_content: &str,
    slice: &str,
    run_offset: usize,
    style: InlineStyle,
    out: &mut Vec<RichSpan>,
) {
    let url_ranges = find_bare_url_ranges(slice);
    let bytes = slice.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut plain_start = 0usize;

    while i < len {
        if let Some(url_end) = url_ranges
            .iter()
            .find(|r| i >= r.start && i < r.end)
            .map(|r| r.end)
        {
            i = url_end;
            continue;
        }

        if i + 1 < len && bytes[i] == b'[' && bytes[i + 1] == b'[' {
            let abs_pos = run_offset + i;
            let escaped = abs_pos > 0 && full_content.as_bytes()[abs_pos - 1] == b'\\';
            if !escaped {
                if let Some((span, consumed_end)) = parse_wikilink_at(slice, i, run_offset) {
                    push_plain_span(out, &slice[plain_start..i], style);
                    let display = span
                        .display_text
                        .unwrap_or_else(|| span.target.clone());
                    debug_assert_eq!(span.style, LinkStyle::WikiLink);
                    out.push(RichSpan::WikiLink {
                        target: span.target,
                        display,
                        style,
                    });
                    i = consumed_end;
                    plain_start = i;
                    continue;
                }
            }
        }

        if bytes[i] == b'#' {
            let abs_pos = run_offset + i;
            if is_valid_hashtag_left_boundary(full_content, abs_pos) {
                if let Some((span, consumed_end)) = parse_hashtag_at(slice, i, run_offset) {
                    push_plain_span(out, &slice[plain_start..i], style);
                    debug_assert_eq!(span.style, LinkStyle::Hashtag);
                    out.push(RichSpan::Hashtag {
                        tag: span.target,
                        style,
                    });
                    i = consumed_end;
                    plain_start = i;
                    continue;
                }
            }
        }

        let ch = slice[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }

    if plain_start < len {
        push_plain_span(out, &slice[plain_start..], style);
    }
}
