use super::highlight::{CodeState, Highlighter};
use crate::models::Document;
use crate::views::rich_text::{
    RichAction,
    layout::{CaretSlot, RichLayout, layout_rich_spans, layout_source_line},
};
use mirui::prelude::*;
use mirui::render::font::{FontFaceId, FontManager, FontToken};
use mirui::ui::widgets::LexState;
use std::ops::Range;
use su_core::model::{InlineStyle, RichSpan};
use su_core::parser::{LineMarker, MarkdownLine, RenderedText};

const BLOCK_GAP: Fixed = Fixed::from_int(10);

pub struct Cell {
    pub x: Fixed,
    pub width: Fixed,
    pub layout: RichLayout,
    pub positions: Vec<Range<usize>>,
}

pub struct Row {
    pub y: Fixed,
    pub height: Fixed,
    pub cells: Vec<Cell>,
    pub spec: MarkdownLine,
    pub label: Option<RichLayout>,
    pub raw: Option<String>,
    pub placeholder: bool,
    code_state: CodeState,
    lex_end: LexState,
}

pub enum Hit {
    Text(usize),
    Link(RichAction),
    Task(usize),
    BlockSeparator,
    Append,
}

pub struct Layout {
    pub rows: Vec<Row>,
    pub grips: Vec<i32>,
    pub height: Fixed,
    pub origin: Point,
    pub caret: Option<Rect>,
    pub selection_bounds: Option<Rect>,
    pub generation: u64,
    pub focused: bool,
    pub blink: bool,
    pub blink_start: u64,
    pub width: i32,
    pub size: u16,
    pub faces: Vec<FontFaceId>,
    pub last_click: Option<(usize, u64, u8)>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            rows: vec![],
            grips: vec![],
            height: Fixed::ZERO,
            origin: Point::ZERO,
            caret: None,
            selection_bounds: None,
            generation: 0,
            focused: false,
            blink: true,
            blink_start: 0,
            width: 0,
            size: 0,
            faces: vec![],
            last_click: None,
        }
    }
}

impl Cell {
    /// The parser maps each Unicode scalar to source bytes. A displayed emoji
    /// can span several scalars but has just two possible caret positions.
    fn source_range(&self, slot: &CaretSlot) -> Option<Range<usize>> {
        let positions = self.positions.get(slot.visible_chars.clone())?;
        Some(positions.first()?.start..positions.last()?.end)
    }

    /// One rectangle per visual line, relative to the editor's text origin.
    /// Both the painted highlight and the floating toolbar use these glyphs.
    pub fn selection_rects(&self, range: &Range<usize>, top: Fixed, mut emit: impl FnMut(Rect)) {
        let mut active: Option<Rect> = None;
        let h = self.layout.line_height;
        for slot in &self.layout.caret_slots {
            let Some(pos) = self.source_range(slot) else {
                continue;
            };
            if pos.start >= range.end || pos.end <= range.start {
                continue;
            }
            let y = top + h * slot.line_idx;
            if let Some(prev) = active.as_mut()
                && prev.y == y
            {
                prev.w = self.x + slot.x_end - prev.x;
            } else {
                if let Some(prev) = active {
                    emit(prev);
                }
                active = Some(Rect::new(
                    self.x + slot.x_start,
                    y,
                    slot.x_end - slot.x_start,
                    h,
                ));
            }
        }
        if let Some(area) = active {
            emit(area);
        }
    }

    fn hit(&self, x: Fixed, y: Fixed, interactive: bool) -> Hit {
        let x = x - self.x;
        let l = &self.layout;
        if interactive {
            for hit in &l.hits {
                let rect = hit.rect;
                if x >= rect.x && x <= rect.x + rect.w && y >= rect.y && y <= rect.y + rect.h {
                    return Hit::Link(hit.action.clone());
                }
            }
        }
        let row = (y / l.line_height)
            .floor()
            .to_int()
            .clamp(0, l.line_start_chars.len() as i32 - 1);
        let mut end = self.positions.first().map_or(0, |p| p.start);
        for slot in &l.caret_slots {
            if slot.line_idx != row {
                continue;
            }
            if let Some(pos) = self.source_range(slot) {
                if x < (slot.x_start + slot.x_end) / 2 {
                    return Hit::Text(pos.start);
                }
                end = pos.end;
            }
        }
        Hit::Text(end)
    }

