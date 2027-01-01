use mirui::prelude::*;
use mirui::ui::widgets::{HighlightKind, SyntaxTheme};

/// Semantic design tokens for Su's warm editorial ink-and-paper workspace.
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
    pub const CODE_BG: ColorToken = ColorToken::custom("su.code_bg");
    pub const CODE_FG: ColorToken = ColorToken::custom("su.code_fg");
    pub const THREAD: ColorToken = ColorToken::custom("su.thread");
    pub const TEXT_FAINT: ColorToken = ColorToken::custom("su.text_faint");
    pub const KBD_BG: ColorToken = ColorToken::custom("su.kbd_bg");
    pub const WARN_BG: ColorToken = ColorToken::custom("su.warn_bg");
}

/// Resolve semantic colours at paint time so cached lines follow theme changes.
pub fn syntax_color(kind: HighlightKind, code: bool) -> ThemedColor {
    const SYNTAX: SyntaxTheme = SyntaxTheme::themed();
    match kind {
        HighlightKind::String if !code => tokens::CODE_FG.into(),
        HighlightKind::Function => tokens::CODE_FG.into(),
        HighlightKind::Operator => ColorToken::OnSurface.into(),
        HighlightKind::String | HighlightKind::Added => ColorToken::Secondary.into(),
        _ => SYNTAX.style_for(kind).color,
    }
}

pub const LIGHT_THEME_ID: &str = "su-paper";
pub const DARK_THEME_ID: &str = "su-dusk";

/// 素笺 — Warm alabaster paper & deep ink light theme.
pub fn paper_light_theme() -> Theme {
    Theme::light()
        .with_info(ThemeInfo::new(
            LIGHT_THEME_ID,
            "素笺",
            "温润纸墨浅色笔记主题",
        ))
        .with(ColorToken::Surface, Color::rgb(252, 251, 248))
        .with(ColorToken::OnSurface, Color::rgb(28, 27, 25))
        .with(ColorToken::SurfaceVariant, Color::rgb(242, 240, 235))
        .with(ColorToken::OnSurfaceVariant, Color::rgb(108, 105, 98))
        .with(ColorToken::Primary, Color::rgb(31, 95, 139))
        .with(ColorToken::OnPrimary, Color::rgb(255, 255, 255))
        .with(ColorToken::Secondary, Color::rgb(26, 118, 102))
        .with(ColorToken::OnSecondary, Color::rgb(255, 255, 255))
        .with(ColorToken::Tertiary, Color::rgb(176, 92, 18))
        .with(ColorToken::OnTertiary, Color::rgb(255, 255, 255))
        .with(ColorToken::Outline, Color::rgb(230, 227, 220))
        .with(ColorToken::Success, Color::rgb(27, 138, 82))
        .with(ColorToken::Error, Color::rgb(198, 48, 48))
        .with(ColorToken::Shadow, Color::rgb(24, 24, 22))
        .with(tokens::SIDEBAR, Color::rgb(244, 242, 237))
        .with(tokens::CARD_BG, Color::rgb(247, 245, 240))
        .with(tokens::INPUT_BG, Color::rgb(255, 255, 255))
        .with(tokens::NAV_ACTIVE, Color::rgb(232, 236, 241))
        .with(tokens::LINK_BG, Color::rgb(234, 242, 249))
        .with(tokens::TAG_BG, Color::rgb(232, 245, 241))
        .with(tokens::CODE_BG, Color::rgb(241, 239, 234))
        .with(tokens::CODE_FG, Color::rgb(156, 38, 68))
        .with(tokens::THREAD, Color::rgb(214, 211, 203))
        .with(tokens::TEXT_FAINT, Color::rgb(150, 146, 138))
        .with(tokens::KBD_BG, Color::rgb(237, 235, 229))
        .with(tokens::WARN_BG, Color::rgb(253, 245, 232))
}

/// 夜砚 — Low-glare obsidian ink dark theme.
pub fn dusk_dark_theme() -> Theme {
    Theme::dark()
        .with_info(ThemeInfo::new(
            DARK_THEME_ID,
            "夜砚",
            "低眩光墨色深色笔记主题",
        ))
        .with(ColorToken::Surface, Color::rgb(20, 21, 24))
        .with(ColorToken::OnSurface, Color::rgb(232, 230, 224))
        .with(ColorToken::SurfaceVariant, Color::rgb(31, 33, 39))
        .with(ColorToken::OnSurfaceVariant, Color::rgb(152, 150, 143))
        .with(ColorToken::Primary, Color::rgb(96, 178, 232))
        .with(ColorToken::OnPrimary, Color::rgb(14, 18, 24))
        .with(ColorToken::Secondary, Color::rgb(74, 198, 162))
        .with(ColorToken::OnSecondary, Color::rgb(12, 22, 18))
        .with(ColorToken::Tertiary, Color::rgb(238, 178, 72))
        .with(ColorToken::OnTertiary, Color::rgb(24, 19, 10))
        .with(ColorToken::Outline, Color::rgb(42, 45, 53))
        .with(ColorToken::Success, Color::rgb(74, 208, 128))
        .with(ColorToken::Error, Color::rgb(240, 108, 108))
        .with(ColorToken::Shadow, Color::rgb(0, 0, 0))
        .with(tokens::SIDEBAR, Color::rgb(25, 27, 32))
        .with(tokens::CARD_BG, Color::rgb(27, 29, 35))
        .with(tokens::INPUT_BG, Color::rgb(22, 24, 29))
        .with(tokens::NAV_ACTIVE, Color::rgb(35, 42, 54))
        .with(tokens::LINK_BG, Color::rgb(25, 42, 58))
        .with(tokens::TAG_BG, Color::rgb(20, 44, 39))
        .with(tokens::CODE_BG, Color::rgb(32, 35, 42))
        .with(tokens::CODE_FG, Color::rgb(238, 126, 166))
        .with(tokens::THREAD, Color::rgb(52, 56, 66))
        .with(tokens::TEXT_FAINT, Color::rgb(112, 114, 122))
        .with(tokens::KBD_BG, Color::rgb(36, 39, 46))
        .with(tokens::WARN_BG, Color::rgb(46, 37, 22))
}

pub const fn theme_id_for_dark_mode(dark: bool) -> &'static str {
    if dark { DARK_THEME_ID } else { LIGHT_THEME_ID }
}

pub fn register_themes<B: Surface, F: RendererFactory<B>>(app: &mut App<B, F>) {
    app.register_theme(paper_light_theme())
        .register_theme(dusk_dark_theme());
}
