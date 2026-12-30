use mirui::prelude::*;

use crate::fonts::{FontChoice, FontRole};

pub const DEFAULT_SIDEBAR_RATIO_PERMILLE: u16 = 210;
pub const DEFAULT_BODY_FONT_SIZE: u16 = 16;
pub const MIN_BODY_FONT_SIZE: u16 = 12;
pub const MAX_BODY_FONT_SIZE: u16 = 20;
pub const DEFAULT_CONTENT_WIDTH_MODE: u8 = 1;
pub const DEFAULT_JOURNAL_DAYS_LIMIT: u16 = 14;

/// Supported reading/writing canvas widths (single source of truth).
pub const CONTENT_WIDTH_PRESETS: [i32; 3] = [640, 720, 840];

/// Supported initial journal stream windows in days (single source of truth).
pub const JOURNAL_DAYS_PRESETS: [u16; 3] = [7, 14, 30];

/// Lightweight UI preferences persisted via `mirui::core::persistence::PersistencePlugin`.
#[model(persistence(key = "su_ui_prefs_v5"))]
pub struct UiPrefs {
    #[persist]
    #[observe]
    pub dark_mode: bool,
    #[persist]
    #[observe]
    pub ui_font_family: FontChoice,
    #[persist]
    #[observe]
    pub heading_font_family: FontChoice,
    #[persist]
    #[observe]
    pub body_font_family: FontChoice,
    #[persist]
    #[observe]
    pub body_font_size: u16,
    #[persist]
    #[observe]
    pub sidebar_open: bool,
    #[persist]
    #[observe]
    pub sidebar_ratio_permille: u16,
    #[persist]
    #[observe]
    pub content_width_mode: u8,
    #[persist]
    #[observe]
    pub show_pinned_in_sidebar: bool,
    #[persist]
    #[observe]
    pub show_recent_in_sidebar: bool,
    #[persist]
    #[observe]
    pub sidebar_pinned_expanded: bool,
    #[persist]
    #[observe]
    pub sidebar_recent_expanded: bool,
    #[persist]
    #[observe]
    pub journal_days_limit: u16,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            dark_mode: false,
            ui_font_family: FontChoice::default(),
            heading_font_family: FontChoice::default(),
            body_font_family: FontChoice::default(),
            body_font_size: DEFAULT_BODY_FONT_SIZE,
            sidebar_open: true,
            sidebar_ratio_permille: DEFAULT_SIDEBAR_RATIO_PERMILLE,
            content_width_mode: DEFAULT_CONTENT_WIDTH_MODE,
            show_pinned_in_sidebar: true,
            show_recent_in_sidebar: true,
            sidebar_pinned_expanded: true,
            sidebar_recent_expanded: true,
            journal_days_limit: DEFAULT_JOURNAL_DAYS_LIMIT,
        }
    }
}

#[model]
impl UiPrefs {
    pub fn toggle_theme(&mut self) {
        self.dark_mode = !self.dark_mode;
    }

    pub fn set_dark_mode(&mut self, dark: bool) {
        self.dark_mode = dark;
    }

    pub fn set_font_for(&mut self, role: FontRole, choice: FontChoice) {
        match role {
            FontRole::Ui => self.ui_font_family = choice,
            FontRole::Heading => self.heading_font_family = choice,
            FontRole::Body => self.body_font_family = choice,
        }
    }

    pub fn set_body_font_size(&mut self, size: u16) {
        self.body_font_size = size.clamp(MIN_BODY_FONT_SIZE, MAX_BODY_FONT_SIZE);
    }

    pub fn step_body_font_size(&mut self, delta: i16) {
        let next = i32::from(self.body_font_size) + i32::from(delta);
        self.body_font_size =
            next.clamp(i32::from(MIN_BODY_FONT_SIZE), i32::from(MAX_BODY_FONT_SIZE)) as u16;
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_open = !self.sidebar_open;
    }

    pub fn set_sidebar_ratio(&mut self, ratio: Fixed) {
        let clamped = (ratio.to_f32() * 1000.0).round().clamp(160.0, 360.0) as u16;
        self.sidebar_ratio_permille = clamped;
    }

    pub fn reset_sidebar_ratio(&mut self) {
        self.sidebar_ratio_permille = DEFAULT_SIDEBAR_RATIO_PERMILLE;
    }

    pub fn sidebar_ratio(&self) -> Fixed {
        Fixed::from_f32(f32::from(self.sidebar_ratio_permille.clamp(160, 360)) / 1000.0)
    }

    pub fn set_content_width_mode(&mut self, mode: u8) {
        self.content_width_mode = mode.min((CONTENT_WIDTH_PRESETS.len() - 1) as u8);
    }

    pub fn content_max_width(&self) -> i32 {
        let idx = usize::from(self.content_width_mode).min(CONTENT_WIDTH_PRESETS.len() - 1);
        CONTENT_WIDTH_PRESETS[idx]
    }

    pub fn toggle_show_pinned_in_sidebar(&mut self) {
        self.show_pinned_in_sidebar = !self.show_pinned_in_sidebar;
    }

    pub fn toggle_show_recent_in_sidebar(&mut self) {
        self.show_recent_in_sidebar = !self.show_recent_in_sidebar;
    }

    pub fn toggle_sidebar_pinned_expanded(&mut self) {
        self.sidebar_pinned_expanded = !self.sidebar_pinned_expanded;
    }

    pub fn toggle_sidebar_recent_expanded(&mut self) {
        self.sidebar_recent_expanded = !self.sidebar_recent_expanded;
    }

    pub fn journal_days_preset_index(&self) -> u8 {
        JOURNAL_DAYS_PRESETS
            .iter()
            .position(|&days| days == self.journal_days_limit)
            .unwrap_or(1) as u8
    }

    pub fn set_journal_days_preset(&mut self, index: u8) {
        let idx = usize::from(index).min(JOURNAL_DAYS_PRESETS.len() - 1);
        self.journal_days_limit = JOURNAL_DAYS_PRESETS[idx];
    }

    pub fn reset_typography_defaults(&mut self) {
        for role in FontRole::ALL {
            self.set_font_for(role, FontChoice::default());
        }
        self.body_font_size = DEFAULT_BODY_FONT_SIZE;
        self.content_width_mode = DEFAULT_CONTENT_WIDTH_MODE;
    }
}

impl UiPrefsHandle {
    pub fn font_for(&self, role: FontRole) -> FontChoice {
        match role {
            FontRole::Ui => self.ui_font_family(),
            FontRole::Heading => self.heading_font_family(),
            FontRole::Body => self.body_font_family(),
        }
    }
}
