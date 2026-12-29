use std::cell::RefCell;
use std::rc::Rc;

use su_core::model::{InlineStyle, RichSpan};
use mirui::prelude::*;
use mirui::render::command::DrawCommand;
use mirui::render::font::{Font, FontFaceId, FontManager, FontToken};
use mirui::render::text_style::{GlyphStyle, UnderlineStyle};
use mirui::text::{FlowPoint, PositionedGlyph};
use mirui::ui::Style;

use crate::fonts::{FONT_BOLD, FONT_BOLD_CJK, FONT_ITALIC};
use crate::theme::tokens;

/// Semantic action triggered when tapping an interactive inline span inside `RichParagraph`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RichAction {
    OpenPage(String),
}

#[derive(Clone, Debug)]
struct HitRegion {
    rect: Rect,
    action: RichAction,
}

#[derive(Clone, Debug)]
struct InlinePill {
    rect: Rect,
    bg: ThemedColor,
    radius: Fixed,
}

#[derive(Clone, Debug)]
struct InlineDecoration {
    p1: Point,
    p2: Point,
    color: ThemedColor,
    width: Fixed,
}

#[derive(Clone)]
struct StyledGlyphRun {
    x: Fixed,
    y: Fixed,
    font: Font,
    color: ThemedColor,
    glyph_style: GlyphStyle,
    glyphs: Vec<PositionedGlyph>,
}

#[derive(Clone, Copy, Debug)]
struct CaretSlot {
    line_idx: i32,
    x_start: Fixed,
    x_end: Fixed,
    visible_char_idx: usize,
}

#[derive(Clone)]
struct RichLayout {
    width_px: i32,
    font_size: u16,
    line_height: Fixed,
    height: Fixed,
    pills: Vec<InlinePill>,
    runs: Vec<StyledGlyphRun>,
    decorations: Vec<InlineDecoration>,
    hits: Vec<HitRegion>,
    caret_slots: Vec<CaretSlot>,
    visible_text: String,
}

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
/// styled spans (bold, italic, strikethrough, inline code), pill highlights for
/// `[[WikiLink]]` and `#hashtag`, and per-span tap hit testing.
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
    /// in `raw_markdown` so entering inline edit places the caret right where the user clicked.
    pub fn caret_byte_at(&self, tap_x: Fixed, tap_y: Fixed, raw_markdown: &str) -> usize {
        let state = self.state.borrow();
        let Some(layout) = state.layout.as_ref() else {
            return raw_markdown.len();
        };
        if layout.caret_slots.is_empty() || layout.line_height <= Fixed::ZERO {
            return raw_markdown.len();
        }
        let local_x = tap_x - state.last_screen_origin.x;
        let local_y = (tap_y - state.last_screen_origin.y).max(Fixed::ZERO);

        let max_line = layout
            .caret_slots
            .iter()
            .map(|s| s.line_idx)
            .max()
            .unwrap_or(0);
        let raw_line = (local_y.to_f32() / layout.line_height.to_f32().max(1.0)).floor() as i32;
        let target_line = raw_line.clamp(0, max_line);

        let mut line_slots = layout
            .caret_slots
            .iter()
            .filter(|s| s.line_idx == target_line);
        let Some(first) = line_slots.next() else {
            return raw_markdown.len();
        };

        let mut chosen_char = first.visible_char_idx;
        if local_x <= first.x_start {
            chosen_char = first.visible_char_idx;
        } else {
            let mut placed = false;
            for slot in std::iter::once(first).chain(line_slots) {
                let mid = (slot.x_start + slot.x_end) / 2;
                if local_x < mid {
                    chosen_char = slot.visible_char_idx;
                    placed = true;
                    break;
                }
                chosen_char = slot.visible_char_idx + 1;
            }
            let _ = placed;
        }

        map_visible_char_to_raw_byte(&layout.visible_text, chosen_char, raw_markdown)
    }
}

