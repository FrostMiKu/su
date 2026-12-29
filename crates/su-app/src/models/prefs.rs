use mirui::prelude::*;

/// Lightweight UI preferences persisted via `mirui::core::persistence::PersistencePlugin`.
/// All pages, blocks, links, and indexes stay exclusively in `su-core`'s SQLite database.
#[model(persistence(key = "su_ui_prefs"))]
pub struct UiPrefs {
    #[persist]
    #[observe]
    pub dark_mode: bool,
    #[persist]
    #[observe]
    pub body_font_size: u16,
    #[persist]
    #[observe]
    pub sidebar_open: bool,
    #[persist]
    #[observe]
    pub sidebar_tab: u8,
    #[persist]
    #[observe]
    pub sidebar_ratio_permille: u16,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            dark_mode: false,
            body_font_size: 15,
            sidebar_open: true,
            sidebar_tab: 0,
            sidebar_ratio_permille: 220,
        }
    }
}

#[model]
impl UiPrefs {
    pub fn toggle_theme(&mut self) {
        self.dark_mode = !self.dark_mode;
    }

    pub fn set_body_font_size(&mut self, size: u16) {
        self.body_font_size = size.clamp(12, 20);
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_open = !self.sidebar_open;
    }

    pub fn set_sidebar_tab(&mut self, tab: u8) {
        self.sidebar_tab = tab.min(3);
    }

    pub fn set_sidebar_ratio(&mut self, ratio: Fixed) {
        let clamped = (ratio.to_f32() * 1000.0).round().clamp(160.0, 380.0) as u16;
        self.sidebar_ratio_permille = clamped;
    }

    pub fn sidebar_ratio(&self) -> Fixed {
        Fixed::from_f32(f32::from(self.sidebar_ratio_permille.clamp(160, 380)) / 1000.0)
    }
}