    pub fn caret(&self, offset: usize) -> Rect {
        let l = &self.layout;
        let mut rect = Rect::new(self.x, Fixed::ZERO, Fixed::ONE, l.line_height);
        for slot in &l.caret_slots {
            let Some(range) = self.source_range(slot) else {
                continue;
            };
            rect.y = l.line_height * slot.line_idx;
            if offset <= range.start {
                rect.x = self.x + slot.x_start;
                break;
            }
            rect.x = self.x + slot.x_end;
        }
        rect
    }
}

impl Row {
    fn bottom(&self) -> Fixed {
        self.y + self.height
    }

    /// Earlier edits shift UTF-8 offsets without changing the glyphs on this row.
    /// Keep the measured runs and replace just their source mapping.
    fn reuse_preview(&mut self, line: &MarkdownLine) -> bool {
        let prev = &self.spec;
        let marker_matches = match (prev.marker, line.marker) {
            (
                Some(LineMarker::Task { checked: a, .. }),
                Some(LineMarker::Task { checked: b, .. }),
            ) => a == b,
            (a, b) => a == b,
        };
        if !marker_matches
            || prev.heading != line.heading
            || prev.quote != line.quote
            || prev.indent != line.indent
            || prev.code != line.code
            || prev.table_header != line.table_header
            || prev.source.is_empty() != line.source.is_empty()
            || prev.text.spans != line.text.spans
            || prev.cells.len() != line.cells.len()
            || prev
                .cells
                .iter()
                .zip(&line.cells)
                .any(|(a, b)| a.spans != b.spans)
        {
            return false;
        }
        self.spec.clone_from(line);
        for (i, cell) in self.cells.iter_mut().enumerate() {
            let text = line.cells.get(i).unwrap_or(&line.text);
            cell.positions.clone_from(&text.positions);
        }
        true
    }

    fn build(
        fonts: &FontManager,
        width: Fixed,
        size: u16,
        spec: &MarkdownLine,
        raw: Option<String>,
        placeholder: bool,
        highlighter: &mut Highlighter,
    ) -> Self {
        let code_state = highlighter.state;
        let active = raw.is_some();
        let heading = spec.heading;
        let size = size
            + match heading {
                0 => 0,
                1 => 6,
                2 => 4,
                _ => 2,
            };
        let marker = if active { None } else { spec.marker.as_ref() };
        let checked = matches!(marker, Some(LineMarker::Task { checked: true, .. }));
        let offset = if active {
            0
        } else {
            (spec.indent * 22 + spec.quote * 16) as i32
        };
        let padding = if spec.code { 12 } else { 0 };
        let offset = offset + padding;
        let button = if spec.marker == Some(LineMarker::FenceStart) {
            super::code_block::COPY_SIZE
        } else {
            0
        };
        let width = width - Fixed::from_int(padding + button);
        let x = Fixed::from_int(offset).min((width - Fixed::from_int(40)).max(Fixed::ZERO));
        let label = match marker {
            Some(LineMarker::Bullet) => Some("•".to_string()),
            Some(LineMarker::Ordered(n)) => Some(format!("{n}.")),

            _ => None,
        }
        .map(|s| {
            layout_rich_spans(
                fonts,
                &[RichSpan::Text {
                    text: s,
                    style: Default::default(),
                }],
                size,
                false,
                false,
                false,
                Fixed::from_int(64),
            )
        });
        let mut cells = vec![];
        let mut add = |text: &RenderedText, x: Fixed, w: Fixed| {
            let layout = if spec.code || active {
                let value = match text.spans.first() {
                    Some(RichSpan::Text { text, .. }) => text.as_str(),
                    _ if marker == Some(&LineMarker::FenceStart) => "代码块",
                    _ => "",
                };
                let style = InlineStyle {
                    code: spec.code,
                    bold: heading > 0 || spec.table_header,
                    ..Default::default()
                };
                let kinds = highlighter.highlight(spec, value, active);
                layout_source_line(fonts, value, size, style, w, kinds)
            } else {
                layout_rich_spans(
                    fonts,
                    &text.spans,
                    size,
                    heading > 0 || spec.table_header,
                    placeholder || checked,
                    checked,
                    w,
                )
            };
            cells.push(Cell {
                x,
                width: w,
                layout,
                positions: text.positions.clone(),
            });
        };
        if let Some(text) = &raw {
            add(
                &RenderedText::plain(text, spec.source.start, InlineStyle::default()),
                x,
                width - x,
            );
        } else if placeholder {
            add(
                &RenderedText::plain("继续写作…", spec.source.start, InlineStyle::default()),
                x,
                width - x,
            );
        } else if !spec.cells.is_empty() {
            let w = (width - x) / spec.cells.len() as i32;
            for (idx, cell) in spec.cells.iter().enumerate() {
                add(
                    cell,
                    x + w * idx as i32 + Fixed::from_int(5),
                    (w - Fixed::from_int(10)).max(Fixed::ONE),
                );
            }
        } else {
            add(&spec.text, x, width - x);
        }
        let mut height = cells
            .iter()
            .map(|c| c.layout.height)
            .max()
            .unwrap_or_default()
            + Fixed::from_int(4);
        if !active && !placeholder {
            if marker == Some(&LineMarker::FenceEnd) {
                height = Fixed::from_int(8);
            } else if marker == Some(&LineMarker::TableDivider) {
                height = Fixed::from_int(5);
            } else if spec.is_empty_prose() {
                height = BLOCK_GAP;
            }
        }
        Self {
            y: Fixed::ZERO,
            height,
            cells,
            spec: spec.clone(),
            label,
            raw,
            placeholder,
            code_state,
            lex_end: highlighter.state.lex,
        }
    }
}