/// Align `visible_char_idx` (in rendered plain text) to the corresponding UTF-8 byte offset
/// in `raw_markdown`, naturally skipping Markdown syntax prefixes/markers (`## `, `- [ ] `, `**`, `[[`, etc.).
fn map_visible_char_to_raw_byte(visible: &str, visible_char_idx: usize, raw: &str) -> usize {
    if visible_char_idx == 0 {
        // Land right after leading block syntax markers (e.g. "## ", "- [ ] ", "> ") if present
        if let Some(first_vis) = visible.chars().next() {
            if let Some(byte_pos) = raw.find(first_vis) {
                return byte_pos;
            }
        }
        return 0;
    }

    let mut raw_iter = raw.char_indices().peekable();
    let mut last_matched_end = 0usize;

    for (v_idx, v_ch) in visible.chars().enumerate() {
        if v_idx >= visible_char_idx {
            break;
        }
        while let Some(&(b_pos, r_ch)) = raw_iter.peek() {
            raw_iter.next();
            if r_ch == v_ch {
                last_matched_end = b_pos + r_ch.len_utf8();
                break;
            }
        }
    }

    last_matched_end.min(raw.len())
}

/// Estimate initial paragraph height before the first paint pass measures exact glyph layout.
pub fn estimate_rich_height(spans: &[RichSpan], font_size: u16, approx_width_px: i32) -> i32 {
    let f = f32::from(font_size.max(11));
    let line_h = (f * 1.58).ceil() as i32;
    let width = approx_width_px.max(120) as f32;
    let mut lines = 1i32;
    let mut cursor_x = 0.0f32;

    for span in spans {
        let (text, extra_pad) = match span {
            RichSpan::Text { text, style } => {
                (text.as_str(), if style.code { 10.0 } else { 0.0 })
            }
            RichSpan::WikiLink { display, .. } => (display.as_str(), 12.0),
            RichSpan::Hashtag { tag, .. } => (tag.as_str(), 14.0 + f * 0.6),
        };
        cursor_x += extra_pad;
        for ch in text.chars() {
            if ch == '\n' {
                lines += 1;
                cursor_x = 0.0;
                continue;
            }
            let adv = if ch.is_ascii() { f * 0.56 } else { f * 1.02 };
            if cursor_x + adv > width && cursor_x > 0.0 {
                lines += 1;
                cursor_x = adv;
            } else {
                cursor_x += adv;
            }
        }
    }

    (lines * line_h).max(line_h)
}

#[derive(Clone)]
enum AtomKind {
    Newline,
    Text {
        text: String,
        style: InlineStyle,
        color: ThemedColor,
        pill_bg: Option<(ThemedColor, Fixed)>,
        action: Option<RichAction>,
    },
}

struct MeasuredGlyph {
    ch: char,
    font: Font,
    face_id: FontFaceId,
    glyph_id: mirui::render::font::GlyphId,
    advance: Fixed,
    ascender: Fixed,
}

fn resolve_char_font(
    manager: &FontManager,
    ch: char,
    style: InlineStyle,
    base_bold: bool,
    font_size: u16,
) -> Option<(Font, mirui::render::font::GlyphId)> {
    let bold = style.bold || base_bold;
    let target_size = if style.code {
        font_size.saturating_sub(2).max(11)
    } else {
        font_size
    };

    let candidates: &[FontToken] = if style.code {
        &[FontToken::Mono, FontToken::FALLBACK, FontToken::Default]
    } else if bold {
        &[FONT_BOLD, FONT_BOLD_CJK, FontToken::FALLBACK, FontToken::Default]
    } else if style.italic {
        &[FONT_ITALIC, FontToken::FALLBACK, FontToken::Default]
    } else {
        &[FontToken::Default, FontToken::FALLBACK]
    };

    for token in candidates {
        let resolved = manager.resolve(token.cache_key());
        if let Some(gid) = resolved.map_char(ch) {
            let mut font = resolved.as_ref().clone();
            font.size = target_size;
            return Some((font, gid));
        }
    }
    None
}

fn measure_text_glyphs(
    manager: &FontManager,
    text: &str,
    style: InlineStyle,
    base_bold: bool,
    font_size: u16,
) -> (Vec<MeasuredGlyph>, Fixed) {
    let mut glyphs = Vec::with_capacity(text.len());
    let mut total_w = Fixed::ZERO;
    let mut prev: Option<(FontFaceId, mirui::render::font::GlyphId)> = None;

    for ch in text.chars() {
        let Some((font, gid)) = resolve_char_font(manager, ch, style, base_bold, font_size) else {
            prev = None;
            continue;
        };
        let face_id = font.provider().face_id();
        let kern = if let Some((prev_face, prev_gid)) = prev {
            if prev_face == face_id {
                font.provider().pair_kerning(prev_gid, gid, font.size)
            } else {
                Fixed::ZERO
            }
        } else {
            Fixed::ZERO
        };
        let adv = font
            .glyph_advance(gid, font.size)
            .unwrap_or(Fixed::ZERO)
            + kern;
        let ascender = font.metrics(font.size).ascender;
        total_w += adv;
        glyphs.push(MeasuredGlyph {
            ch,
            font,
            face_id,
            glyph_id: gid,
            advance: adv,
            ascender,
        });
        prev = Some((face_id, gid));
    }

    (glyphs, total_w)
}

