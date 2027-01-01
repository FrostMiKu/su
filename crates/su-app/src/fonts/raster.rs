//! Swash rasterization for the font formats and effects beyond MirUI's TTF provider.
use std::cell::RefCell;

use mirui::prelude::Point;
use mirui::render::font::{
    FontFaceId, FontSurfaceId, GlyphId, GlyphSurface, RasterGlyph, RuntimeTtfBytes,
};
use mirx::font::FontRepresentation;
use mirx::image::{Region, SampleLayout};
use mirx::types::ByteAlignment;
use swash::scale::{Render, ScaleContext, image::Image};
use swash::{CacheKey, FontRef};

pub(super) const MAX_PIXELS: u16 = 256;

pub(super) struct RasterFace {
    bytes: RuntimeTtfBytes,
    offset: u32,
    key: CacheKey,
    scaler: RefCell<ScaleContext>,
}

impl RasterFace {
    pub fn new(bytes: RuntimeTtfBytes, index: u32) -> Option<Self> {
        let FontRef { offset, key, .. } = FontRef::from_index(&bytes, index as usize)?;
        Some(Self {
            bytes,
            offset,
            key,
            scaler: RefCell::new(ScaleContext::new()),
        })
    }

    pub fn face(&self) -> FontRef<'_> {
        FontRef {
            data: &self.bytes,
            offset: self.offset,
            key: self.key,
        }
    }

    pub fn render(&self, glyph: GlyphId, pixels: u16, render: &Render<'_>) -> Option<Image> {
        let mut context = self.scaler.borrow_mut();
        let mut scaler = context.builder(self.face()).size(f32::from(pixels)).build();
        render.render(&mut scaler, glyph.value())
    }
}

/// MirUI uses the surface ID to identify the exact glyph bitmap at this resolution.
pub(super) fn coverage<'a>(
    face: FontFaceId,
    glyph: GlyphId,
    pixels: u16,
    mask: &'a [u8],
    (w, h): (u32, u32),
    design_ppem: u16,
    bearing: Point,
) -> Option<RasterGlyph<'a>> {
    let id = face.value() ^ (u64::from(glyph.value()) << 16) ^ u64::from(pixels);
    let surface = GlyphSurface::new(
        mask,
        w,
        h,
        w,
        SampleLayout::A8,
        ByteAlignment::ONE,
        FontSurfaceId::new(id),
    )
    .ok()?;
    Some(RasterGlyph {
        surface,
        region: Region::new(0, 0, w, h).ok(),
        offset_x: bearing.x,
        offset_y: bearing.y,
        representation: FontRepresentation::coverage(8, design_ppem, 0).ok()?,
    })
}
