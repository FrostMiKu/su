use std::borrow::Cow;
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::fs;
use std::rc::Rc;

use ab_glyph::{Font as AbFont, FontVec, PxScale, ScaleFont};
use mirui::core::cache::MaxSize;
use mirui::render::font::{
    Font, FontFaceId, FontManager, FontMetrics, FontProvider, FontStack, FontSurfaceId, FontToken,
    GlyphId, GlyphSurface, RasterGlyph,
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

pub const FONT_PRESET_SANS: u8 = 0;
pub const FONT_PRESET_SERIF: u8 = 1;
pub const FONT_PRESET_MONO: u8 = 2;
pub const DEFAULT_FONT_PRESET: u8 = FONT_PRESET_SANS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontPresetMeta {
    pub id: u8,
    pub label: &'static str,
    pub subtitle: &'static str,
}

/// Curated editorial font presets shared by Settings UI, persistence, and runtime typography.
pub const FONT_PRESETS: [FontPresetMeta; 3] = [
    FontPresetMeta {
        id: FONT_PRESET_SANS,
        label: "无衬线",
        subtitle: "现代清晰，适合日常记录",
    },
    FontPresetMeta {
        id: FONT_PRESET_SERIF,
        label: "衬线",
        subtitle: "书卷阅读感，适合长文沉淀",
    },
    FontPresetMeta {
        id: FONT_PRESET_MONO,
        label: "等宽",
        subtitle: "冷静克制，适合技术与大纲",
    },
];

const TOKEN_SANS_REGULAR: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.sans.regular"));
const TOKEN_SANS_BOLD: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.sans.bold"));
const TOKEN_SANS_ITALIC: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.sans.italic"));
const TOKEN_SANS_CJK: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.sans.cjk"));
const TOKEN_SANS_CJK_BOLD: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.sans.cjk_bold"));

const TOKEN_SERIF_REGULAR: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.serif.regular"));
const TOKEN_SERIF_BOLD: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.serif.bold"));
const TOKEN_SERIF_ITALIC: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.serif.italic"));
const TOKEN_SERIF_CJK: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.serif.cjk"));
const TOKEN_SERIF_CJK_BOLD: FontToken =
    FontToken::Custom(Cow::Borrowed("su.preset.serif.cjk_bold"));

const TOKEN_MONO_REGULAR: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.mono.regular"));
const TOKEN_MONO_BOLD: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.mono.bold"));
const TOKEN_MONO_ITALIC: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.mono.italic"));

const SANS_BODY_FALLBACKS: &[FontToken] = &[TOKEN_SANS_CJK, FontToken::FALLBACK];
const SANS_HEADING_FALLBACKS: &[FontToken] = &[TOKEN_SANS_CJK_BOLD, TOKEN_SANS_CJK, FontToken::FALLBACK];
const SERIF_BODY_FALLBACKS: &[FontToken] = &[TOKEN_SERIF_CJK, TOKEN_SANS_CJK, FontToken::FALLBACK];
const SERIF_HEADING_FALLBACKS: &[FontToken] = &[
    TOKEN_SERIF_CJK_BOLD,
    TOKEN_SERIF_CJK,
    TOKEN_SANS_CJK_BOLD,
    FontToken::FALLBACK,
];
const MONO_BODY_FALLBACKS: &[FontToken] = &[TOKEN_SANS_CJK, FontToken::FALLBACK];
const MONO_HEADING_FALLBACKS: &[FontToken] = &[TOKEN_SANS_CJK_BOLD, TOKEN_SANS_CJK, FontToken::FALLBACK];

const SANS_LATIN_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/HelveticaNeue.ttc", 0),
    ("/System/Library/Fonts/Helvetica.ttc", 0),
    ("/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", 0),
    ("/usr/share/fonts/noto/NotoSans-Regular.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 0),
    ("C:\\Windows\\Fonts\\segoeui.ttf", 0),
    ("C:\\Windows\\Fonts\\arial.ttf", 0),
];

const SANS_LATIN_BOLD_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/HelveticaNeue.ttc", 1),
    ("/System/Library/Fonts/Helvetica.ttc", 1),
    ("/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf", 0),
    ("/usr/share/fonts/noto/NotoSans-Bold.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 0),
    ("C:\\Windows\\Fonts\\segoeuib.ttf", 0),
    ("C:\\Windows\\Fonts\\arialbd.ttf", 0),
];

const SANS_LATIN_ITALIC_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/HelveticaNeue.ttc", 2),
    ("/System/Library/Fonts/Helvetica.ttc", 2),
    ("/usr/share/fonts/truetype/noto/NotoSans-Italic.ttf", 0),
    ("/usr/share/fonts/noto/NotoSans-Italic.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSans-Oblique.ttf", 0),
    ("C:\\Windows\\Fonts\\segoeuii.ttf", 0),
    ("C:\\Windows\\Fonts\\ariali.ttf", 0),
];

