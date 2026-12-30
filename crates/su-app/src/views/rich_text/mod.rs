mod caret;
mod layout;

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use mirui::prelude::*;
use mirui::render::command::DrawCommand;
use mirui::render::font::FontManager;
use mirui::ui::{FontSize, Style};
use su_core::model::RichSpan;

pub use caret::{LocatedMarkdownBlock, locate_markdown_blocks, map_visible_char_to_raw_byte};
pub use layout::{RichAction, estimate_rich_height};

use layout::{RichLayout, layout_rich_spans};

pub struct RichParagraphState {
    layout: Option<RichLayout>,
    last_screen_origin: Point,
    measured_height_px: Option<i32>,
    applied_height_px: Option<i32>,
}

impl Default for RichParagraphState {
    fn default() -> Self {
        Self {
            layout: None,
            last_screen_origin: Point {
                x: Fixed::ZERO,
                y: Fixed::ZERO,
            },
            measured_height_px: None,
            applied_height_px: None,
        }
    }
}

/// Custom inline-rich-text component supporting natural CJK + Latin wrapping,
/// styled spans (bold, italic, strikethrough, inline code), inline highlights for
/// `[[WikiLink]]` and `#hashtag` links, and per-span tap hit testing.
#[mirui::component]
#[derive(Clone)]
pub struct RichParagraph {
    pub spans: Vec<RichSpan>,
    pub font_size: u16,
    pub base_bold: bool,
    pub muted: bool,
    pub strikethrough: bool,
    pub state: Rc<RefCell<RichParagraphState>>,
}

impl RichParagraph {
    pub fn new(
        spans: Vec<RichSpan>,
        font_size: u16,
        base_bold: bool,
        muted: bool,
        strikethrough: bool,
    ) -> Self {
        Self {
            spans,
            font_size,
            base_bold,
            muted,
            strikethrough,
            state: Rc::new(RefCell::new(RichParagraphState::default())),
        }
    }

    #[cfg(test)]
    pub(crate) fn install_test_layout(&self, layout: RichLayout, origin: Point) {
        let mut st = self.state.borrow_mut();
        st.measured_height_px = Some(layout.height.to_f32().ceil() as i32);
        st.layout = Some(layout);
        st.last_screen_origin = origin;
    }

    /// Logical screen origin recorded on the most recent paint pass.
    #[cfg(test)]
    pub fn screen_origin(&self) -> Point {
        self.state.borrow().last_screen_origin
    }

    /// Font size used in the most recent glyph layout pass.
    #[cfg(test)]
    pub fn laid_out_font_size(&self) -> Option<u16> {
        self.state.borrow().layout.as_ref().map(|l| l.font_size)
    }

    /// Measured layout height from the most recent paint pass.
    #[cfg(test)]
    pub fn laid_out_height(&self) -> Option<Fixed> {
        self.state.borrow().layout.as_ref().map(|l| l.height)
    }

    /// Hit-test a logical surface-space tap `(x, y)` against laid-out inline links/tags.
    pub fn hit_test(&self, tap_x: Fixed, tap_y: Fixed) -> Option<RichAction> {
        let state = self.state.borrow();
        let layout = state.layout.as_ref()?;
        let local_x = tap_x - state.last_screen_origin.x;
        let local_y = tap_y - state.last_screen_origin.y;
        for region in &layout.hits {
            if local_x >= region.rect.x
                && local_x <= region.rect.x + region.rect.w
                && local_y >= region.rect.y
                && local_y <= region.rect.y + region.rect.h
            {
                return Some(region.action.clone());
            }
        }
        None
    }

    /// Map a logical surface-space tap `(tap_x, tap_y)` to the nearest UTF-8 byte offset
    /// in `raw_markdown` when this paragraph spans the entire raw block.
    #[cfg(test)]
    pub fn caret_byte_at(&self, tap_x: Fixed, tap_y: Fixed, raw_markdown: &str) -> usize {
        self.caret_byte_at_range(tap_x, tap_y, raw_markdown, 0..raw_markdown.len())
    }

