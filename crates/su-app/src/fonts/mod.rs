mod bold;
mod catalog;
mod choice;
pub(crate) mod emoji;
mod raster;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mirui::core::cache::MaxSize;
use mirui::render::font::{
    Font, FontManager, FontStack, FontToken, RuntimeTtfBytes, RuntimeTtfFontProvider,
};

use catalog::FontFileFace;
pub use catalog::system_font_families;
pub use choice::{FontChoice, FontRole};

const LATIN_ATLAS_BUDGET: usize = 1024 * 1024;
const CJK_ATLAS_BUDGET: usize = 2 * 1024 * 1024;

thread_local! {
    /// Share backing font bytes across faces in the same `.ttc` collection so
    /// loading Regular/Bold/Italic from one collection only maps or reads once.
    static FONT_FILE_BYTES: RefCell<HashMap<PathBuf, RuntimeTtfBytes>> = RefCell::new(HashMap::new());
}

#[cfg(all(unix, target_has_atomic = "ptr"))]
fn is_read_only_system_font_path(path: &Path) -> bool {
    const SYSTEM_DIRS: &[&str] = &[
        "/System/Library/Fonts",
        "/Library/Fonts",
        "/usr/share/fonts",
        "/usr/local/share/fonts",
    ];
    SYSTEM_DIRS.iter().any(|dir| path.starts_with(dir))
}

pub(crate) fn load_shared_font_bytes(path: &Path) -> Option<RuntimeTtfBytes> {
    FONT_FILE_BYTES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(existing) = cache.get(path) {
            return Some(existing.clone());
        }
        #[cfg(all(unix, target_has_atomic = "ptr"))]
        let mapped = if is_read_only_system_font_path(path) {
            // SAFETY: `path` is under an OS-managed system font directory (e.g.
            // `/System/Library/Fonts`, `/Library/Fonts`, `/usr/share/fonts`) whose
            // font files are immutable for the lifetime of the process and are not
            // modified or truncated in place.
            unsafe { RuntimeTtfBytes::from_file_mmap(path) }.ok()
        } else {
            None
        };
        #[cfg(not(all(unix, target_has_atomic = "ptr")))]
        let mapped: Option<RuntimeTtfBytes> = None;

        let bytes = mapped.or_else(|| {
            let raw: Rc<[u8]> = fs::read(path).ok()?.into();
            Some(RuntimeTtfBytes::from(raw))
        })?;
        cache.insert(path.to_path_buf(), bytes.clone());
        Some(bytes)
    })
}

fn load_runtime_font(
    path: &Path,
    face_index: u32,
    family: impl Into<Cow<'static, str>>,
    size: u16,
    budget_bytes: usize,
    synthesize_bold: bool,
) -> Option<Font> {
    let bytes = load_shared_font_bytes(path)?;
    let provider = RuntimeTtfFontProvider::from_bytes(bytes.clone(), face_index)
        .ok()?
        .with_budget_bytes(budget_bytes);
    let font = provider.into_font(family, size);
    Some(if synthesize_bold {
        bold::synthesize(font, bytes, face_index, budget_bytes)
    } else {
        font
    })
}

fn load_first_available(
    candidates: &[(&str, u32)],
    family: &'static str,
    size: u16,
    budget_bytes: usize,
) -> Option<Font> {
    candidates.iter().find_map(|&(path, index)| {
        load_runtime_font(Path::new(path), index, family, size, budget_bytes, false)
    })
}

fn load_bold(
    candidates: &[(&str, u32)],
    regular: &[(&str, u32)],
    family: &'static str,
    size: u16,
    budget_bytes: usize,
) -> Option<Font> {
    load_first_available(candidates, family, size, budget_bytes).or_else(|| {
        regular.iter().find_map(|&(path, index)| {
            load_runtime_font(Path::new(path), index, family, size, budget_bytes, true)
        })
    })
}

pub const FONT_BOLD: FontToken = FontToken::Custom(Cow::Borrowed("su.bold"));
pub const FONT_BOLD_CJK: FontToken = FontToken::Custom(Cow::Borrowed("su.bold_cjk"));
pub const FONT_ITALIC: FontToken = FontToken::Custom(Cow::Borrowed("su.italic"));
pub const FONT_BODY_CJK: FontToken = FontToken::custom("su.body_cjk");
pub const FONT_HEADING_CJK: FontToken = FontToken::custom("su.heading_cjk");

/// Marks a MirUI node whose font stack changes with the corresponding preference.
#[mirui::component]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontHost(pub FontRole);

const TOKEN_SANS_REGULAR: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.sans.regular"));
const TOKEN_SANS_BOLD: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.sans.bold"));
const TOKEN_SANS_ITALIC: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.sans.italic"));
const TOKEN_SANS_CJK: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.sans.cjk"));
pub(crate) const TOKEN_SANS_CJK_BOLD: FontToken =
    FontToken::Custom(Cow::Borrowed("su.preset.sans.cjk_bold"));