const SANS_CJK_CANDIDATES: &[(&str, u32)] = &[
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

const SANS_CJK_BOLD_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/Hiragino Sans GB.ttc", 2),
    ("/System/Library/Fonts/STHeiti Medium.ttc", 0),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 0),
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc", 0),
    ("C:\\Windows\\Fonts\\msyhbd.ttf", 0),
];

const SERIF_LATIN_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/Supplemental/Georgia.ttf", 0),
    ("/System/Library/Fonts/Palatino.ttc", 0),
    ("/System/Library/Fonts/Supplemental/Times New Roman.ttf", 0),
    ("/System/Library/Fonts/Times.ttc", 0),
    ("/usr/share/fonts/truetype/noto/NotoSerif-Regular.ttf", 0),
    ("/usr/share/fonts/noto/NotoSerif-Regular.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf", 0),
    ("C:\\Windows\\Fonts\\georgia.ttf", 0),
    ("C:\\Windows\\Fonts\\times.ttf", 0),
];

const SERIF_LATIN_BOLD_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/Supplemental/Georgia Bold.ttf", 0),
    ("/System/Library/Fonts/Palatino.ttc", 2),
    ("/System/Library/Fonts/Supplemental/Times New Roman Bold.ttf", 0),
    ("/usr/share/fonts/truetype/noto/NotoSerif-Bold.ttf", 0),
    ("/usr/share/fonts/noto/NotoSerif-Bold.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf", 0),
    ("C:\\Windows\\Fonts\\georgiab.ttf", 0),
    ("C:\\Windows\\Fonts\\timesbd.ttf", 0),
];

const SERIF_LATIN_ITALIC_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/Supplemental/Georgia Italic.ttf", 0),
    ("/System/Library/Fonts/Palatino.ttc", 1),
    ("/System/Library/Fonts/Supplemental/Times New Roman Italic.ttf", 0),
    ("/usr/share/fonts/truetype/noto/NotoSerif-Italic.ttf", 0),
    ("/usr/share/fonts/noto/NotoSerif-Italic.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSerif-Italic.ttf", 0),
    ("C:\\Windows\\Fonts\\georgiai.ttf", 0),
    ("C:\\Windows\\Fonts\\timesi.ttf", 0),
];

const SERIF_CJK_CANDIDATES: &[(&str, u32)] = &[
    // Songti.ttc face 6 = Songti SC Regular (face 0 is Black).
    ("/System/Library/Fonts/Supplemental/Songti.ttc", 6),
    ("/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc", 0),
    ("/usr/share/fonts/noto-cjk/NotoSerifCJK-Regular.ttc", 0),
    ("C:\\Windows\\Fonts\\simsun.ttc", 0),
];

const SERIF_CJK_BOLD_CANDIDATES: &[(&str, u32)] = &[
    // Songti.ttc face 1 = Songti SC Bold.
    ("/System/Library/Fonts/Supplemental/Songti.ttc", 1),
    ("/usr/share/fonts/opentype/noto/NotoSerifCJK-Bold.ttc", 0),
    ("/usr/share/fonts/noto-cjk/NotoSerifCJK-Bold.ttc", 0),
    ("C:\\Windows\\Fonts\\simsun.ttc", 0),
];

const MONO_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/Menlo.ttc", 0),
    ("/System/Library/Fonts/Supplemental/Courier New.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", 0),
    ("/usr/share/fonts/noto/NotoSansMono-Regular.ttf", 0),
    ("C:\\Windows\\Fonts\\consola.ttf", 0),
];

const MONO_BOLD_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/Menlo.ttc", 1),
    ("/System/Library/Fonts/Supplemental/Courier New Bold.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf", 0),
    ("/usr/share/fonts/noto/NotoSansMono-Bold.ttf", 0),
    ("C:\\Windows\\Fonts\\consolab.ttf", 0),
];

const MONO_ITALIC_CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/Menlo.ttc", 2),
    ("/System/Library/Fonts/Supplemental/Courier New Italic.ttf", 0),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Oblique.ttf", 0),
    ("/usr/share/fonts/noto/NotoSansMono-Regular.ttf", 0),
    ("C:\\Windows\\Fonts\\consolai.ttf", 0),
];

pub fn clamp_font_preset(preset: u8) -> u8 {
    preset.min((FONT_PRESETS.len() - 1) as u8)
}

