//! One system emoji face for the editor and MirUI's native text widgets.
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use mirui::core::cache::{Handle, HasSize, LruCache, MaxSize};
use mirui::prelude::{Fixed, Point, Rect};
use mirui::render::font::{
    Font, FontFaceId, FontManager, FontMetrics, FontProvider, FontSurfaceId, FontToken, GlyphId,
    GlyphSurface, RasterGlyph, RuntimeTtfBytes,
};
use mirui::render::texture::{AlphaMode, ColorFormat, Texture};
use mirui::text::{PositionedGlyph, ShapeError, ShapeRequest, ShapedGlyph};
use mirui::ui::view::PaintCtx;
use mirx::font::FontRepresentation;
use mirx::image::{Region, SampleLayout};
use mirx::types::ByteAlignment;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::shape::ShapeContext;
use swash::text::Codepoint;
use swash::{CacheKey, FontRef};
use textflow::bidi::Direction;
use textflow::shaping::TextRange;
use textflow::unicode::graphemes;

pub(super) const TOKEN: FontToken = FontToken::custom("su.emoji");
const FACE: FontFaceId = FontFaceId::new(0x5355_454d_0000_0000);
const MAX_PIXELS: u16 = 256;
const FONT_PATHS: &[&str] = &[
    "/System/Library/Fonts/Apple Color Emoji.ttc",
    "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
    "/usr/share/fonts/noto-emoji/NotoColorEmoji.ttf",
    r"C:\Windows\Fonts\seguiemj.ttf",
];

thread_local! {
    // Open the font on first use. Apple Color Emoji alone can exceed 180 MiB.
    static SYSTEM: Option<EmojiFont> = FONT_PATHS.iter().find_map(|path| EmojiFont::open(path));
}

struct EmojiFont {
    bytes: RuntimeTtfBytes,
    offset: u32,
    key: CacheKey,
    shaper: RefCell<ShapeContext>,
    scaler: RefCell<ScaleContext>,
    images: RefCell<LruCache<(GlyphId, u16), Bitmap>>,
}

struct Bitmap {
    color: Texture<'static>,
    mask: Vec<u8>,
}

impl HasSize for Bitmap {
    fn cache_size(&self) -> usize {
        self.color.cache_size() + self.mask.capacity()
    }
}

impl EmojiFont {
    fn open(path: &str) -> Option<Self> {
        let bytes = super::load_shared_font_bytes(Path::new(path))?;
        let FontRef { offset, key, .. } = FontRef::from_index(&bytes, 0)?;
        Some(Self {
            bytes,
            offset,
            key,
            shaper: RefCell::new(ShapeContext::new()),
            scaler: RefCell::new(ScaleContext::new()),
            images: RefCell::new(LruCache::new(MaxSize::Bytes(2 * 1024 * 1024))),
        })
    }

    fn face(&self) -> FontRef<'_> {
        FontRef {
            data: &self.bytes,
            offset: self.offset,
            key: self.key,
        }
    }

    fn glyph(&self, cluster: &str) -> Option<GlyphId> {
        let first = cluster.chars().next()?;
        let face = self.face();
        let id = if first.len_utf8() == cluster.len() {
            face.charmap().map(first)
        } else {
            // Resolve ligatures (flags, skin tones and ZWJ sequences) through the
            // font's own AAT/OpenType tables. Older fonts may only cover the base.
            let mut context = self.shaper.borrow_mut();
            let mut shaper = context.builder(face).build();
            shaper.add_str(cluster);
            let mut id = None;
            shaper.shape_with(|part| {
                if id.is_none() {
                    id = part.glyphs.first().map(|glyph| glyph.id);
                }
            });
            id?
        };
        // Some fonts map individual components (e.g. flag letters) to
        // non-drawing glyphs used only as inputs for substitutions.
        let mut strikes = face.color_strikes();
        let drawable = strikes.len() == 0 || strikes.any(|strike| strike.contains(id));
        (id != 0 && drawable).then(|| GlyphId::new(id))
    }

    fn image(&self, glyph: GlyphId, pixels: u16) -> Option<Handle<Bitmap>> {
        if glyph.value() == 0 {
            return None;
        }
        self.images
            .borrow_mut()
            .entry((glyph, pixels))
            .or_try_insert_with(|| self.render(glyph, pixels).ok_or(()))
            .ok()
    }

    fn render(&self, glyph: GlyphId, pixels: u16) -> Option<Bitmap> {
        let mut context = self.scaler.borrow_mut();
        let mut scaler = context.builder(self.face()).size(f32::from(pixels)).build();
        let image = Render::new(&[
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::ColorOutline(0),
        ])
        .render(&mut scaler, glyph.value())?;
        // Native GlyphRun accepts A8 coverage. Preserve internal detail
        // (eyes, mouths, etc.) in addition to the transparent silhouette.
        let mask = image
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let light = (u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10;
                (u32::from(p[3]) * (255 - light * 3 / 4) / 255) as u8
            })
            .collect();
        let mut color = Texture::from_vec(
            image.data,
            image.placement.width.try_into().ok()?,
            image.placement.height.try_into().ok()?,
            ColorFormat::RGBA8888,
        )
        .ok()?;
        color.alpha_mode = AlphaMode::Blend;
        Some(Bitmap { color, mask })
    }
}

impl Bitmap {
    // Bitmap strikes can include asymmetric padding, notably in Noto Color Emoji.
    fn extent(&self) -> u16 {
        self.color.width().max(self.color.height())
    }

    fn bounds(&self, side: Fixed) -> Rect {
        let fit = |n: u16| side * i32::from(n) / i32::from(self.extent());
        let w = fit(self.color.width());
        let h = fit(self.color.height());
        Rect::new((side - w) / 2, (side - h) / 2, w, h)
    }
}

