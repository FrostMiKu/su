use std::borrow::Cow;
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::fs;
use std::rc::Rc;

use ab_glyph::{Font as AbFont, FontVec, PxScale, ScaleFont};
use mirui::core::cache::MaxSize;
use mirui::render::font::{
    Font, FontFaceId, FontManager, FontMetrics, FontProvider, FontSurfaceId, FontToken, GlyphId,
    GlyphSurface, RasterGlyph,
};
use mirui::types::Fixed;

struct CachedGlyph {
    samples: Box<[u8]>,
    width: u32,
    height: u32,
    /// Raw glyph bearings in physical pixels at `output_ppem` (scaled to `layout_ppem` once in `raster`).
    raw_offset_x: f32,
    raw_offset_y: f32,
    surface_id: FontSurfaceId,
}

/// TrueType / OpenType font provider backed by `ab_glyph::FontVec` (supports `.ttf`, `.otf`, `.ttc`).
///
/// Converts logical `ppem` into `ab_glyph::PxScale` using the font's true EM-square ratio
/// (`height_unscaled / units_per_em`) so Latin and CJK fallback faces match cap-height and
/// baseline cleanly at every font size and DPI scale factor.
pub struct SystemFontProvider {
    face_id: FontFaceId,
    font: FontVec,
    /// Ratio `height_unscaled / units_per_em` for true EM-square `PxScale` conversion.
    em_to_px_ratio: f32,
    /// Append-only cache keyed by `(glyph_id, output_ppem)`; entries keep stable addresses via `Box<[u8]>`.
    cache: UnsafeCell<HashMap<(u16, u16), Option<CachedGlyph>>>,
}

impl SystemFontProvider {
    pub fn from_file(path: &str, face_index: u32, face_id_raw: u64) -> Option<Self> {
        let bytes = fs::read(path).ok()?;
        let font = FontVec::try_from_vec_and_index(bytes, face_index).ok()?;
        let upem = font.units_per_em().unwrap_or(1000.0).max(1.0);
        let height_unscaled = font.height_unscaled().max(upem);
        let em_to_px_ratio = height_unscaled / upem;
        Some(Self {
            face_id: FontFaceId::new(face_id_raw),
            font,
            em_to_px_ratio,
            cache: UnsafeCell::new(HashMap::new()),
        })
    }

    #[inline]
    fn px_scale(&self, ppem: u16) -> PxScale {
        PxScale::from((ppem.max(1) as f32) * self.em_to_px_ratio)
    }

    fn rasterize_glyph(&self, glyph: GlyphId, output_ppem: u16) -> Option<CachedGlyph> {
        let ab_gid = ab_glyph::GlyphId(glyph.value());
        let positioned =
            ab_gid.with_scale_and_position(self.px_scale(output_ppem), ab_glyph::point(0.0, 0.0));
        let outlined = self.font.outline_glyph(positioned)?;
        let bounds = outlined.px_bounds();

        let width = bounds.width().ceil().max(0.0) as u32;
        let height = bounds.height().ceil().max(0.0) as u32;
        if width == 0 || height == 0 {
            return None;
        }

        let mut buf = vec![0u8; (width * height) as usize];
        outlined.draw(|x, y, v| {
            if x < width && y < height {
                // Slight stem-darkening gamma curve compensates for unhinted A8 coverage
                // so thin Latin & CJK strokes stay crisp instead of soft grey.
                let darkened = v.clamp(0.0, 1.0).powf(0.82);
                let alpha = (darkened * 255.0 + 0.5) as u8;
                buf[(y * width + x) as usize] = alpha;
            }
        });

        let sid = (self.face_id.value().rotate_left(29))
            ^ (u64::from(glyph.value()) << 16)
            ^ u64::from(output_ppem);

        Some(CachedGlyph {
            samples: buf.into_boxed_slice(),
            width,
            height,
            raw_offset_x: bounds.min.x,
            raw_offset_y: -bounds.min.y,
            surface_id: FontSurfaceId::new(sid),
        })
    }
}

impl FontProvider for SystemFontProvider {
    fn face_id(&self) -> FontFaceId {
        self.face_id
    }

    fn map_char(&self, ch: char) -> Option<GlyphId> {
        let gid = self.font.glyph_id(ch);
        if gid.0 == 0 && ch != '\0' {
            return None;
        }
        Some(GlyphId::new(gid.0))
    }

