//! Supply a bold face for a font family that only ships a regular weight.
//! Keep the original face's metrics so switching weight preserves caret positions.
use std::cell::RefCell;
use std::rc::Rc;

use mirui::core::cache::{HasSize, LruCache, MaxSize};
use mirui::prelude::{Fixed, Point};
use mirui::render::font::{
    Font, FontFaceId, FontMetrics, FontProvider, GlyphId, RasterGlyph, RuntimeTtfBytes,
};
use swash::scale::{Render, Source, image::Image};
use swash::zeno::Vector;

use super::raster::{MAX_PIXELS, RasterFace, coverage};

struct BoldFace {
    base: Font,
    raster: RasterFace,
    images: RefCell<LruCache<(GlyphId, u16), Mask>>,
}

struct Mask(Image);

impl HasSize for Mask {
    fn cache_size(&self) -> usize {
        size_of::<Self>() + self.0.data.capacity()
    }
}

pub(super) fn synthesize(base: Font, bytes: RuntimeTtfBytes, index: u32, budget: usize) -> Font {
    let Some(raster) = RasterFace::new(bytes, index) else {
        return base;
    };
    Font::from_provider(
        base.family.clone(),
        base.size,
        Rc::new(BoldFace {
            base,
            raster,
            images: RefCell::new(LruCache::new(MaxSize::Bytes(budget))),
        }),
    )
}

impl BoldFace {
    fn render(&self, glyph: GlyphId, pixels: u16) -> Option<Mask> {
        // Swash expands by twice the strength towards the right and top.
        // Recenter the outline and keep a consistent weight across DPI scales.
        let radius = f32::from(pixels) / 48.0;
        let mut render = Render::new(&[Source::Outline]);
        render
            .embolden(radius)
            .offset(Vector::new(-radius, -radius));
        self.raster.render(glyph, pixels, &render).map(Mask)
    }
}

impl FontProvider for BoldFace {
    fn face_id(&self) -> FontFaceId {
        FontFaceId::new(self.base.face_id().value() ^ u64::from_be_bytes(*b"su.bold\0"))
    }

    fn map_char(&self, ch: char) -> Option<GlyphId> {
        self.base.map_char(ch)
    }

    fn metrics(&self, ppem: u16) -> FontMetrics {
        self.base.metrics(ppem)
    }

    fn glyph_advance(&self, glyph: GlyphId, ppem: u16) -> Option<Fixed> {
        self.base.glyph_advance(glyph, ppem)
    }

    fn pair_kerning(&self, left: GlyphId, right: GlyphId, ppem: u16) -> Fixed {
        self.base.provider().pair_kerning(left, right, ppem)
    }

    fn has_kerning(&self) -> bool {
        self.base.provider().has_kerning()
    }

    fn memory_bytes(&self) -> usize {
        self.images.borrow().current_size()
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
        let mask = self
            .images
            .borrow_mut()
            .entry((glyph, pixels))
            .or_try_insert_with(|| self.render(glyph, pixels).ok_or(()));
        let Ok(mask) = mask else {
            return self
                .base
                .provider()
                .with_raster(glyph, layout_ppem, pixels, visit);
        };
        let p = mask.0.placement;
        let logical =
            |value: i32| Fixed::from_int(value) * i32::from(layout_ppem) / i32::from(pixels);
        let Some(raster) = coverage(
            self.face_id(),
            glyph,
            pixels,
            &mask.0.data,
            (p.width, p.height),
            pixels,
            Point::new(logical(p.left), logical(p.top)),
        ) else {
            return false;
        };
        visit(raster);
        true
    }
}
