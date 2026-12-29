use mirui::prelude::*;

/// Semantic design tokens for Su's modern Logseq-inspired workspace.
pub mod tokens {
    use mirui::prelude::ColorToken;

    pub const CANVAS: ColorToken = ColorToken::Surface;
    pub const SIDEBAR: ColorToken = ColorToken::custom("su.sidebar");
    pub const CARD_BG: ColorToken = ColorToken::custom("su.card_bg");
    pub const INPUT_BG: ColorToken = ColorToken::custom("su.input_bg");
    pub const HAIRLINE: ColorToken = ColorToken::Outline;
    pub const NAV_ACTIVE: ColorToken = ColorToken::custom("su.nav_active");
    pub const LINK_BG: ColorToken = ColorToken::custom("su.link_bg");
    pub const LINK_FG: ColorToken = ColorToken::Primary;
    pub const TAG_BG: ColorToken = ColorToken::custom("su.tag_bg");
    pub const TAG_FG: ColorToken = ColorToken::Secondary;
    pub const CODE_BG: ColorToken = ColorToken::custom("su.code_bg");
    pub const CODE_FG: ColorToken = ColorToken::custom("su.code_fg");
    pub const THREAD: ColorToken = ColorToken::custom("su.thread");
    pub const TEXT_FAINT: ColorToken = ColorToken::custom("su.text_faint");
}

/// Crisp modern light theme inspired by Logseq / Bear / Linear.
pub fn paper_light_theme() -> Theme {
    Theme::light()
        .with_info(ThemeInfo::new("su-paper", "素白", "清爽现代浅色笔记主题"))
        .with(ColorToken::Surface, Color::rgb(255, 255, 255))
        .with(ColorToken::OnSurface, Color::rgb(23, 25, 30))
        .with(ColorToken::SurfaceVariant, Color::rgb(244, 245, 248))
        .with(ColorToken::OnSurfaceVariant, Color::rgb(107, 114, 128))
        .with(ColorToken::Primary, Color::rgb(13, 110, 158))
        .with(ColorToken::OnPrimary, Color::rgb(255, 255, 255))
        .with(ColorToken::Secondary, Color::rgb(15, 118, 110))
        .with(ColorToken::OnSecondary, Color::rgb(255, 255, 255))
        .with(ColorToken::Tertiary, Color::rgb(180, 83, 9))
        .with(ColorToken::OnTertiary, Color::rgb(255, 255, 255))
        .with(ColorToken::Outline, Color::rgb(232, 235, 240))
        .with(ColorToken::Success, Color::rgb(22, 163, 74))
        .with(ColorToken::Error, Color::rgb(220, 38, 38))
        .with(ColorToken::Shadow, Color::rgb(15, 23, 42))
        .with(tokens::SIDEBAR, Color::rgb(247, 248, 250))
        .with(tokens::CARD_BG, Color::rgb(249, 250, 251))
        .with(tokens::INPUT_BG, Color::rgb(255, 255, 255))
        .with(tokens::NAV_ACTIVE, Color::rgb(233, 239, 247))
        .with(tokens::LINK_BG, Color::rgb(237, 245, 252))
        .with(tokens::TAG_BG, Color::rgb(236, 250, 247))
        .with(tokens::CODE_BG, Color::rgb(243, 244, 246))
        .with(tokens::CODE_FG, Color::rgb(159, 18, 57))
        .with(tokens::THREAD, Color::rgb(220, 226, 234))
        .with(tokens::TEXT_FAINT, Color::rgb(156, 163, 175))
}

/// Deep slate dark theme inspired by Logseq Dark / Obsidian Minimal.
pub fn dusk_dark_theme() -> Theme {
    Theme::dark()
        .with_info(ThemeInfo::new("su-dusk", "夜岚", "低眩光深色笔记主题"))
        .with(ColorToken::Surface, Color::rgb(18, 20, 24))
        .with(ColorToken::OnSurface, Color::rgb(232, 235, 240))
        .with(ColorToken::SurfaceVariant, Color::rgb(28, 31, 38))
        .with(ColorToken::OnSurfaceVariant, Color::rgb(148, 156, 169))
        .with(ColorToken::Primary, Color::rgb(78, 178, 226))
        .with(ColorToken::OnPrimary, Color::rgb(12, 16, 22))
        .with(ColorToken::Secondary, Color::rgb(52, 211, 153))
        .with(ColorToken::OnSecondary, Color::rgb(12, 22, 18))
        .with(ColorToken::Tertiary, Color::rgb(251, 191, 36))
        .with(ColorToken::OnTertiary, Color::rgb(24, 20, 12))
        .with(ColorToken::Outline, Color::rgb(38, 42, 51))
        .with(ColorToken::Success, Color::rgb(74, 222, 128))
        .with(ColorToken::Error, Color::rgb(248, 113, 113))
        .with(ColorToken::Shadow, Color::rgb(0, 0, 0))
        .with(tokens::SIDEBAR, Color::rgb(23, 25, 31))
        .with(tokens::CARD_BG, Color::rgb(24, 27, 33))
        .with(tokens::INPUT_BG, Color::rgb(19, 21, 26))
        .with(tokens::NAV_ACTIVE, Color::rgb(33, 39, 50))
        .with(tokens::LINK_BG, Color::rgb(24, 41, 56))
        .with(tokens::TAG_BG, Color::rgb(20, 44, 38))
        .with(tokens::CODE_BG, Color::rgb(30, 33, 41))
        .with(tokens::CODE_FG, Color::rgb(244, 114, 182))
        .with(tokens::THREAD, Color::rgb(46, 52, 64))
        .with(tokens::TEXT_FAINT, Color::rgb(107, 114, 128))
}

pub fn theme_for_dark_mode(dark: bool) -> Theme {
    if dark {
        dusk_dark_theme()
    } else {
        paper_light_theme()
    }
}
