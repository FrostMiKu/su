use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// One physical face inside a TrueType / OpenType / TrueType Collection font file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFileFace {
    pub path: PathBuf,
    pub face_index: u32,
}

/// Discovered installed font family with resolved regular/bold/italic faces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemFontFamily {
    /// Canonical English/Latin family name persisted in `UiPrefs`.
    pub name: String,
    /// User-facing label (e.g. `"仿宋 · FangSong"` when a localized Chinese name exists).
    pub display_name: String,
    pub regular: FontFileFace,
    pub bold: Option<FontFileFace>,
    pub italic: Option<FontFileFace>,
    pub has_cjk: bool,
    pub is_user_font: bool,
}

static SYSTEM_FONT_CATALOG: OnceLock<Vec<SystemFontFamily>> = OnceLock::new();

/// Lazily discover and cache usable installed system & user fonts (runs at most once per process).
pub fn system_font_families() -> &'static [SystemFontFamily] {
    SYSTEM_FONT_CATALOG.get_or_init(discover_system_fonts)
}

/// Look up a discovered installed font family by canonical `name` (case-insensitive fallback).
pub fn find_system_font(name: &str) -> Option<&'static SystemFontFamily> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let catalog = system_font_families();
    catalog
        .iter()
        .find(|f| f.name == trimmed)
        .or_else(|| catalog.iter().find(|f| f.name.eq_ignore_ascii_case(trimmed)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FaceRole {
    Regular,
    Bold,
    Italic,
    Other,
}

struct FamilyAccumulator {
    name: String,
    zh_name: Option<String>,
    regular: Option<(u8, FontFileFace)>,
    bold: Option<(u8, FontFileFace)>,
    italic: Option<(u8, FontFileFace)>,
    fallback: Option<FontFileFace>,
    has_cjk: bool,
    is_user_font: bool,
}

fn discover_system_fonts() -> Vec<SystemFontFamily> {
    let mut dirs: Vec<(PathBuf, bool)> = Vec::new();
    collect_os_font_dirs(&mut dirs);

    let mut files: Vec<(PathBuf, bool)> = Vec::new();
    for (dir, is_user) in dirs {
        collect_font_files(&dir, is_user, 0, &mut files);
    }

    let mut acc_map: HashMap<String, FamilyAccumulator> = HashMap::new();
    for (path, is_user_font) in files {
        for parsed in inspect_font_file(&path) {
            if is_excluded_family(&parsed.family) {
                continue;
            }
            if !parsed.has_latin && !parsed.has_cjk {
                continue;
            }
            let face = FontFileFace {
                path: path.clone(),
                face_index: parsed.face_index,
            };
            let entry = acc_map
                .entry(parsed.family.clone())
                .or_insert_with(|| FamilyAccumulator {
                    name: parsed.family.clone(),
                    zh_name: None,
                    regular: None,
                    bold: None,
                    italic: None,
                    fallback: None,
                    has_cjk: false,
                    is_user_font,
                });
            entry.is_user_font |= is_user_font;
            entry.has_cjk |= parsed.has_cjk;
            if entry.zh_name.is_none() && parsed.zh_family.is_some() {
                entry.zh_name = parsed.zh_family;
            }
            if entry.fallback.is_none() {
                entry.fallback = Some(face.clone());
            }

            let (role, priority) = classify_subfamily(&parsed.subfamily);
            match role {
                FaceRole::Regular => {
                    if entry.regular.as_ref().is_none_or(|(p, _)| priority < *p) {
                        entry.regular = Some((priority, face));
                    }
                }
                FaceRole::Bold => {
                    if entry.bold.as_ref().is_none_or(|(p, _)| priority < *p) {
                        entry.bold = Some((priority, face));
                    }
                }
                FaceRole::Italic => {
                    if entry.italic.as_ref().is_none_or(|(p, _)| priority < *p) {
                        entry.italic = Some((priority, face));
                    }
                }
                FaceRole::Other => {}
            }
        }
    }

    let mut out: Vec<SystemFontFamily> = acc_map
        .into_values()
        .filter_map(|acc| {
            let regular = acc.regular.map(|(_, f)| f).or(acc.fallback)?;
            let display_name = match acc.zh_name {
                Some(zh) if !zh.is_empty() && zh != acc.name => format!("{zh} · {}", acc.name),
                _ => acc.name.clone(),
            };
            Some(SystemFontFamily {
                name: acc.name,
                display_name,
                regular,
                bold: acc.bold.map(|(_, f)| f),
                italic: acc.italic.map(|(_, f)| f),
                has_cjk: acc.has_cjk,
                is_user_font: acc.is_user_font,
            })
        })
        .collect();

    out.sort_by(|a, b| {
        b.has_cjk
            .cmp(&a.has_cjk)
            .then_with(|| b.is_user_font.cmp(&a.is_user_font))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

fn collect_os_font_dirs(out: &mut Vec<(PathBuf, bool)>) {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            out.push((PathBuf::from(home).join("Library/Fonts"), true));
        }
        out.push((PathBuf::from("/Library/Fonts"), true));
        out.push((PathBuf::from("/System/Library/Fonts"), false));
        out.push((PathBuf::from("/System/Library/Fonts/Supplemental"), false));
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            out.push((home.join(".local/share/fonts"), true));
            out.push((home.join(".fonts"), true));
        }
        out.push((PathBuf::from("/usr/local/share/fonts"), false));
        out.push((PathBuf::from("/usr/share/fonts"), false));
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            out.push((
                PathBuf::from(local).join("Microsoft\\Windows\\Fonts"),
                true,
            ));
        }
        out.push((PathBuf::from("C:\\Windows\\Fonts"), false));
    }
}

fn collect_font_files(dir: &Path, is_user: bool, depth: usize, out: &mut Vec<(PathBuf, bool)>) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_font_files(&path, is_user, depth + 1, out);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let lower = ext.to_ascii_lowercase();
            if matches!(lower.as_str(), "ttf" | "otf" | "ttc") {
                out.push((path, is_user));
            }
        }
    }
}