impl Layout {
    pub fn refresh(
        &mut self,
        fonts: &FontManager,
        doc: &Document,
        width: i32,
        size: u16,
        focused: bool,
    ) -> bool {
        let faces = [
            FontToken::Default,
            crate::fonts::FONT_BODY_CJK,
            FontToken::Heading,
            crate::fonts::FONT_HEADING_CJK,
            FontToken::Mono,
        ]
        .map(|f| fonts.resolve(f.cache_key()).provider().face_id());
        let changed = self.width != width || self.size != size || self.faces != faces;
        if !changed && self.generation == doc.generation && self.focused == focused {
            return false;
        }
        self.width = width;
        self.size = size;
        self.faces = faces.to_vec();
        self.focused = focused;
        self.generation = doc.generation;
        let current = if doc.appending {
            doc.syntax.lines.len()
        } else {
            doc.line()
        };
        let active = focused.then(|| doc.drag_line.unwrap_or(current));
        let mut old = std::mem::take(&mut self.rows).into_iter().peekable();
        let continuation = doc.continuation_row();
        let count = continuation.map_or(doc.syntax.lines.len(), |idx| idx + 1);
        self.rows.reserve(count);
        let mut y = Fixed::ZERO;
        self.grips.clear();
        let mut blocks = doc.syntax.blocks.iter().peekable();
        let mut cursor = doc.selection.cursor;
        let mut highlighter = Highlighter::default();
        let mut row = |idx: usize, line: &MarkdownLine| {
            highlighter.begin(idx, line, &doc.syntax);
            // Reserve the paragraph break before typing, including during IME composition.
            let is_continuation = Some(idx) == continuation;
            if is_continuation && self.rows.last().is_some_and(|r| !r.spec.is_empty_prose()) {
                y += BLOCK_GAP;
            }
            if blocks.peek().is_some_and(|b| b.start == line.source.start) {
                self.grips.push(y.to_int());
                blocks.next();
            }
            let placeholder = is_continuation && (Some(idx) != active || doc.preedit.is_none());
            let raw = if Some(idx) == active && !placeholder {
                let mut s = doc
                    .buffer
                    .read_str(|text| text[line.source.clone()].to_owned());
                if let Some((preview, at)) = &doc.preedit {
                    let range = doc.selection.range();
                    let a =
                        range.start.clamp(line.source.start, line.source.end) - line.source.start;
                    let b = range.end.clamp(line.source.start, line.source.end) - line.source.start;
                    s.replace_range(a..b, preview);
                    cursor = line.source.start + a + at;
                }
                Some(s)
            } else {
                None
            };
            // Align unchanged rows at both ends when a paste inserts or removes lines.
            let remaining = count - idx;
            let exact = old.peek().is_some_and(|r| r.spec == *line);
            let cached = if !exact && remaining > old.len() {
                None
            } else {
                let skip = if exact {
                    0
                } else {
                    old.len().saturating_sub(remaining)
                };
                old.nth(skip)
            };
            // A changed multiline token invalidates subsequent rows only
            // until the lexer reaches the same state as the previous layout.
            let mut r = cached
                .and_then(|mut prev| {
                    let reusable = !changed
                        && prev.code_state == highlighter.state
                        && prev.raw == raw
                        && prev.placeholder == placeholder
                        && (prev.spec == *line
                            || (raw.is_none() && !placeholder && prev.reuse_preview(line)));
                    reusable.then_some(prev)
                })
                .unwrap_or_else(|| {
                    Row::build(
                        fonts,
                        Fixed::from_int(width),
                        size,
                        line,
                        raw,
                        placeholder,
                        &mut highlighter,
                    )
                });
            highlighter.state.lex = r.lex_end;
            r.y = y;
            y = r.bottom();
            self.rows.push(r);
        };
        for (i, l) in doc.syntax.lines.iter().enumerate() {
            row(i, l);
        }
        if count > doc.syntax.lines.len() {
            let end = doc.buffer.len();
            row(
                doc.syntax.lines.len(),
                &MarkdownLine {
                    source: end..end,
                    ..Default::default()
                },
            );
        }
        self.height = y;
        self.caret = focused.then(|| self.position(current, cursor));
        self.selection_bounds = None;
        if focused && !doc.selection.is_empty() && doc.drag_line.is_none() && doc.preedit.is_none()
        {
            let range = doc.selection.range();
            let first = self
                .rows
                .partition_point(|r| r.spec.source.end <= range.start);
            for row in self.rows[first..]
                .iter()
                .take_while(|r| r.spec.source.start < range.end)
            {
                for cell in &row.cells {
                    cell.selection_rects(&range, row.y + Fixed::from_int(2), |area| {
                        self.selection_bounds =
                            Some(self.selection_bounds.map_or(area, |b| b.union(&area)));
                    });
                }
            }
        }
        true
    }

