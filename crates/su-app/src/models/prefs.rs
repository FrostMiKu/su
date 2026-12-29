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
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            dark_mode: false,
            body_font_size: 15,
            sidebar_open: true,
            sidebar_tab: 0,
        }
    }
}

#[model]
impl UiPrefs {
    pub fn toggle_theme(&mut self) {
        self.dark_mode = !self.dark_mode;
    }

    pub fn increase_font_size(&mut self) {
        self.body_font_size = (self.body_font_size + 1).min(20);
    }

    pub fn decrease_font_size(&mut self) {
        self.body_font_size = self.body_font_size.saturating_sub(1).max(12);
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_open = !self.sidebar_open;
    }

    pub fn set_sidebar_tab(&mut self, tab: u8) {
        self.sidebar_tab = tab.min(3);
    }
}