    /// Map a logical surface-space tap `(tap_x, tap_y)` to the nearest UTF-8 byte offset
    /// within `source_range` of `raw_markdown`.
    pub fn caret_byte_at_range(
        &self,
        tap_x: Fixed,
        tap_y: Fixed,
        raw_markdown: &str,
        source_range: Range<usize>,
    ) -> usize {
        let start = source_range.start.min(raw_markdown.len());
        let end = source_range.end.min(raw_markdown.len()).max(start);
        if !raw_markdown.is_char_boundary(start) || !raw_markdown.is_char_boundary(end) {
            return end;
        }
        let sub_raw = &raw_markdown[start..end];

        let state = self.state.borrow();
        let Some(layout) = state.layout.as_ref() else {
            return end;
        };
        if layout.line_height <= Fixed::ZERO {
            return end;
        }
        let local_x = tap_x - state.last_screen_origin.x;
        let local_y = (tap_y - state.last_screen_origin.y).max(Fixed::ZERO);

        let max_line = layout
            .line_start_chars
            .len()
            .saturating_sub(1)
            .max(
                layout
                    .caret_slots
                    .iter()
                    .map(|s| s.line_idx as usize)
                    .max()
                    .unwrap_or(0),
            ) as i32;
        let raw_line = (local_y.to_f32() / layout.line_height.to_f32().max(1.0)).floor() as i32;
        let target_line = raw_line.clamp(0, max_line);

        let mut line_slots = layout
            .caret_slots
            .iter()
            .filter(|s| s.line_idx == target_line);

        let chosen_char = if let Some(first) = line_slots.next() {
            let mut chosen = first.visible_char_idx;
            if local_x > first.x_start {
                for slot in std::iter::once(first).chain(line_slots) {
                    let mid = (slot.x_start + slot.x_end) / 2;
                    if local_x < mid {
                        chosen = slot.visible_char_idx;
                        break;
                    }
                    chosen = slot.visible_char_idx + 1;
                }
            }
            chosen
        } else {
            layout
                .line_start_chars
                .get(target_line as usize)
                .copied()
                .unwrap_or_else(|| layout.visible_text.chars().count())
        };

        start + map_visible_char_to_raw_byte(&layout.visible_text, chosen_char, sub_raw)
    }
}

fn resolve_style_font_size(style: &Style) -> Option<u16> {
    match style.font_size {
        FontSize::Pixels(size) if size > 0 => Some(size),
        _ => None,
    }
}

#[mirui::view(
    component = RichParagraph,
    name = "RichParagraph",
    priority = 80,
    invalidation = Layout
)]
pub fn rich_paragraph_render(
    node: entity!(),
    rich: component!(),
    styles: query!(Style),
    fonts: res!(optional FontManager),
    theme: res!(Theme),
    paint: paint!(),
) {
    let Some(manager) = fonts else {
        return;
    };

    let rect = paint.rect();
    let transform = paint.transform();
    let width_px = rect.w.to_int().max(80);
    let effective_font_size = styles
        .get(node)
        .and_then(|s| resolve_style_font_size(&s))
        .unwrap_or(rich.font_size);

    let mut state = rich.state.borrow_mut();
    state.last_screen_origin = transform.apply_point(Point {
        x: rect.x,
        y: rect.y,
    });

    let current_default_face = manager
        .resolve(FontToken::Default.cache_key())
        .provider()
        .face_id();
    let current_fallback_face = manager
        .resolve(crate::fonts::FONT_BODY_CJK.cache_key())
        .provider()
        .face_id();
    let current_heading_face = manager
        .resolve(FontToken::Heading.cache_key())
        .provider()
        .face_id();
    let current_heading_cjk_face = manager
        .resolve(crate::fonts::FONT_HEADING_CJK.cache_key())
        .provider()
        .face_id();
    let needs_layout = state.layout.as_ref().is_none_or(|l| {
        (l.width_px - width_px).abs() > 1
            || l.font_size != effective_font_size
            || l.default_face_id != current_default_face
            || l.fallback_face_id != current_fallback_face
            || l.heading_face_id != current_heading_face
            || l.heading_cjk_face_id != current_heading_cjk_face
    });
    if needs_layout {
        let laid = layout_rich_spans(
            &manager,
            &rich.spans,
            effective_font_size,
            rich.base_bold,
            rich.muted,
            rich.strikethrough,
            rect.w,
        );
        state.measured_height_px = Some(laid.height.to_f32().ceil() as i32);
        state.layout = Some(laid);
    }

    let Some(layout) = state.layout.as_ref() else {
        return;
    };
    let ui_state = paint.state();
    let clip = paint.clip();

    // 1. Background pills for WikiLinks, Hashtags, and Inline Code
    for pill in &layout.pills {
        let color = pill.bg.resolve_in(&theme, ui_state);
        paint.draw_clipped(
            &DrawCommand::Fill {
                area: Rect {
                    x: rect.x + pill.rect.x,
                    y: rect.y + pill.rect.y,
                    w: pill.rect.w,
                    h: pill.rect.h,
                },
                transform,
                quad: paint.quad(),
                color,
                radius: pill.radius,
                opa: 255,
            },
            clip,
        );
    }

    // 2. Positioned glyph runs with exact baseline alignment
    for run in &layout.runs {
        if run.glyphs.is_empty() {
            continue;
        }
        let color = run.color.resolve_in(&theme, ui_state);
        paint.draw_clipped(
            &DrawCommand::GlyphRun {
                pos: Point {
                    x: rect.x + run.x,
                    y: rect.y + run.y,
                },
                transform,
                glyphs: &run.glyphs,
                font: &run.font,
                color,
                opa: 255,
                style: run.glyph_style,
            },
            clip,
        );
    }

    // 3. Strikethrough decorations
    for deco in &layout.decorations {
        let color = deco.color.resolve_in(&theme, ui_state);
        paint.draw_clipped(
            &DrawCommand::Line {
                p1: Point {
                    x: rect.x + deco.p1.x,
                    y: rect.y + deco.p1.y,
                },
                p2: Point {
                    x: rect.x + deco.p2.x,
                    y: rect.y + deco.p2.y,
                },
                transform,
                color,
                width: deco.width,
                opa: 255,
            },
            clip,
        );
    }
}