struct ParsedFace {
    face_index: u32,
    family: String,
    zh_family: Option<String>,
    subfamily: String,
    has_latin: bool,
    has_cjk: bool,
}

fn inspect_font_file(path: &Path) -> Vec<ParsedFace> {
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let mut header = [0u8; 12];
    if file.read_exact(&mut header).is_err() {
        return Vec::new();
    }

    let offsets: Vec<u32> = match &header[0..4] {
        b"ttcf" => {
            let count = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
            if count == 0 || count > 64 {
                return Vec::new();
            }
            let mut buf = vec![0u8; (count as usize) * 4];
            if file.read_exact(&mut buf).is_err() {
                return Vec::new();
            }
            buf.as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_be_bytes(*c))
                .collect()
        }
        b"\x00\x01\x00\x00" | b"OTTO" | b"true" => vec![0],
        _ => return Vec::new(),
    };

    let mut out = Vec::new();
    for (idx, offset) in offsets.into_iter().enumerate() {
        if let Some(parsed) = inspect_sfnt_face(&mut file, u64::from(offset), idx as u32) {
            out.push(parsed);
        }
    }
    out
}

fn inspect_sfnt_face(file: &mut File, offset: u64, face_index: u32) -> Option<ParsedFace> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut sfnt = [0u8; 12];
    file.read_exact(&mut sfnt).ok()?;
    let num_tables = u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize;
    if num_tables == 0 || num_tables > 128 {
        return None;
    }

    let mut records = vec![0u8; num_tables * 16];
    file.read_exact(&mut records).ok()?;

    let mut name_loc: Option<(u64, usize)> = None;
    let mut cmap_loc: Option<(u64, usize)> = None;
    for rec in records.as_chunks::<16>().0 {
        let tag = &rec[0..4];
        let tbl_off = u64::from(u32::from_be_bytes([rec[8], rec[9], rec[10], rec[11]]));
        let tbl_len = u32::from_be_bytes([rec[12], rec[13], rec[14], rec[15]]) as usize;
        if tag == b"name" && tbl_len <= 1024 * 1024 {
            name_loc = Some((tbl_off, tbl_len));
        } else if tag == b"cmap" && tbl_len <= 4 * 1024 * 1024 {
            cmap_loc = Some((tbl_off, tbl_len));
        }
    }

    let (name_off, name_len) = name_loc?;
    let (cmap_off, cmap_len) = cmap_loc?;

    let (has_latin, has_cjk) = inspect_cmap_coverage(file, cmap_off, cmap_len)?;
    if !has_latin && !has_cjk {
        return None;
    }

    let (family, zh_family, subfamily) = inspect_name_table(file, name_off, name_len)?;
    if family.is_empty() || family.starts_with('.') {
        return None;
    }

    Some(ParsedFace {
        face_index,
        family,
        zh_family,
        subfamily,
        has_latin,
        has_cjk,
    })
}

