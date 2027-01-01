use mirui::prelude::*;
use mirui::render::font::{Font, FontFaceId, FontManager, FontToken, GlyphId};
use mirui::render::text_style::GlyphStyle;
use mirui::text::{FlowPoint, PositionedGlyph};
use mirui::ui::widgets::HighlightKind;
use su_core::model::{InlineStyle, RichSpan};
use textflow::unicode::graphemes;

use crate::fonts::{
    FONT_BODY_CJK, FONT_BOLD, FONT_BOLD_CJK, FONT_HEADING_CJK, FONT_ITALIC, TOKEN_MONO_BOLD,
    TOKEN_SANS_CJK_BOLD, emoji,
};
use crate::theme::tokens;

/// Semantic action triggered when tapping an interactive inline span inside `RichParagraph`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RichAction {
    OpenPage(String),
    OpenHyperlink(String),
}

#[derive(Clone, Debug)]
pub(crate) struct HitRegion {
    pub rect: Rect,
    pub action: RichAction,
}

#[derive(Clone, Debug)]
pub(crate) struct InlinePill {
    pub rect: Rect,
    pub bg: ThemedColor,
    pub radius: Fixed,
}

#[derive(Clone, Debug)]
pub(crate) struct InlineDecoration {
    pub p1: Point,
    pub p2: Point,
    pub color: ThemedColor,
    pub width: Fixed,
}

#[derive(Clone)]
pub(crate) struct StyledGlyphRun {
    pub x: Fixed,
    pub y: Fixed,
    pub font: Font,
    pub color: ThemedColor,
    pub glyph_style: GlyphStyle,
    pub glyphs: Vec<PositionedGlyph>,
}

#[derive(Clone, Debug)]
pub(crate) struct CaretSlot {
    pub line_idx: i32,
    pub x_start: Fixed,
    pub x_end: Fixed,
    pub visible_chars: std::ops::Range<usize>,
}

#[derive(Clone)]
pub(crate) struct RichLayout {
    pub width_px: i32,
    pub font_size: u16,
    pub default_face_id: FontFaceId,
    pub fallback_face_id: FontFaceId,
    pub heading_face_id: FontFaceId,
    pub heading_cjk_face_id: FontFaceId,
    pub line_height: Fixed,
    pub height: Fixed,
    pub pills: Vec<InlinePill>,
    pub runs: Vec<StyledGlyphRun>,
    pub decorations: Vec<InlineDecoration>,
    pub hits: Vec<HitRegion>,
    pub caret_slots: Vec<CaretSlot>,
    pub line_start_chars: Vec<usize>,
    #[cfg(test)]
    pub visible_text: String,
}

#[derive(Clone, Copy)]
struct InlineBg {
    color: ThemedColor,
    radius: Fixed,
    pad_x: Fixed,
    margin_x: Fixed,
}

impl InlineBg {
    fn extra_width(self) -> Fixed {
        self.pad_x * 2 + self.margin_x * 2
    }
}

#[derive(Clone)]
enum AtomKind {
    Newline,
    Text {
        text: String,
        style: InlineStyle,
        color: ThemedColor,
        bg: Option<InlineBg>,
        action: Option<RichAction>,
    },
}

struct MeasuredGlyph {
    char_count: usize,
    kind: HighlightKind,
    font: Font,
    face_id: FontFaceId,
    glyph_id: GlyphId,
    advance: Fixed,
    ascender: Fixed,
}