const TOKEN_SERIF_REGULAR: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.serif.regular"));
const TOKEN_SERIF_BOLD: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.serif.bold"));
const TOKEN_SERIF_ITALIC: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.serif.italic"));
const TOKEN_SERIF_CJK: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.serif.cjk"));
const TOKEN_SERIF_CJK_BOLD: FontToken =
    FontToken::Custom(Cow::Borrowed("su.preset.serif.cjk_bold"));

const TOKEN_MONO_REGULAR: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.mono.regular"));
pub(crate) const TOKEN_MONO_BOLD: FontToken =
    FontToken::Custom(Cow::Borrowed("su.preset.mono.bold"));
const TOKEN_MONO_ITALIC: FontToken = FontToken::Custom(Cow::Borrowed("su.preset.mono.italic"));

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

struct FaceTokens {
    regular: FontToken,
    bold: FontToken,
    italic: FontToken,
    cjk: FontToken,
    cjk_bold: FontToken,
}

impl FontChoice {
    fn tokens(self) -> FaceTokens {
        match self {
            Self::Sans => FaceTokens {
                regular: TOKEN_SANS_REGULAR,
                bold: TOKEN_SANS_BOLD,
                italic: TOKEN_SANS_ITALIC,
                cjk: TOKEN_SANS_CJK,
                cjk_bold: TOKEN_SANS_CJK_BOLD,
            },
            Self::Serif => FaceTokens {
                regular: TOKEN_SERIF_REGULAR,
                bold: TOKEN_SERIF_BOLD,
                italic: TOKEN_SERIF_ITALIC,
                cjk: TOKEN_SERIF_CJK,
                cjk_bold: TOKEN_SERIF_CJK_BOLD,
            },
            Self::Mono => FaceTokens {
                regular: TOKEN_MONO_REGULAR,
                bold: TOKEN_MONO_BOLD,
                italic: TOKEN_MONO_ITALIC,
                ..Self::Sans.tokens()
            },
            Self::System(family) => {
                let regular = custom_token(&family.regular);
                let bold =
                    family.bold.as_ref().map(custom_token).unwrap_or_else(|| {
                        FontToken::dynamic(format!("{}.bold", regular.cache_key()))
                    });
                let italic = family
                    .italic
                    .as_ref()
                    .map(custom_token)
                    .unwrap_or_else(|| regular.clone());
                FaceTokens {
                    regular,
                    bold,
                    italic,
                    ..Self::Sans.tokens()
                }
            }
        }
    }

    /// Missing glyphs use this selection's own fallback, independent of the other roles.
    pub fn stack(self, role: FontRole) -> FontStack {
        let faces = self.tokens();
        if role == FontRole::Heading {
            FontStack::new(faces.bold).with_fallbacks(vec![
                faces.cjk_bold,
                faces.cjk,
                TOKEN_SANS_BOLD,
                emoji::TOKEN,
            ])
        } else {
            FontStack::new(faces.regular).with_fallbacks(vec![
                faces.cjk,
                TOKEN_SANS_REGULAR,
                emoji::TOKEN,
            ])
        }
    }

    /// Load only the faces used by this role. Rich text and native text use the same faces.
    pub fn activate(self, manager: &FontManager, role: FontRole) {
        let faces = self.tokens();
        if let Self::System(family) = self {
            let budget = if family.has_cjk {
                CJK_ATLAS_BUDGET
            } else {
                LATIN_ATLAS_BUDGET
            };
            let register = |token: &FontToken, face: &FontFileFace, synthesize_bold| {
                if manager.resident(token.cache_key()).is_none()
                    && let Some(font) = load_runtime_font(
                        &face.path,
                        face.face_index,
                        family.name.clone(),
                        16,
                        budget,
                        synthesize_bold,
                    )
                {
                    manager.add_resident(token.clone(), font);
                }
            };
            if role != FontRole::Heading {
                register(&faces.regular, &family.regular, false);
            }
            if role != FontRole::Ui {
                let bold = family.bold.as_ref();
                register(&faces.bold, bold.unwrap_or(&family.regular), bold.is_none());
            }
            if role == FontRole::Body
                && let Some(italic) = &family.italic
            {
                register(&faces.italic, italic, false);
            }
        }

        let bind = |alias: FontToken, source: FontToken| {
            let font = manager.resolve(source.cache_key());
            manager.add_static(alias, font.as_ref().clone());
        };
        match role {
            FontRole::Ui => {}
            FontRole::Heading => {
                bind(FontToken::Heading, faces.bold);
                bind(FONT_HEADING_CJK, faces.cjk_bold);
            }
            FontRole::Body => {
                bind(FontToken::Default, faces.regular);
                bind(FONT_BOLD, faces.bold);
                bind(FONT_ITALIC, faces.italic);
                bind(FONT_BODY_CJK, faces.cjk);
                bind(FONT_BOLD_CJK, faces.cjk_bold);
            }
        }
    }
}

fn custom_token(face: &FontFileFace) -> FontToken {
    FontToken::dynamic(format!("su.custom.{:x}", custom_face_id(face)))
}

fn custom_face_id(face: &FontFileFace) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in face.path.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash ^= u64::from(face.face_index);
    hash = hash.wrapping_mul(0x0100_0000_01b3);
    // Keep custom face IDs in a disjoint namespace from built-in preset IDs (0x5355_xxxx).
    (hash & 0x0000_FFFF_FFFF_FFFF) | 0x5356_0000_0000_0000
}

