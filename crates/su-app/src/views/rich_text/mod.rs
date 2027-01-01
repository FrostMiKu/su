pub(crate) mod layout;

use std::cell::RefCell;
use std::rc::Rc;

use mirui::prelude::*;
use mirui::render::command::DrawCommand;
use mirui::render::font::FontManager;
use mirui::ui::{FontSize, Style};
use su_core::model::RichSpan;

pub use layout::RichAction;

use layout::{RichLayout, layout_rich_spans};

#[derive(Default)]
pub struct RichParagraphState {
    layout: Option<RichLayout>,
    measured_height_px: Option<i32>,
    applied_height_px: Option<i32>,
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

    /// Measured layout height from the most recent paint pass.
    #[cfg(test)]
    pub fn laid_out_height(&self) -> Option<Fixed> {
        self.state.borrow().layout.as_ref().map(|l| l.height)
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
    let width_px = rect.w.to_int().max(80);
    let effective_font_size = styles
        .get(node)
        .and_then(resolve_style_font_size)
        .unwrap_or(rich.font_size);

    let mut state = rich.state.borrow_mut();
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
    draw_layout(paint, &theme, layout, rect);
}

pub(crate) fn draw_layout(
    paint: &mut mirui::ui::view::PaintCtx<'_>,
    theme: &Theme,
    layout: &RichLayout,
    rect: Rect,
) {
    let transform = paint.transform();
    let ui_state = paint.state();
    let clip = paint.clip();

    // 1. Background pills for WikiLinks, Hashtags, and Inline Code
    for pill in &layout.pills {
        let color = pill.bg.resolve_in(theme, ui_state);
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
        let pos = Point::new(rect.x + run.x, rect.y + run.y);
        if crate::fonts::emoji::paint_run(paint, pos, &run.font, &run.glyphs) {
            continue;
        }
        let color = run.color.resolve_in(theme, ui_state);
        paint.draw_clipped(
            &DrawCommand::GlyphRun {
                pos,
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
        let color = deco.color.resolve_in(theme, ui_state);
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
        if let Some(target_size) = resolve_style_font_size(&style)
            && rich.font_size != target_size
        {
            rich.font_size = target_size;
            let mut state = rich.state.borrow_mut();
            state.applied_height_px = None;
        }
        let mut state = rich.state.borrow_mut();
        if let Some(measured_h) = state.measured_height_px
            && state.applied_height_px != Some(measured_h)
        {
            style.layout.height = Dimension::px(measured_h);
            state.applied_height_px = Some(measured_h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::build_font_manager;
    use su_core::parser::MarkdownDocument;

    #[test]
    fn rich_layout_wraps_styles_and_hit_tests_inline_links() {
        let fm = build_font_manager();
        let doc = MarkdownDocument::parse(
            "今天和 **[[老王|王哥]]** 讨论了 `RichParagraph` 与 ~~旧方案~~ #工作/架构，效果非常自然。",
        );
        let spans = &doc.lines[0].text.spans;

        let layout = layout_rich_spans(&fm, spans, 15, false, false, false, Fixed::from_int(320));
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

        assert_eq!(layout.hits[0].action, RichAction::OpenPage("老王".into()));
        assert_eq!(
            layout.hits[1].action,
            RichAction::OpenPage("工作/架构".into())
        );
    }
}