    fn glyph_advance(&self, glyph: GlyphId, ppem: u16) -> Option<Fixed> {
        let scaled = self.font.as_scaled(self.px_scale(ppem));
        let adv = scaled.h_advance(ab_glyph::GlyphId(glyph.value()));
        Some(Fixed::from_f32(adv))
    }

    fn pair_kerning(&self, left: GlyphId, right: GlyphId, ppem: u16) -> Fixed {
        let scaled = self.font.as_scaled(self.px_scale(ppem));
        let k = scaled.kern(
            ab_glyph::GlyphId(left.value()),
            ab_glyph::GlyphId(right.value()),
        );
        Fixed::from_f32(k)
    }

    fn raster(
        &self,
        glyph: GlyphId,
        layout_ppem: u16,
        output_ppem: u16,
    ) -> Option<RasterGlyph<'_>> {
        let out_ppem = output_ppem.max(1);
        let lay_ppem = layout_ppem.max(1);
        let key = (glyph.value(), out_ppem);
        let entry_ref: &Option<CachedGlyph> = unsafe {
            let map = &mut *self.cache.get();
            if !map.contains_key(&key) {
                let rendered = self.rasterize_glyph(glyph, out_ppem);
                map.insert(key, rendered);
            }
            map.get(&key)?
        };

        let cached = entry_ref.as_ref()?;
        let scale_to_layout = (lay_ppem as f32) / (out_ppem as f32);
        let offset_x = Fixed::from_f32(cached.raw_offset_x * scale_to_layout);
        let offset_y = Fixed::from_f32(cached.raw_offset_y * scale_to_layout);

        let surface = GlyphSurface::new(
            &cached.samples,
            cached.width,
            cached.height,
            cached.width,
            mirx::image::SampleLayout::A8,
            mirx::types::ByteAlignment::ONE,
            cached.surface_id,
        )
        .ok()?;
        let region = mirx::image::Region::new(0, 0, cached.width, cached.height).ok()?;
        let representation = mirx::font::FontRepresentation::coverage(8, out_ppem, 1).ok()?;

        Some(RasterGlyph {
            surface,
            region: Some(region),
            offset_x,
            offset_y,
            representation,
        })
    }

    fn metrics(&self, ppem: u16) -> FontMetrics {
        let p = ppem.max(1) as f32;
        // Optically center CJK ideographs and Latin cap-height inside `line_height`
        // (visual ink center sits ~0.43 * p above baseline) while keeping full 0.25 * p
        // descender clearance so Text labels align dead-center with MirUI Icons & controls.
        // Round metrics to whole logical pixels so vertical layout stays pixel-aligned.
        let target_lh = (p * 1.36).round().max(p);
        let ascender = (p * 1.11).round();
        let descender = ascender - target_lh;
        FontMetrics {
            ascender: Fixed::from_f32(ascender),
            descender: Fixed::from_f32(descender),
            line_height: Fixed::from_f32(target_lh),
        }
    }
}

fn load_first_available(
    candidates: &[(&str, u32)],
    family: &'static str,
    size: u16,
    face_id: u64,
) -> Option<Font> {
    for &(path, index) in candidates {
        if let Some(provider) = SystemFontProvider::from_file(path, index, face_id) {
            return Some(Font::from_provider(family, size, Rc::new(provider)));
        }
    }
    None
}

pub const FONT_BOLD: FontToken = FontToken::Custom(Cow::Borrowed("su.bold"));
pub const FONT_BOLD_CJK: FontToken = FontToken::Custom(Cow::Borrowed("su.bold_cjk"));
pub const FONT_ITALIC: FontToken = FontToken::Custom(Cow::Borrowed("su.italic"));