/// Build a `FontManager` with explicit static Latin + CJK fallback stack across macOS / Linux / Windows
/// plus lazily-loaded Serif and Mono presets for live font switching in Settings.
///
/// Uses MirUI's native paged-atlas `RuntimeTtfFontProvider` backed by shared per-file buffers
/// so multiple faces from the same `.ttc` collection reuse one allocation in memory.
pub fn build_font_manager() -> FontManager {
    let sans_cjk = load_first_available(SANS_CJK_CANDIDATES, "SuSansCJK", 15, CJK_ATLAS_BUDGET);
    let sans_cjk_bold = load_bold(
        SANS_CJK_BOLD_CANDIDATES,
        SANS_CJK_CANDIDATES,
        "SuSansCJKBold",
        15,
        CJK_ATLAS_BUDGET,
    );
    let sans_latin = load_first_available(SANS_LATIN_CANDIDATES, "SuSans", 15, LATIN_ATLAS_BUDGET)
        .or_else(|| sans_cjk.clone())
        .unwrap_or_default();
    let sans_latin_bold = load_bold(
        SANS_LATIN_BOLD_CANDIDATES,
        SANS_LATIN_CANDIDATES,
        "SuSansBold",
        15,
        LATIN_ATLAS_BUDGET,
    )
    .unwrap_or_else(|| sans_latin.clone());
    let sans_latin_italic = load_first_available(
        SANS_LATIN_ITALIC_CANDIDATES,
        "SuSansItalic",
        15,
        LATIN_ATLAS_BUDGET,
    )
    .unwrap_or_else(|| sans_latin.clone());
    let mono_code = load_first_available(MONO_CANDIDATES, "SuMonoCode", 13, LATIN_ATLAS_BUDGET)
        .unwrap_or_else(|| sans_latin.clone());

    let manager = FontManager::new(MaxSize::Unbound, sans_latin.clone());

    manager.add_static(FontToken::Mono, mono_code);
    manager.add_static(emoji::TOKEN, emoji::font(sans_latin.clone()));
    if let Some(cjk) = sans_cjk.clone() {
        manager.add_static(FontToken::FALLBACK, cjk.clone());
        manager.add_static(TOKEN_SANS_CJK, cjk);
    }
    if let Some(cjk_bold) = sans_cjk_bold.clone() {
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
        load_first_available(SERIF_LATIN_CANDIDATES, "SuSerif", 15, LATIN_ATLAS_BUDGET)
            .or(Some(sans_latin_fb))
    });
    manager.add_factory(TOKEN_SERIF_BOLD, move || {
        load_bold(
            SERIF_LATIN_BOLD_CANDIDATES,
            SERIF_LATIN_CANDIDATES,
            "SuSerifBold",
            15,
            LATIN_ATLAS_BUDGET,
        )
        .or(Some(sans_bold_fb))
    });
    let sans_latin_fb2 = sans_latin.clone();
    manager.add_factory(TOKEN_SERIF_ITALIC, move || {
        load_first_available(
            SERIF_LATIN_ITALIC_CANDIDATES,
            "SuSerifItalic",
            15,
            LATIN_ATLAS_BUDGET,
        )
        .or(Some(sans_latin_fb2))
    });
    manager.add_factory(TOKEN_SERIF_CJK, move || {
        load_first_available(SERIF_CJK_CANDIDATES, "SuSerifCJK", 15, CJK_ATLAS_BUDGET)
            .or(sans_cjk_fb)
    });
    manager.add_factory(TOKEN_SERIF_CJK_BOLD, move || {
        load_bold(
            SERIF_CJK_BOLD_CANDIDATES,
            SERIF_CJK_CANDIDATES,
            "SuSerifCJKBold",
            15,
            CJK_ATLAS_BUDGET,
        )
        .or(sans_cjk_bold_fb)
    });

    // Mono body preset tokens (lazily loaded on first preview or selection)
    let sans_latin_fb3 = sans_latin.clone();
    let sans_bold_fb2 = sans_latin_bold;
    manager.add_factory(TOKEN_MONO_REGULAR, move || {
        load_first_available(MONO_CANDIDATES, "SuMonoBody", 15, LATIN_ATLAS_BUDGET)
            .or(Some(sans_latin_fb3))
    });
    manager.add_factory(TOKEN_MONO_BOLD, move || {
        load_bold(
            MONO_BOLD_CANDIDATES,
            MONO_CANDIDATES,
            "SuMonoBodyBold",
            15,
            LATIN_ATLAS_BUDGET,
        )
        .or(Some(sans_bold_fb2))
    });
    manager.add_factory(TOKEN_MONO_ITALIC, move || {
        load_first_available(
            MONO_ITALIC_CANDIDATES,
            "SuMonoBodyItalic",
            15,
            LATIN_ATLAS_BUDGET,
        )
        .or(Some(sans_latin))
    });

    for role in FontRole::ALL {
        FontChoice::default().activate(&manager, role);
    }
    manager
}