fn resolve_char_font(
    manager: &FontManager,
    ch: char,
    style: InlineStyle,
    base_bold: bool,
    font_size: u16,
) -> Option<(Font, GlyphId)> {
    let bold = style.bold || base_bold;
    let candidates: &[FontToken] = if style.code && bold {
        &[
            TOKEN_MONO_BOLD,
            TOKEN_SANS_CJK_BOLD,
            FontToken::Mono,
            FontToken::FALLBACK,
            FontToken::Default,
        ]
    } else if style.code {
        &[FontToken::Mono, FontToken::FALLBACK, FontToken::Default]
    } else if base_bold {
        &[
            FontToken::Heading,
            FONT_HEADING_CJK,
            FontToken::FALLBACK,
            FontToken::Default,
        ]
    } else if bold {
        &[
            FONT_BOLD,
            FONT_BOLD_CJK,
            FONT_BODY_CJK,
            FontToken::FALLBACK,
            FontToken::Default,
        ]
    } else if style.italic {
        &[
            FONT_ITALIC,
            FONT_BODY_CJK,
            FontToken::FALLBACK,
            FontToken::Default,
        ]
    } else {
        &[FontToken::Default, FONT_BODY_CJK, FontToken::FALLBACK]
    };

    for token in candidates {
        let resolved = manager.resolve(token.cache_key());
        if let Some(gid) = resolved.map_char(ch) {
            let mut font = resolved.as_ref().clone();
            font.size = font_size;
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
    kinds: &[HighlightKind],
) -> (Vec<MeasuredGlyph>, Fixed) {
    let mut glyphs = Vec::with_capacity(text.len());
    let mut total_w = Fixed::ZERO;
    let mut prev: Option<(FontFaceId, GlyphId)> = None;

    let target_size = if style.code {
        font_size.saturating_sub(2).max(11)
    } else {
        font_size
    };

    let mut push = |byte: usize, char_count: usize, tab: bool, (font, gid): (Font, GlyphId)| {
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
        let adv = font.glyph_advance(gid, font.size).unwrap_or(Fixed::ZERO) + kern;
        let adv = if tab { adv * 4 } else { adv };
        let ascender = font.metrics(font.size).ascender;
        total_w += adv;
        glyphs.push(MeasuredGlyph {
            char_count,
            kind: kinds.get(byte).copied().unwrap_or_default(),
            font,
            face_id,
            glyph_id: gid,
            advance: adv,
            ascender,
        });
        prev = Some((face_id, gid));
    };

    let resolve = |ch| resolve_char_font(manager, ch, style, base_bold, target_size);
    let placeholder = || resolve('□').or_else(|| resolve('?'));
    for part in graphemes(text) {
        let start = part.range.start;
        if emoji::candidate(part.text) {
            let base = part.text.chars().next().unwrap();
            // Text-default symbols such as © keep their regular typeface.
            let ordinary = || resolve(base);
            let color = || emoji::resolve(manager, part.text, target_size);
            let mapped = if part.cell_width().cols() == 2 {
                color().or_else(ordinary)
            } else {
                ordinary().or_else(color)
            };
            if let Some(glyph) = mapped.or_else(placeholder) {
                push(start, part.text.chars().count(), false, glyph);
            }
        } else {
            for (offset, ch) in part.text.char_indices() {
                let tab = ch == '\t';
                if let Some(glyph) = resolve(if tab { ' ' } else { ch }).or_else(placeholder) {
                    push(start + offset, 1, tab, glyph);
                }
            }
        }
    }

    (glyphs, total_w)
}

fn tokenize_into_atoms(spans: &[RichSpan], muted: bool, force_strike: bool) -> Vec<AtomKind> {
    let mut atoms = Vec::new();
    for span in spans {
        match span {
            RichSpan::Hyperlink { url, display, style } => {
                let mut style = *style;
                style.strikethrough |= force_strike;
                atoms.push(AtomKind::Text {
                    text: display.clone(),
                    style,
                    color: if muted { ColorToken::OnSurfaceVariant } else { tokens::LINK_FG }.into(),
                    bg: None,
                    action: Some(RichAction::OpenHyperlink(url.clone())),
                });
            }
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
                    bg: Some(InlineBg {
                        color: tokens::LINK_BG.into(),
                        radius: Fixed::from_int(3),
                        pad_x: Fixed::ZERO,
                        margin_x: Fixed::ZERO,
                    }),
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
                        tokens::LINK_FG.into()
                    },
                    bg: None,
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
                        bg: Some(InlineBg {
                            color: tokens::CODE_BG.into(),
                            radius: Fixed::from_int(4),
                            pad_x: Fixed::from_int(5),
                            margin_x: Fixed::from_int(1),
                        }),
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

fn split_prose_atoms(text: &str, style: InlineStyle, color: ThemedColor, out: &mut Vec<AtomKind>) {
    let mut ascii_word = String::new();
    let flush_word = |buf: &mut String, out: &mut Vec<AtomKind>| {
        if !buf.is_empty() {
            out.push(AtomKind::Text {
                text: std::mem::take(buf),
                style,
                color,
                bg: None,
                action: None,
            });
        }
    };

    for part in graphemes(text) {
        let ch = part.text.chars().next().unwrap();
        if part.text == "\n" {
            flush_word(&mut ascii_word, out);
            out.push(AtomKind::Newline);
        } else if part.text.len() == 1
            && (ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '\'' | '.' | '/' | ':'))
        {
            ascii_word.push(ch);
        } else {
            flush_word(&mut ascii_word, out);
            out.push(AtomKind::Text {
                text: part.text.to_owned(),
                style,
                color,
                bg: None,
                action: None,
            });
        }
    }
    flush_word(&mut ascii_word, out);
}

pub(crate) fn layout_rich_spans(
    manager: &FontManager,
    spans: &[RichSpan],
    font_size: u16,
    base_bold: bool,
    muted: bool,
    force_strike: bool,
    max_width: Fixed,
) -> RichLayout {
    let atoms = tokenize_into_atoms(spans, muted, force_strike);
    layout_atoms(manager, atoms, font_size, base_bold, max_width, &[])
}

/// Keep the original line and wrap opportunities intact. Syntax colours split
/// glyph runs only after measuring the text and deciding the line breaks.
pub(crate) fn layout_source_line(
    manager: &FontManager,
    text: &str,
    size: u16,
    style: InlineStyle,
    width: Fixed,
    kinds: &[HighlightKind],
) -> RichLayout {
    let color = ColorToken::OnSurface.into();
    let mut atoms = Vec::new();
    if style.code {
        atoms.push(AtomKind::Text {
            text: text.into(),
            style,
            color,
            bg: None,
            action: None,
        });
    } else {
        split_prose_atoms(text, style, color, &mut atoms);
    }
    layout_atoms(manager, atoms, size, style.bold, width, kinds)
}

fn layout_atoms(
    manager: &FontManager,
    atoms: Vec<AtomKind>,
    font_size: u16,
    base_bold: bool,
    max_width: Fixed,
    mut kinds: &[HighlightKind],
) -> RichLayout {
    let base_font = manager.resolve(if base_bold {
        FontToken::Heading.cache_key()
    } else {
        FontToken::Default.cache_key()
    });
    let base_metrics = base_font.metrics(font_size);
    let line_height = base_metrics.line_height;
    let text_span_h = base_metrics.ascender - base_metrics.descender;
    let vertical_pad = ((line_height - text_span_h) / 2).max(Fixed::ZERO);
    let line_baseline_offset = vertical_pad + base_metrics.ascender;
    let strike_offset = line_baseline_offset - Fixed::from_f32(f32::from(font_size) * 0.32);

    let max_w = max_width.max(Fixed::from_int(80));
    let bg_pad_y = Fixed::from_int(2);
    let bg_h = (line_height - bg_pad_y * 2).max(Fixed::from_int(17));

    let mut pills = Vec::new();
    let mut runs: Vec<StyledGlyphRun> = Vec::new();
    let mut decorations = Vec::new();
    let mut hits = Vec::new();
    let mut caret_slots = Vec::new();
    let mut line_start_chars = vec![0usize];
    #[cfg(test)]
    let mut visible_text = String::new();
    let mut visible_char_count = 0usize;

    let mut line_idx = 0i32;
    let mut cursor_x = Fixed::ZERO;

    for atom in atoms {
        match atom {
            AtomKind::Newline => {
                kinds = kinds.get(1..).unwrap_or_default();
                #[cfg(test)]
                visible_text.push('\n');
                visible_char_count += 1;
                line_idx += 1;
                line_start_chars.push(visible_char_count);
                cursor_x = Fixed::ZERO;
            }
            AtomKind::Text {
                text,
                style,
                color,
                bg,
                action,
            } => {
                let (glyphs, text_w) =
                    measure_text_glyphs(manager, &text, style, base_bold, font_size, kinds);
                kinds = kinds.get(text.len()..).unwrap_or_default();
                if glyphs.is_empty() {
                    continue;
                }

                #[cfg(test)]
                visible_text.push_str(&text);
                let extra = bg.map_or(Fixed::ZERO, InlineBg::extra_width);
                let total_atom_w = text_w + extra;

                // Whole-atom wrap when it fits on a fresh line
                if cursor_x > Fixed::ZERO
                    && cursor_x + total_atom_w > max_w
                    && total_atom_w <= max_w
                {
                    line_idx += 1;
                    line_start_chars.push(visible_char_count);
                    cursor_x = Fixed::ZERO;
                }

                // Place glyphs, wrapping mid-atom only if an individual atom exceeds line width
                let mut seg_start = 0usize;
                while seg_start < glyphs.len() {
                    if cursor_x > Fixed::ZERO {
                        let first_need = glyphs[seg_start].advance + extra;
                        if cursor_x + first_need > max_w {
                            line_idx += 1;
                            line_start_chars.push(visible_char_count);
                            cursor_x = Fixed::ZERO;
                        }
                    }

                    let avail = (max_w - cursor_x).max(Fixed::from_int(16));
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

                    let text_start_x = match bg {
                        Some(b) => cursor_x + b.margin_x + b.pad_x,
                        None => cursor_x,
                    };

                    if let Some(b) = bg {
                        let bg_rect = Rect {
                            x: cursor_x + b.margin_x,
                            y: line_top + bg_pad_y,
                            w: seg_w + b.pad_x * 2,
                            h: bg_h,
                        };
                        pills.push(InlinePill {
                            rect: bg_rect,
                            bg: b.color,
                            radius: b.radius,
                        });
                        if let Some(ref act) = action {
                            hits.push(HitRegion {
                                rect: bg_rect,
                                action: act.clone(),
                            });
                        }
                    } else if let Some(ref act) = action {
                        hits.push(HitRegion {
                            rect: Rect {
                                x: text_start_x,
                                y: line_top,
                                w: seg_w,
                                h: line_height,
                            },
                            action: act.clone(),
                        });
                    }

                    // Preserve the same pixel origin for all colours within a font run.
                    let mut gx = text_start_x;
                    let mut idx = seg_start;
                    let mut face_origin = gx;
                    while idx < seg_end {
                        let face_id = glyphs[idx].face_id;
                        if idx > seg_start && glyphs[idx - 1].face_id != face_id {
                            face_origin = gx;
                        }
                        let kind = glyphs[idx].kind;
                        let run_font = glyphs[idx].font.clone();
                        let run_asc = glyphs[idx].ascender;
                        let run_start_x = face_origin.round() + (gx - face_origin);
                        let mut run_local_x = Fixed::ZERO;
                        let mut positioned = Vec::new();

                        while idx < seg_end
                            && glyphs[idx].face_id == face_id
                            && glyphs[idx].kind == kind
                        {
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
                                visible_chars: visible_char_count..visible_char_count + g.char_count,
                            });
                            visible_char_count += g.char_count;
                            run_local_x += g.advance;
                            gx += g.advance;
                            idx += 1;
                        }

                        // Weight is already part of the resolved face.
                        let mut gstyle = GlyphStyle::PLAIN;
                        if style.italic {
                            gstyle = gstyle.italic();
                        }
                        if style.strikethrough {
                            gstyle = gstyle.strikethrough();
                        }
                        runs.push(StyledGlyphRun {
                            x: run_start_x,
                            y: (baseline_y - run_asc).round(),
                            font: run_font,
                            color: if kind == HighlightKind::Plain {
                                color
                            } else {
                                crate::theme::syntax_color(kind, style.code)
                            },
                            glyph_style: gstyle,
                            glyphs: positioned,
                        });
                    }

                    if matches!(action, Some(RichAction::OpenHyperlink(_))) {
                        let y = baseline_y + Fixed::from_int(2);
                        decorations.push(InlineDecoration {
                            p1: Point::new(text_start_x, y),
                            p2: Point::new(text_start_x + seg_w, y),
                            color,
                            width: Fixed::ONE,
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

                    cursor_x += seg_w + extra;

                    seg_start = seg_end;
                    if seg_start < glyphs.len() {
                        line_idx += 1;
                        line_start_chars.push(visible_char_count);
                        cursor_x = Fixed::ZERO;
                    }
                }
            }
        }
    }

    let total_height = (line_height * (line_idx + 1)).max(line_height);
    let default_face_id = manager
        .resolve(FontToken::Default.cache_key())
        .provider()
        .face_id();
    let fallback_face_id = manager
        .resolve(FONT_BODY_CJK.cache_key())
        .provider()
        .face_id();
    let heading_face_id = manager
        .resolve(FontToken::Heading.cache_key())
        .provider()
        .face_id();
    let heading_cjk_face_id = manager
        .resolve(FONT_HEADING_CJK.cache_key())
        .provider()
        .face_id();

    RichLayout {
        width_px: max_w.to_int(),
        font_size,
        default_face_id,
        fallback_face_id,
        heading_face_id,
        heading_cjk_face_id,
        line_height,
        height: total_height,
        pills,
        runs,
        decorations,
        hits,
        caret_slots,
        line_start_chars,
        #[cfg(test)]
        visible_text,
    }
}