/// Inherited body `FontStack` for the chosen preset (used on root `app_shell` and Settings preview cards).
pub fn body_font_stack(preset: u8) -> FontStack {
    match clamp_font_preset(preset) {
        FONT_PRESET_SERIF => {
            FontStack::new(TOKEN_SERIF_REGULAR).with_fallbacks(Cow::Borrowed(SERIF_BODY_FALLBACKS))
        }
        FONT_PRESET_MONO => {
            FontStack::new(TOKEN_MONO_REGULAR).with_fallbacks(Cow::Borrowed(MONO_BODY_FALLBACKS))
        }
        _ => FontStack::new(TOKEN_SANS_REGULAR).with_fallbacks(Cow::Borrowed(SANS_BODY_FALLBACKS)),
    }
}

/// True-bold heading `FontStack` for daily journal titles and page headings in the chosen preset.
pub fn heading_font_stack(preset: u8) -> FontStack {
    match clamp_font_preset(preset) {
        FONT_PRESET_SERIF => {
            FontStack::new(TOKEN_SERIF_BOLD).with_fallbacks(Cow::Borrowed(SERIF_HEADING_FALLBACKS))
        }
        FONT_PRESET_MONO => {
            FontStack::new(TOKEN_MONO_BOLD).with_fallbacks(Cow::Borrowed(MONO_HEADING_FALLBACKS))
        }
        _ => FontStack::new(TOKEN_SANS_BOLD).with_fallbacks(Cow::Borrowed(SANS_HEADING_FALLBACKS)),
    }
}

fn preset_tokens(preset: u8) -> (FontToken, FontToken, FontToken, FontToken, FontToken) {
    match clamp_font_preset(preset) {
        FONT_PRESET_SERIF => (
            TOKEN_SERIF_REGULAR,
            TOKEN_SERIF_BOLD,
            TOKEN_SERIF_ITALIC,
            TOKEN_SERIF_CJK,
            TOKEN_SERIF_CJK_BOLD,
        ),
        FONT_PRESET_MONO => (
            TOKEN_MONO_REGULAR,
            TOKEN_MONO_BOLD,
            TOKEN_MONO_ITALIC,
            TOKEN_SANS_CJK,
            TOKEN_SANS_CJK_BOLD,
        ),
        _ => (
            TOKEN_SANS_REGULAR,
            TOKEN_SANS_BOLD,
            TOKEN_SANS_ITALIC,
            TOKEN_SANS_CJK,
            TOKEN_SANS_CJK_BOLD,
        ),
    }
}

/// Switch active `FontToken::Default` / `FONT_BOLD` / `FONT_ITALIC` / `FontToken::FALLBACK` / `FONT_BOLD_CJK`
/// registrations to match `preset`. Returns `true` when the active preset changed.
pub fn sync_active_font_preset(manager: &FontManager, preset: u8) -> bool {
    let (reg_tok, bold_tok, italic_tok, cjk_tok, cjk_bold_tok) = preset_tokens(preset);
    let target_reg = manager.resolve(reg_tok.cache_key()).as_ref().clone();
    let current_default_id = manager
        .resolve(FontToken::Default.cache_key())
        .provider()
        .face_id();
    let target_cjk = manager.resolve(cjk_tok.cache_key()).as_ref().clone();
    let current_fallback_id = manager
        .resolve(FontToken::FALLBACK.cache_key())
        .provider()
        .face_id();

    if current_default_id == target_reg.provider().face_id()
        && current_fallback_id == target_cjk.provider().face_id()
    {
        return false;
    }

    let target_bold = manager.resolve(bold_tok.cache_key()).as_ref().clone();
    let target_italic = manager.resolve(italic_tok.cache_key()).as_ref().clone();
    let target_cjk_bold = manager.resolve(cjk_bold_tok.cache_key()).as_ref().clone();

    manager.set_fallback(target_reg.clone());
    manager.add_static(FontToken::Default, target_reg);
    manager.add_static(FontToken::Heading, target_bold.clone());
    manager.add_static(FONT_BOLD, target_bold);
    manager.add_static(FONT_ITALIC, target_italic);
    manager.add_static(FontToken::FALLBACK, target_cjk);
    manager.add_static(FONT_BOLD_CJK, target_cjk_bold);
    true
}