fn tokenize_into_atoms(
    spans: &[RichSpan],
    muted: bool,
    force_strike: bool,
) -> Vec<AtomKind> {
    let mut atoms = Vec::new();
    for span in spans {
        match span {
            RichSpan::WikiLink {
                target,
                display,
                style,
            } => {
                let mut eff_style = *style;
                eff_style.strikethrough |= force_strike;
                atoms.push(AtomKind::Text {
                    text: display.clone(),
                    style: eff_style,
                    color: if muted {
                        ColorToken::OnSurfaceVariant.into()
                    } else {
                        tokens::LINK_FG.into()
                    },
                    pill_bg: Some((tokens::LINK_BG.into(), Fixed::from_int(5))),
                    action: Some(RichAction::OpenPage(target.clone())),
                });
            }
            RichSpan::Hashtag { tag, style } => {
                let mut eff_style = *style;
                eff_style.strikethrough |= force_strike;
                atoms.push(AtomKind::Text {
                    text: format!("#{tag}"),
                    style: eff_style,
                    color: if muted {
                        ColorToken::OnSurfaceVariant.into()
                    } else {
                        tokens::TAG_FG.into()
                    },
                    pill_bg: Some((tokens::TAG_BG.into(), Fixed::from_int(10))),
                    action: Some(RichAction::OpenPage(tag.clone())),
                });
            }
            RichSpan::Text { text, style } => {
                let mut eff_style = *style;
                eff_style.strikethrough |= force_strike;
                if eff_style.code {
                    atoms.push(AtomKind::Text {
                        text: text.clone(),
                        style: eff_style,
                        color: if muted {
                            ColorToken::OnSurfaceVariant.into()
                        } else {
                            tokens::CODE_FG.into()
                        },
                        pill_bg: Some((tokens::CODE_BG.into(), Fixed::from_int(4))),
                        action: None,
                    });
                } else {
                    let color: ThemedColor = if muted || eff_style.strikethrough {
                        ColorToken::OnSurfaceVariant.into()
                    } else {
                        ColorToken::OnSurface.into()
                    };
                    split_prose_atoms(text, eff_style, color, &mut atoms);
                }
            }
        }
    }
    atoms
}

fn split_prose_atoms(
    text: &str,
    style: InlineStyle,
    color: ThemedColor,
    out: &mut Vec<AtomKind>,
) {
    let mut ascii_word = String::new();
    let flush_word = |buf: &mut String, out: &mut Vec<AtomKind>| {
        if !buf.is_empty() {
            out.push(AtomKind::Text {
                text: std::mem::take(buf),
                style,
                color,
                pill_bg: None,
                action: None,
            });
        }
    };

    for ch in text.chars() {
        if ch == '\n' {
            flush_word(&mut ascii_word, out);
            out.push(AtomKind::Newline);
        } else if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '\'' | '.' | '/' | ':') {
            ascii_word.push(ch);
        } else {
            flush_word(&mut ascii_word, out);
            out.push(AtomKind::Text {
                text: ch.to_string(),
                style,
                color,
                pill_bg: None,
                action: None,
            });
        }
    }
    flush_word(&mut ascii_word, out);
}