/// Synchronizes each `RichParagraph`'s effective font size and exact measured glyph height
/// back to its layout `Style` whenever the rendered width or reactive font size changes.
#[system(order = Normal)]
pub fn sync_rich_paragraph_heights(rows: query!(mut Style, mut RichParagraph)) {
    for (mut style, mut rich) in rows {
        if let Some(target_size) = resolve_style_font_size(&style) {
            if rich.font_size != target_size {
                rich.font_size = target_size;
                let mut state = rich.state.borrow_mut();
                state.applied_height_px = None;
            }
        }
        let mut state = rich.state.borrow_mut();
        if let Some(measured_h) = state.measured_height_px {
            if state.applied_height_px != Some(measured_h) {
                style.layout.height = Dimension::px(measured_h);
                state.applied_height_px = Some(measured_h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::build_font_manager;
    use su_core::model::MarkdownBlock;
    use su_core::parser::parse_markdown_blocks;

    #[test]
    fn rich_layout_wraps_styles_and_hit_tests_inline_links() {
        let fm = build_font_manager();
        let blocks = parse_markdown_blocks(
            "今天和 **[[老王|王哥]]** 讨论了 `RichParagraph` 与 ~~旧方案~~ #工作/架构，效果非常自然。",
        );
        let spans = match blocks.into_iter().next() {
            Some(MarkdownBlock::Paragraph { spans }) => spans,
            other => panic!("expected Paragraph, got {other:?}"),
        };

        let layout = layout_rich_spans(&fm, &spans, 15, false, false, false, Fixed::from_int(320));
        assert!(
            layout.height > Fixed::from_int(30),
            "should wrap across multiple lines"
        );
        assert_eq!(
            layout.pills.len(),
            2,
            "only WikiLink and InlineCode should render background fills; Hashtag renders as plain blue link text"
        );
        assert!(
            layout
                .runs
                .iter()
                .any(|r| r.color == crate::theme::tokens::LINK_FG.into()),
            "WikiLink and Hashtag should render in primary link blue"
        );
        assert!(
            !layout.decorations.is_empty(),
            "strikethrough should produce line decoration"
        );
        assert_eq!(
            layout.hits.len(),
            2,
            "WikiLink and Hashtag should be clickable"
        );

        let rich = RichParagraph::new(spans, 15, false, false, false);
        let origin = Point {
            x: Fixed::from_int(100),
            y: Fixed::from_int(200),
        };
        let first_hit_rect = layout.hits[0].rect;
        let second_hit_rect = layout.hits[1].rect;
        rich.install_test_layout(layout, origin);

        let tap_first_x = origin.x + first_hit_rect.x + first_hit_rect.w / 2;
        let tap_first_y = origin.y + first_hit_rect.y + first_hit_rect.h / 2;
        assert_eq!(
            rich.hit_test(tap_first_x, tap_first_y),
            Some(RichAction::OpenPage("老王".to_string()))
        );

        let tap_second_x = origin.x + second_hit_rect.x + second_hit_rect.w / 2;
        let tap_second_y = origin.y + second_hit_rect.y + second_hit_rect.h / 2;
        assert_eq!(
            rich.hit_test(tap_second_x, tap_second_y),
            Some(RichAction::OpenPage("工作/架构".to_string()))
        );

        // Tapping outside any pill returns None (entering inline block edit mode)
        assert_eq!(
            rich.hit_test(origin.x + Fixed::from_int(2), origin.y + Fixed::from_int(2)),
            None
        );

        // Tapping near the start of the line places caret at byte 0 instead of end of block
        let raw =
            "今天和 **[[老王|王哥]]** 讨论了 `RichParagraph` 与 ~~旧方案~~ #工作/架构，效果非常自然。";
        let start_byte =
            rich.caret_byte_at(origin.x + Fixed::from_int(2), origin.y + Fixed::from_int(8), raw);
        assert!(
            start_byte < "今天和".len(),
            "tapping near line start should place caret near start, got {start_byte}"
        );
    }
}