/// Build a `FontManager` with explicit static Latin + CJK fallback stack across macOS / Linux / Windows.
///
/// Prefers static TrueType/OpenType faces (avoiding variable fonts like `SFNS.ttf` that `ab_glyph`
/// renders at uninterpolated default outlines) so strokes, kerning, and baselines stay crisp on HiDPI.
pub fn build_font_manager() -> FontManager {
    let latin_candidates: &[(&str, u32)] = &[
        ("/System/Library/Fonts/HelveticaNeue.ttc", 0),
        ("/System/Library/Fonts/Helvetica.ttc", 0),
        ("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", 0),
        ("/usr/share/fonts/noto/NotoSans-Regular.ttf", 0),
        ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 0),
        ("C:\\Windows\\Fonts\\segoeui.ttf", 0),
        ("C:\\Windows\\Fonts\\arial.ttf", 0),
    ];

    let latin_bold_candidates: &[(&str, u32)] = &[
        ("/System/Library/Fonts/HelveticaNeue.ttc", 1),
        ("/System/Library/Fonts/Helvetica.ttc", 1),
        ("/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf", 0),
        ("/usr/share/fonts/noto/NotoSans-Bold.ttf", 0),
        ("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 0),
        ("C:\\Windows\\Fonts\\segoeuib.ttf", 0),
        ("C:\\Windows\\Fonts\\arialbd.ttf", 0),
    ];

    let latin_italic_candidates: &[(&str, u32)] = &[
        ("/System/Library/Fonts/HelveticaNeue.ttc", 2),
        ("/System/Library/Fonts/Helvetica.ttc", 2),
        ("/usr/share/fonts/truetype/noto/NotoSans-Italic.ttf", 0),
        ("/usr/share/fonts/noto/NotoSans-Italic.ttf", 0),
        ("/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf", 0),
        ("C:\\Windows\\Fonts\\segoeuii.ttf", 0),
        ("C:\\Windows\\Fonts\\ariali.ttf", 0),
    ];

    let cjk_candidates: &[(&str, u32)] = &[
        ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
        ("/System/Library/Fonts/PingFang.ttc", 0),
        ("/System/Library/Fonts/STHeiti Medium.ttc", 0),
        ("/System/Library/Fonts/STHeiti Light.ttc", 0),
        ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
        ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 0),
        ("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc", 0),
        ("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc", 0),
        ("C:\\Windows\\Fonts\\msyh.ttc", 0),
        ("C:\\Windows\\Fonts\\simhei.ttf", 0),
    ];

    let cjk_bold_candidates: &[(&str, u32)] = &[
        ("/System/Library/Fonts/Hiragino Sans GB.ttc", 1),
        ("/System/Library/Fonts/STHeiti Medium.ttc", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 0),
        ("/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc", 0),
        ("C:\\Windows\\Fonts\\msyhbd.ttf", 0),
    ];

    let mono_candidates: &[(&str, u32)] = &[
        ("/System/Library/Fonts/Menlo.ttc", 0),
        ("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", 0),
        ("/usr/share/fonts/noto/NotoSansMono-Regular.ttf", 0),
        ("C:\\Windows\\Fonts\\consola.ttf", 0),
    ];

    let cjk_font = load_first_available(cjk_candidates, "SuCJK", 15, 0x5355_0002);
    let cjk_bold_font = load_first_available(cjk_bold_candidates, "SuCJKBold", 15, 0x5355_0005)
        .or_else(|| cjk_font.clone());
    let latin_font = load_first_available(latin_candidates, "SuSans", 15, 0x5355_0001)
        .or_else(|| cjk_font.clone())
        .unwrap_or_else(Font::default);
    let latin_bold_font = load_first_available(latin_bold_candidates, "SuSansBold", 15, 0x5355_0004)
        .unwrap_or_else(|| latin_font.clone());
    let latin_italic_font =
        load_first_available(latin_italic_candidates, "SuSansItalic", 15, 0x5355_0006)
            .unwrap_or_else(|| latin_font.clone());
    let mono_font = load_first_available(mono_candidates, "SuMono", 13, 0x5355_0003)
        .unwrap_or_else(|| latin_font.clone());

    let manager = FontManager::new(MaxSize::Unbound, latin_font.clone());
    manager.add_static(FontToken::Default, latin_font);
    manager.add_static(FontToken::Heading, latin_bold_font.clone());
    manager.add_static(FontToken::Mono, mono_font);
    manager.add_static(FONT_BOLD, latin_bold_font);
    manager.add_static(FONT_ITALIC, latin_italic_font);
    if let Some(cjk) = cjk_font {
        manager.add_static(FontToken::FALLBACK, cjk);
    }
    if let Some(cjk_bold) = cjk_bold_font {
        manager.add_static(FONT_BOLD_CJK, cjk_bold);
    }
    manager
}