/// Build a `FontManager` with explicit static Latin + CJK fallback stack across macOS / Linux / Windows
/// plus lazily-loaded Serif and Mono presets for live font switching in Settings.
///
/// Prefers static TrueType/OpenType faces (avoiding variable fonts like `SFNS.ttf` that `ab_glyph`
/// renders at uninterpolated default outlines) so strokes, kerning, and baselines stay crisp on HiDPI.
pub fn build_font_manager() -> FontManager {
    let sans_cjk = load_first_available(SANS_CJK_CANDIDATES, "SuSansCJK", 15, 0x5355_0002);
    let sans_cjk_bold = load_first_available(SANS_CJK_BOLD_CANDIDATES, "SuSansCJKBold", 15, 0x5355_0005)
        .or_else(|| sans_cjk.clone());
    let sans_latin = load_first_available(SANS_LATIN_CANDIDATES, "SuSans", 15, 0x5355_0001)
        .or_else(|| sans_cjk.clone())
        .unwrap_or_else(Font::default);
    let sans_latin_bold =
        load_first_available(SANS_LATIN_BOLD_CANDIDATES, "SuSansBold", 15, 0x5355_0004)
            .unwrap_or_else(|| sans_latin.clone());
    let sans_latin_italic =
        load_first_available(SANS_LATIN_ITALIC_CANDIDATES, "SuSansItalic", 15, 0x5355_0006)
            .unwrap_or_else(|| sans_latin.clone());
    let mono_code = load_first_available(MONO_CANDIDATES, "SuMonoCode", 13, 0x5355_0003)
        .unwrap_or_else(|| sans_latin.clone());

    let manager = FontManager::new(MaxSize::Unbound, sans_latin.clone());

    // Default active tokens (Sans preset)
    manager.add_static(FontToken::Default, sans_latin.clone());
    manager.add_static(FontToken::Heading, sans_latin_bold.clone());
    manager.add_static(FontToken::Mono, mono_code);
    manager.add_static(FONT_BOLD, sans_latin_bold.clone());
    manager.add_static(FONT_ITALIC, sans_latin_italic.clone());
    if let Some(cjk) = sans_cjk.clone() {
        manager.add_static(FontToken::FALLBACK, cjk.clone());
        manager.add_static(TOKEN_SANS_CJK, cjk);
    }
    if let Some(cjk_bold) = sans_cjk_bold.clone() {
        manager.add_static(FONT_BOLD_CJK, cjk_bold.clone());
        manager.add_static(TOKEN_SANS_CJK_BOLD, cjk_bold);
    }

    // Sans preset tokens
    manager.add_static(TOKEN_SANS_REGULAR, sans_latin.clone());
    manager.add_static(TOKEN_SANS_BOLD, sans_latin_bold.clone());
    manager.add_static(TOKEN_SANS_ITALIC, sans_latin_italic);

    // Serif preset tokens (lazily loaded on first preview or selection)
    let sans_latin_fb = sans_latin.clone();
    let sans_bold_fb = sans_latin_bold.clone();
    let sans_cjk_fb = sans_cjk.clone();
    let sans_cjk_bold_fb = sans_cjk_bold.clone();
    manager.add_factory(TOKEN_SERIF_REGULAR, move || {
        load_first_available(SERIF_LATIN_CANDIDATES, "SuSerif", 15, 0x5355_1001)
            .or(Some(sans_latin_fb))
    });
    manager.add_factory(TOKEN_SERIF_BOLD, move || {
        load_first_available(SERIF_LATIN_BOLD_CANDIDATES, "SuSerifBold", 15, 0x5355_1004)
            .or(Some(sans_bold_fb))
    });
    let sans_latin_fb2 = sans_latin.clone();
    manager.add_factory(TOKEN_SERIF_ITALIC, move || {
        load_first_available(SERIF_LATIN_ITALIC_CANDIDATES, "SuSerifItalic", 15, 0x5355_1006)
            .or(Some(sans_latin_fb2))
    });
    manager.add_factory(TOKEN_SERIF_CJK, move || {
        load_first_available(SERIF_CJK_CANDIDATES, "SuSerifCJK", 15, 0x5355_1002).or(sans_cjk_fb)
    });
    manager.add_factory(TOKEN_SERIF_CJK_BOLD, move || {
        load_first_available(SERIF_CJK_BOLD_CANDIDATES, "SuSerifCJKBold", 15, 0x5355_1005)
            .or(sans_cjk_bold_fb)
    });

    // Mono body preset tokens (lazily loaded on first preview or selection)
    let sans_latin_fb3 = sans_latin.clone();
    let sans_bold_fb2 = sans_latin_bold;
    manager.add_factory(TOKEN_MONO_REGULAR, move || {
        load_first_available(MONO_CANDIDATES, "SuMonoBody", 15, 0x5355_2001).or(Some(sans_latin_fb3))
    });
    manager.add_factory(TOKEN_MONO_BOLD, move || {
        load_first_available(MONO_BOLD_CANDIDATES, "SuMonoBodyBold", 15, 0x5355_2004)
            .or(Some(sans_bold_fb2))
    });
    manager.add_factory(TOKEN_MONO_ITALIC, move || {
        load_first_available(MONO_ITALIC_CANDIDATES, "SuMonoBodyItalic", 15, 0x5355_2006)
            .or(Some(sans_latin))
    });

    manager
}