    pub fn position(&self, index: usize, byte: usize) -> Rect {
        let Some(row) = self.rows.get(index) else {
            return Rect::ZERO;
        };
        let cell = row
            .cells
            .iter()
            .find(|c| c.positions.last().is_some_and(|p| p.end >= byte))
            .unwrap_or_else(|| row.cells.last().unwrap());
        let mut rect = cell.caret(byte);
        rect.y += row.y + Fixed::from_int(2);
        rect
    }

    fn row_at(&self, y: Fixed) -> Option<&Row> {
        let i = self.rows.partition_point(|r| r.bottom() <= y);
        self.rows.get(i).or_else(|| self.rows.last())
    }

    /// None denotes the continuation below the last line.
    pub fn vertical_offset(&self, x: Fixed, mut y: Fixed, up: bool) -> Option<usize> {
        while y >= Fixed::ZERO && y < self.height {
            let row = self.row_at(y)?;
            // The gap before the continuation has no source row to step over.
            if up && y < row.y {
                y = row.y - BLOCK_GAP - Fixed::ONE;
                continue;
            }
            match row.spec.marker {
                Some(LineMarker::BlockSeparator) => {}
                Some(LineMarker::FenceEnd) if row.raw.is_none() => {}
                _ if row.placeholder && !up => return None,
                _ => break,
            }
            y = if up {
                row.y - Fixed::from_int(3)
            } else {
                row.bottom() + Fixed::from_int(3)
            };
        }
        Some(self.offset(x, y))
    }