fn inspect_name_table(
    file: &mut File,
    offset: u64,
    len: usize,
) -> Option<(String, Option<String>, String)> {
    if len < 6 {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut data = vec![0u8; len];
    file.read_exact(&mut data).ok()?;

    let count = u16::from_be_bytes([data[2], data[3]]) as usize;
    let string_offset = u16::from_be_bytes([data[4], data[5]]) as usize;

    let mut family_typo: Option<String> = None;
    let mut family_basic: Option<String> = None;
    let mut zh_typo: Option<String> = None;
    let mut zh_basic: Option<String> = None;
    let mut sub_typo: Option<String> = None;
    let mut sub_basic: Option<String> = None;

    for i in 0..count {
        let base = 6 + i * 12;
        if base + 12 > data.len() {
            break;
        }
        let pid = u16::from_be_bytes([data[base], data[base + 1]]);
        let lid = u16::from_be_bytes([data[base + 4], data[base + 5]]);
        let nid = u16::from_be_bytes([data[base + 6], data[base + 7]]);
        let slen = u16::from_be_bytes([data[base + 8], data[base + 9]]) as usize;
        let soff = u16::from_be_bytes([data[base + 10], data[base + 11]]) as usize;
        let start = string_offset.saturating_add(soff);
        let end = start.saturating_add(slen);
        if end > data.len() || slen == 0 {
            continue;
        }
        let raw = &data[start..end];

        let decode = |raw: &[u8], pid: u16| -> Option<String> {
            let s = if pid == 3 || pid == 0 {
                let units: Vec<u16> = raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
                String::from_utf16(&units).ok()?
            } else if pid == 1 {
                raw.iter()
                    .filter(|&&b| b.is_ascii() && !b.is_ascii_control())
                    .map(|&b| b as char)
                    .collect()
            } else {
                return None;
            };
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        };

        let is_en = (pid == 3 && lid == 0x0409) || (pid == 1 && lid == 0);
        let is_zh = pid == 3 && matches!(lid, 0x0804 | 0x1004);

        match nid {
            16 if is_en => {
                if family_typo.is_none() {
                    family_typo = decode(raw, pid);
                }
            }
            1 if is_en => {
                if family_basic.is_none() {
                    family_basic = decode(raw, pid);
                }
            }
            16 if is_zh => {
                if zh_typo.is_none() {
                    zh_typo = decode(raw, pid);
                }
            }
            1 if is_zh => {
                if zh_basic.is_none() {
                    zh_basic = decode(raw, pid);
                }
            }
            17 if is_en => {
                if sub_typo.is_none() {
                    sub_typo = decode(raw, pid);
                }
            }
            2 if is_en && sub_basic.is_none() => {
                sub_basic = decode(raw, pid);
            }
            _ => {}
        }
    }

    let family = family_typo.or(family_basic)?;
    let zh_family = zh_typo.or(zh_basic);
    let subfamily = sub_typo.or(sub_basic).unwrap_or_default();
    Some((family, zh_family, subfamily))
}

/// Check exact glyph coverage for basic Latin (`'A'`, `'a'`) and CJK (`'中'`, `'文'`)
/// by inspecting the font's Unicode `cmap` format 4 / format 12 subtable.
fn inspect_cmap_coverage(file: &mut File, offset: u64, len: usize) -> Option<(bool, bool)> {
    if len < 4 {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut data = vec![0u8; len];
    file.read_exact(&mut data).ok()?;

    let num_subtables = u16::from_be_bytes([data[2], data[3]]) as usize;
    let mut best_off: Option<(u8, usize)> = None;
    for i in 0..num_subtables {
        let base = 4 + i * 8;
        if base + 8 > data.len() {
            break;
        }
        let pid = u16::from_be_bytes([data[base], data[base + 1]]);
        let eid = u16::from_be_bytes([data[base + 2], data[base + 3]]);
        let sub_off = u32::from_be_bytes([
            data[base + 4],
            data[base + 5],
            data[base + 6],
            data[base + 7],
        ]) as usize;
        if sub_off + 2 > data.len() {
            continue;
        }
        let priority = match (pid, eid) {
            (3, 10) | (0, 4) => 0,
            (3, 1) | (0, 3) => 1,
            _ => continue,
        };
        if best_off.is_none_or(|(p, _)| priority < p) {
            best_off = Some((priority, sub_off));
        }
    }

    let (_, sub_off) = best_off?;
    let sub = &data[sub_off..];
    if sub.len() < 4 {
        return None;
    }
    let format = u16::from_be_bytes([sub[0], sub[1]]);
    let maps = |cp: u32| -> bool {
        match format {
            4 => cmap_format4_maps(sub, cp),
            12 => cmap_format12_maps(sub, cp),
            _ => false,
        }
    };

    let has_latin = maps('A' as u32) && maps('a' as u32);
    let has_cjk = maps('中' as u32) && maps('文' as u32);
    Some((has_latin, has_cjk))
}

fn cmap_format4_maps(sub: &[u8], cp: u32) -> bool {
    if cp > 0xFFFF || sub.len() < 16 {
        return false;
    }
    let code = cp as u16;
    let seg_count = (u16::from_be_bytes([sub[6], sub[7]]) / 2) as usize;
    let end_base = 14usize;
    let start_base = end_base + seg_count * 2 + 2;
    let delta_base = start_base + seg_count * 2;
    let range_base = delta_base + seg_count * 2;
    if range_base + seg_count * 2 > sub.len() {
        return false;
    }
    for i in 0..seg_count {
        let end_code = u16::from_be_bytes([sub[end_base + i * 2], sub[end_base + i * 2 + 1]]);
        if code > end_code {
            continue;
        }
        let start_code =
            u16::from_be_bytes([sub[start_base + i * 2], sub[start_base + i * 2 + 1]]);
        if code < start_code {
            return false;
        }
        let id_delta = u16::from_be_bytes([sub[delta_base + i * 2], sub[delta_base + i * 2 + 1]]);
        let roff_pos = range_base + i * 2;
        let id_range_off = u16::from_be_bytes([sub[roff_pos], sub[roff_pos + 1]]);
        let gid = if id_range_off == 0 {
            code.wrapping_add(id_delta)
        } else {
            let glyph_pos = roff_pos
                .saturating_add(id_range_off as usize)
                .saturating_add(usize::from(code - start_code) * 2);
            if glyph_pos + 2 > sub.len() {
                return false;
            }
            let raw_gid = u16::from_be_bytes([sub[glyph_pos], sub[glyph_pos + 1]]);
            if raw_gid == 0 {
                0
            } else {
                raw_gid.wrapping_add(id_delta)
            }
        };
        return gid != 0;
    }
    false
}

fn cmap_format12_maps(sub: &[u8], cp: u32) -> bool {
    if sub.len() < 16 {
        return false;
    }
    let num_groups = u32::from_be_bytes([sub[12], sub[13], sub[14], sub[15]]) as usize;
    let mut lo = 0usize;
    let mut hi = num_groups;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let base = 16 + mid * 12;
        if base + 12 > sub.len() {
            return false;
        }
        let start = u32::from_be_bytes([sub[base], sub[base + 1], sub[base + 2], sub[base + 3]]);
        let end = u32::from_be_bytes([sub[base + 4], sub[base + 5], sub[base + 6], sub[base + 7]]);
        if cp < start {
            hi = mid;
        } else if cp > end {
            lo = mid + 1;
        } else {
            let start_gid =
                u32::from_be_bytes([sub[base + 8], sub[base + 9], sub[base + 10], sub[base + 11]]);
            return start_gid.saturating_add(cp - start) != 0;
        }
    }
    false
}

fn classify_subfamily(sub: &str) -> (FaceRole, u8) {
    let lower = sub.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "regular" || lower == "roman" || lower == "book" {
        return (FaceRole::Regular, 0);
    }
    if lower == "w3" || lower == "normal" {
        return (FaceRole::Regular, 1);
    }
    if lower == "medium" || lower == "w4" {
        return (FaceRole::Regular, 2);
    }
    if lower == "light" {
        return (FaceRole::Regular, 3);
    }
    if lower == "bold" || lower == "w6" {
        return (FaceRole::Bold, 0);
    }
    if lower == "semibold" || lower == "demibold" || lower == "demi bold" || lower == "w5" {
        return (FaceRole::Bold, 1);
    }
    if lower == "heavy" || lower == "black" {
        return (FaceRole::Bold, 2);
    }
    if lower == "italic" || lower == "oblique" {
        return (FaceRole::Italic, 0);
    }
    (FaceRole::Other, 10)
}

fn is_excluded_family(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with('.')
        || lower.contains("emoji")
        || lower.contains("braille")
        || lower.contains("symbol")
        || lower.contains("dingbat")
        || lower.contains("ornament")
        || lower.contains("webdings")
        || lower.contains("wingdings")
        || lower.contains("lastresort")
        || lower.contains("keyboard")
        || lower.starts_with("stix")
        || lower.starts_with("adtnumeric")
        || lower.starts_with("aquakana")
    {
        return true;
    }
    if (lower.starts_with("noto sans ") || lower.starts_with("noto serif "))
        && !lower.contains("cjk")
        && !lower.contains(" sc")
        && !lower.contains(" tc")
        && !lower.contains(" jp")
        && !lower.contains(" kr")
        && !lower.contains("mono")
        && !lower.contains("display")
    {
        return true;
    }
    false
}