fn layout_rich_spans(
    manager: &FontManager,
    spans: &[RichSpan],
    font_size: u16,
    base_bold: bool,
    muted: bool,
    force_strike: bool,
    max_width: Fixed,
) -> RichLayout {
    let base_font = manager.resolve(if base_bold {
        FONT_BOLD.cache_key()
    } else {
        FontToken::Default.cache_key()
    });
    let base_metrics = base_font.metrics(font_size);
    let line_height = base_metrics
        .line_height
        .max(Fixed::from_f32(f32::from(font_size.max(11)) * 1.58));
    let text_span_h = base_metrics.ascender - base_metrics.descender;
    let vertical_pad = ((line_height - text_span_h) / 2).max(Fixed::ZERO);
    let line_baseline_offset = vertical_pad + base_metrics.ascender;
    let strike_offset = line_baseline_offset - Fixed::from_f32(f32::from(font_size) * 0.32);

    let max_w = max_width.max(Fixed::from_int(80));
    let pill_pad_x = Fixed::from_int(5);
    let pill_margin_x = Fixed::from_int(2);
    let pill_pad_y = Fixed::from_int(2);
    let pill_h = (line_height - pill_pad_y * 2).max(Fixed::from_int(16));

    let atoms = tokenize_into_atoms(spans, muted, force_strike);

    let mut pills = Vec::new();
    let mut runs: Vec<StyledGlyphRun> = Vec::new();
    let mut decorations = Vec::new();
    let mut hits = Vec::new();
    let mut caret_slots = Vec::new();
    let mut visible_text = String::new();
    let mut visible_char_count = 0usize;

    let mut line_idx = 0i32;
    let mut cursor_x = Fixed::ZERO;

    for atom in atoms {
        match atom {
            AtomKind::Newline => {
                line_idx += 1;
                cursor_x = Fixed::ZERO;
            }
            AtomKind::Text {
                text,
                style,
                color,
                pill_bg,
                action,
            } => {
                // Skip leading ASCII space at start of a wrapped line
                if pill_bg.is_none() && cursor_x == Fixed::ZERO && text == " " {
                    continue;
                }

                let (glyphs, text_w) =
                    measure_text_glyphs(manager, &text, style, base_bold, font_size);
                if glyphs.is_empty() {
                    continue;
                }

                let has_pill = pill_bg.is_some();
                let total_atom_w = if has_pill {
                    text_w + pill_pad_x * 2 + pill_margin_x * 2
                } else {
                    text_w
                };

                // Whole-atom wrap when it fits on a fresh line
                if cursor_x > Fixed::ZERO && cursor_x + total_atom_w > max_w && total_atom_w <= max_w
                {
                    line_idx += 1;
                    cursor_x = Fixed::ZERO;
                }

                // Place glyphs, wrapping mid-atom only if an individual atom exceeds line width
                let mut seg_start = 0usize;
                while seg_start < glyphs.len() {
                    if cursor_x > Fixed::ZERO {
                        let first_need = glyphs[seg_start].advance
                            + if has_pill {
                                pill_pad_x * 2 + pill_margin_x * 2
                            } else {
                                Fixed::ZERO
                            };
                        if cursor_x + first_need > max_w {
                            line_idx += 1;
                            cursor_x = Fixed::ZERO;
                        }
                    }

                    let avail = (max_w - cursor_x).max(Fixed::from_int(16));
                    let extra = if has_pill {
                        pill_pad_x * 2 + pill_margin_x * 2
                    } else {
                        Fixed::ZERO
                    };
                    let mut seg_end = seg_start;
                    let mut seg_w = Fixed::ZERO;
                    while seg_end < glyphs.len() {
                        let adv = glyphs[seg_end].advance;
                        if seg_end > seg_start && seg_w + adv + extra > avail {
                            break;
                        }
                        seg_w += adv;
                        seg_end += 1;
                    }
                    if seg_end == seg_start {
                        seg_w = glyphs[seg_start].advance;
                        seg_end = seg_start + 1;
                    }

                    let line_top = line_height * line_idx;
                    let baseline_y = line_top + line_baseline_offset;

                    let text_start_x = if has_pill {
                        cursor_x + pill_margin_x + pill_pad_x
                    } else {
                        cursor_x
                    };

                    if let Some((bg, radius)) = pill_bg {
                        let pill_rect = Rect {
                            x: cursor_x + pill_margin_x,
                            y: line_top + pill_pad_y,
                            w: seg_w + pill_pad_x * 2,
                            h: pill_h,
                        };
                        pills.push(InlinePill {
                            rect: pill_rect,
                            bg,
                            radius,
                        });
                        if let Some(ref act) = action {
                            hits.push(HitRegion {
                                rect: pill_rect,
                                action: act.clone(),
                            });
                        }
                    }

                    // Emit contiguous font runs for this segment
                    let mut gx = text_start_x;
                    let mut idx = seg_start;
                    while idx < seg_end {
                        let face_id = glyphs[idx].face_id;
                        let run_font = glyphs[idx].font.clone();
                        let run_asc = glyphs[idx].ascender;
                        let run_start_x = gx;
                        let mut run_local_x = Fixed::ZERO;
                        let mut positioned = Vec::new();

                        while idx < seg_end && glyphs[idx].face_id == face_id {
                            let g = &glyphs[idx];
                            positioned.push(PositionedGlyph::new(
                                g.glyph_id,
                                FlowPoint {
                                    x: run_local_x.to_bits(),
                                    y: 0,
                                },
                            ));
                            caret_slots.push(CaretSlot {
                                line_idx,
                                x_start: gx,
                                x_end: gx + g.advance,
                                visible_char_idx: visible_char_count,
                            });
                            visible_text.push(g.ch);
                            visible_char_count += 1;
                            run_local_x += g.advance;
                            gx += g.advance;
                            idx += 1;
                        }

                        let mut gstyle = GlyphStyle::PLAIN;
                        if style.bold || base_bold {
                            gstyle = gstyle.bold();
                        }
                        if style.italic {
                            gstyle = gstyle.italic();
                        }
                        if style.strikethrough {
                            gstyle = gstyle.strikethrough();
                        }
                        if action.is_some() {
                            gstyle = gstyle.underline(UnderlineStyle::Single);
                        }
                        runs.push(StyledGlyphRun {
                            x: run_start_x,
                            y: baseline_y - run_asc,
                            font: run_font,
                            color,
                            glyph_style: gstyle,
                            glyphs: positioned,
                        });
                    }

                    if style.strikethrough {
                        let strike_y = line_top + strike_offset;
                        decorations.push(InlineDecoration {
                            p1: Point {
                                x: text_start_x,
                                y: strike_y,
                            },
                            p2: Point {
                                x: text_start_x + seg_w,
                                y: strike_y,
                            },
                            color,
                            width: Fixed::ONE,
                        });
                    }

                    cursor_x = if has_pill {
                        cursor_x + pill_margin_x + pill_pad_x + seg_w + pill_pad_x + pill_margin_x
                    } else {
                        cursor_x + seg_w
                    };

                    seg_start = seg_end;
                    if seg_start < glyphs.len() {
                        line_idx += 1;
                        cursor_x = Fixed::ZERO;
                    }
                }
            }
        }
    }

    let total_height = (line_height * (line_idx + 1)).max(line_height);

    RichLayout {
        width_px: max_w.to_int(),
        font_size,
        line_height,
        height: total_height,
        pills,
        runs,
        decorations,
        hits,
        caret_slots,
        visible_text,
    }
}