    pub fn hit(&self, x: Fixed, y: Fixed, interactive: bool) -> Hit {
        let Some(row) = self.row_at(y) else {
            return Hit::Text(0);
        };
        if interactive && (y < row.y || row.spec.marker == Some(LineMarker::BlockSeparator)) {
            return Hit::BlockSeparator;
        }
        if row.placeholder {
            return if interactive {
                Hit::Append
            } else {
                Hit::Text(row.spec.source.start)
            };
        }
        let cell = row
            .cells
            .iter()
            .rev()
            .find(|c| c.x <= x)
            .unwrap_or(&row.cells[0]);
        if interactive
            && row.raw.is_none()
            && x < cell.x
            && x >= cell.x - Fixed::from_int(22)
            && let Some(LineMarker::Task { byte, .. }) = row.spec.marker
        {
            return Hit::Task(byte);
        }
        if row.raw.is_none()
            && matches!(
                row.spec.marker,
                Some(LineMarker::FenceStart | LineMarker::FenceEnd)
            )
            && cell.positions.is_empty()
        {
            return Hit::Text(row.spec.source.end);
        }
        if cell.positions.is_empty() {
            let origin = row
                .cells
                .iter()
                .zip(&row.spec.cells)
                .find(|(c, _)| c.x == cell.x)
                .map_or(row.spec.source.start, |(_, source)| source.start);
            return Hit::Text(origin);
        }
        cell.hit(x, y - row.y - Fixed::from_int(2), interactive)
    }

    pub fn offset(&self, x: Fixed, y: Fixed) -> usize {
        let Hit::Text(pos) = self.hit(x, y, false) else {
            unreachable!()
        };
        pos
    }

    pub fn block_rows(&self, block: &Range<usize>) -> Range<usize> {
        let start = self
            .rows
            .partition_point(|row| row.spec.source.start < block.start);
        let end = self
            .rows
            .partition_point(|row| row.spec.source.start < block.end);
        start..end
    }

    /// Keep the original wrapping, but let short text lift on a compact card.
    pub fn preview_width(&self, block: &Range<usize>) -> Fixed {
        let full = Fixed::from_int(self.width);
        let mut width = Fixed::from_int(112);
        for row in &self.rows[self.block_rows(block)] {
            if !row.spec.cells.is_empty() || row.spec.marker == Some(LineMarker::Rule) {
                return full;
            }
            for cell in &row.cells {
                let right = cell
                    .layout
                    .caret_slots
                    .iter()
                    .map(|s| s.x_end)
                    .max()
                    .unwrap_or_default();
                width = width.max(cell.x + right + Fixed::from_int(8));
            }
        }
        width.min(full)
    }

    pub fn block_bounds(&self, block: &Range<usize>) -> Range<Fixed> {
        let rows = &self.rows[self.block_rows(block)];
        let top = rows.first().map_or(self.height, |r| r.y);
        let bottom = rows.last().map_or(top, Row::bottom);
        top..bottom
    }

    pub fn drop_slot(&self, doc: &Document, y: Fixed) -> usize {
        doc.syntax.blocks.partition_point(|block| {
            let bounds = self.block_bounds(block);
            y - self.origin.y > bounds.start + (bounds.end - bounds.start) / 2
        })
    }

    pub fn drop_y(&self, doc: &Document, slot: usize) -> Fixed {
        let blocks = &doc.syntax.blocks;
        let after = slot
            .checked_sub(1)
            .and_then(|i| blocks.get(i))
            .map(|b| self.block_bounds(b).end);
        let before = blocks.get(slot).map(|b| self.block_bounds(b).start);
        let y = match (after, before) {
            (Some(a), Some(b)) => a + (b - a) / 2,
            (Some(y), _) | (_, Some(y)) => y,
            _ => Fixed::ZERO,
        };
        y.max(Fixed::ONE).min(self.height - Fixed::ONE)
    }

    pub fn block_at(&self, doc: &Document, y: Fixed) -> Option<usize> {
        let offset = self.row_at(y)?.spec.source.start;
        let blocks = &doc.syntax.blocks;
        let index = blocks.partition_point(|block| block.end <= offset);
        blocks.get(index)?.contains(&offset).then_some(index)
    }
}