pub(crate) fn candidate(cluster: &str) -> bool {
    let Some(ch) = cluster.chars().next() else {
        return false;
    };
    if ch.is_ascii() {
        return cluster.ends_with('\u{20e3}');
    }
    ch.is_emoji() || ch.is_extended_pictographic()
}

fn glyph(cluster: &str) -> Option<GlyphId> {
    SYSTEM.with(|font| font.as_ref()?.glyph(cluster))
}

pub(super) fn font(fallback: Font) -> Font {
    Font::from_provider("SuEmoji", 15, Rc::new(EmojiProvider { fallback }))
}

pub(crate) fn resolve(manager: &FontManager, cluster: &str, size: u16) -> Option<(Font, GlyphId)> {
    let id = glyph(cluster)?;
    let mut font = manager.resolve(TOKEN.cache_key()).as_ref().clone();
    if font.face_id() != FACE {
        return None;
    }
    font.size = size;
    Some((font, id))
}

/// Paint color bitmaps at the actual output resolution, using the same
/// positioned glyphs, clipping and transforms as the surrounding text.
pub(crate) fn paint_run(
    paint: &mut PaintCtx<'_>,
    pos: Point,
    font: &Font,
    glyphs: &[PositionedGlyph],
) -> bool {
    if font.face_id() != FACE {
        return false;
    }
    let side = Fixed::from_int(i32::from(font.size));
    let pixels = (side * paint.output_scale())
        .round()
        .to_int()
        .clamp(1, i32::from(MAX_PIXELS)) as u16;
    for glyph in glyphs {
        let Some(bitmap) = SYSTEM.with(|f| f.as_ref()?.image(glyph.glyph_id(), pixels)) else {
            continue;
        };
        let mut dst = bitmap.bounds(side);
        dst.x += pos.x + Fixed::from_bits(glyph.origin.x);
        dst.y += pos.y;
        paint.blit(&bitmap.color, dst, 255);
    }
    true
}

struct EmojiProvider {
    fallback: Font,
}

impl FontProvider for EmojiProvider {
    fn face_id(&self) -> FontFaceId {
        FACE
    }

    fn map_char(&self, ch: char) -> Option<GlyphId> {
        let mut bytes = [0; 4];
        let cluster = ch.encode_utf8(&mut bytes);
        candidate(cluster).then(|| glyph(cluster)).flatten()
    }

    fn covers(&self, cluster: &str) -> bool {
        // Always keep a recognized sequence together. A scalar-only face
        // would fail the entire text layout for an unsupported sequence.
        candidate(cluster)
    }

    fn metrics(&self, ppem: u16) -> FontMetrics {
        let side = Fixed::from_int(i32::from(ppem));
        let ascender = side * 7 / 8;
        FontMetrics {
            ascender,
            descender: ascender - side,
            line_height: side,
        }
    }

    fn glyph_advance(&self, _: GlyphId, ppem: u16) -> Option<Fixed> {
        Some(self.metrics(ppem).line_height)
    }

    fn supports_complex_shaping(&self) -> bool {
        true
    }

    fn custom_shape_into(
        &self,
        ppem: u16,
        request: &ShapeRequest<'_>,
        output: &mut [ShapedGlyph],
    ) -> Option<Result<usize, ShapeError>> {
        let Some(text) = request.text.get(request.range.clone()) else {
            return Some(Err(ShapeError::InvalidTextRange));
        };
        let mut count = 0;
        for part in graphemes(text) {
            let Some(slot) = output.get_mut(count) else {
                return Some(Err(ShapeError::InsufficientCapacity {
                    required: graphemes(text).count(),
                }));
            };
            let start = request.range.start + part.range.start;
            let id = glyph(part.text).unwrap_or_default();
            *slot = ShapedGlyph::new(
                id,
                TextRange::new(start as u32, (start + part.text.len()) as u32),
            );
            slot.advance.x = self.metrics(ppem).line_height.to_bits();
            count += 1;
        }
        if request.direction == Direction::RightToLeft {
            output[..count].reverse();
        }
        Some(Ok(count))
    }

    fn raster(&self, _: GlyphId, _: u16, _: u16) -> Option<RasterGlyph<'_>> {
        None
    }

    fn with_raster(
        &self,
        glyph: GlyphId,
        layout_ppem: u16,
        output_ppem: u16,
        visit: &mut dyn FnMut(RasterGlyph<'_>),
    ) -> bool {
        let pixels = output_ppem.clamp(1, MAX_PIXELS);
        let Some(bitmap) = SYSTEM.with(|f| f.as_ref()?.image(glyph, pixels)) else {
            let Some(replacement) = self
                .fallback
                .map_char('�')
                .or_else(|| self.fallback.map_char('?'))
            else {
                return false;
            };
            return self
                .fallback
                .provider()
                .with_raster(replacement, layout_ppem, pixels, visit);
        };
        let w = u32::from(bitmap.color.width());
        let h = u32::from(bitmap.color.height());
        let id = FACE.value() | (u64::from(glyph.value()) << 16) | u64::from(pixels);
        let Ok(surface) = GlyphSurface::new(
            &bitmap.mask,
            w,
            h,
            w,
            SampleLayout::A8,
            ByteAlignment::ONE,
            FontSurfaceId::new(id),
        ) else {
            return false;
        };
        let Ok(representation) = FontRepresentation::coverage(8, bitmap.extent(), 0) else {
            return false;
        };
        let metrics = self.metrics(layout_ppem);
        let bounds = bitmap.bounds(metrics.line_height);
        visit(RasterGlyph {
            surface,
            region: Region::new(0, 0, w, h).ok(),
            offset_x: bounds.x,
            offset_y: metrics.ascender - bounds.y,
            representation,
        });
        true
    }
}