#[mirui::view(
    component = RichParagraph,
    name = "RichParagraph",
    priority = 80,
    invalidation = Layout
)]
pub fn rich_paragraph_render(
    rich: component!(),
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

    let mut state = rich.state.borrow_mut();
    state.last_screen_origin = transform.apply_point(Point {
        x: rect.x,
        y: rect.y,
    });

    let needs_layout = state.layout.as_ref().is_none_or(|l| {
        (l.width_px - width_px).abs() > 1 || l.font_size != rich.font_size
    });
    if needs_layout {
        let laid = layout_rich_spans(
            &manager,
            &rich.spans,
            rich.font_size,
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

/// Synchronizes each `RichParagraph`'s exact measured glyph height back to its layout `Style`
/// whenever the actual rendered width differs from the initial estimate (e.g. window resize).
#[system(order = Normal)]
pub fn sync_rich_paragraph_heights(rows: query!(mut Style, RichParagraph)) {
    for (mut style, rich) in rows {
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
        assert!(layout.height > Fixed::from_int(30), "should wrap across multiple lines");
        assert!(layout.pills.len() >= 3, "WikiLink, InlineCode, and Hashtag should have pills");
        assert!(!layout.decorations.is_empty(), "strikethrough should produce line decoration");
        assert_eq!(layout.hits.len(), 2, "WikiLink and Hashtag should be clickable");

        let rich = RichParagraph::new(spans, 15, false, false, false);
        let origin = Point {
            x: Fixed::from_int(100),
            y: Fixed::from_int(200),
        };
        let first_hit_rect = layout.hits[0].rect;
        let second_hit_rect = layout.hits[1].rect;
        {
            let mut st = rich.state.borrow_mut();
            st.layout = Some(layout);
            st.last_screen_origin = origin;
        }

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
        assert_eq!(rich.hit_test(origin.x + Fixed::from_int(2), origin.y + Fixed::from_int(2)), None);

        // Tapping near the start of the line places caret at byte 0 instead of end of block
        let raw = "今天和 **[[老王|王哥]]** 讨论了 `RichParagraph` 与 ~~旧方案~~ #工作/架构，效果非常自然。";
        let start_byte = rich.caret_byte_at(origin.x + Fixed::from_int(2), origin.y + Fixed::from_int(8), raw);
        assert!(start_byte < "今天和".len(), "tapping near line start should place caret near start, got {start_byte}");
    }
}
