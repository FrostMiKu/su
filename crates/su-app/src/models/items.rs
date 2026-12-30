use mirui::prelude::*;
use su_core::model::{Page, format_journal_day, format_time_hm};

/// Prepared navigation stack depth shared across runtime and tests.
pub const NAV_PATH_CAPACITY: usize = 4096;

/// NavigationStack routes pushed over the main infinite Journal stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// Unified Page view for both standalone pages and date pages.
    Page(String),
    Search,
    AllPages,
    Settings,
}

impl Route {
    pub fn page_name(&self) -> Option<&str> {
        match self {
            Self::Page(name) => Some(name.as_str()),
            Self::Search | Self::AllPages | Self::Settings => None,
        }
    }
}

/// Compact page summary rendered in the left sidebar (Favorites / Recent).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidebarPageEntry {
    pub page_name: String,
    pub is_journal_day: bool,
}

/// Where a page right-click context menu was opened from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageContextSource {
    SidebarPinned,
    SidebarRecent,
    AllPages,
}

/// Anchored right-click context menu target for a sidebar or directory page entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageContextMenu {
    pub menu_seq: u64,
    pub page_name: String,
    pub anchor_x: Fixed,
    pub anchor_y: Fixed,
    pub source: PageContextSource,
}

impl PageContextMenu {
    pub fn targets(&self, source: PageContextSource, page_name: &str) -> bool {
        self.source == source && self.page_name == page_name
    }
}

/// Destructive workspace or page action awaiting explicit user confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingDangerAction {
    DeletePage {
        page_id: i64,
        page_name: String,
        block_count: usize,
        backlink_count: usize,
    },
    ClearAllData {
        page_count: usize,
    },
}

/// Fixed-height card item for FTS5 search results (`LazyList`).
#[model]
#[derive(Clone)]
pub struct SearchHitItem {
    pub block_id: i64,
    pub page_name: String,
    pub page_journal_day: Option<i32>,
    pub created_at: i64,
    #[observe]
    pub snippet: String,
}

#[model]
impl SearchHitItem {
    pub fn block_id(&self) -> i64 {
        self.block_id
    }

    pub fn page_name(&self) -> String {
        self.page_name.clone()
    }

    pub fn meta_label(&self) -> String {
        let page_label = match self.page_journal_day {
            Some(day) => format_journal_day(day),
            None => self.page_name.clone(),
        };
        format!("{page_label}  {}", format_time_hm(self.created_at))
    }
}

/// Fixed-height row item for the unified Page directory & sidebar day links (`LazyList`).
#[model]
#[derive(Clone)]
pub struct PageRowItem {
    pub page_id: i64,
    #[observe]
    pub page_name: String,
    #[observe]
    pub journal_day: Option<i32>,
    #[observe]
    pub block_count: usize,
    #[observe]
    pub backlink_count: usize,
    #[observe]
    pub pinned: bool,
    pub aliases: Vec<String>,
}

#[model]
impl PageRowItem {
    pub fn from_page(p: Page) -> Self {
        Self {
            page_id: p.id,
            page_name: p.name,
            journal_day: p.journal_day,
            block_count: p.block_count,
            backlink_count: p.backlink_count,
            pinned: p.pinned,
            aliases: p.aliases,
        }
    }

    pub fn page_id(&self) -> i64 {
        self.page_id
    }

    pub fn aliases(&self) -> Vec<String> {
        self.aliases.clone()
    }
}

/// Fixed-height card item for the sidebar "On This Day" list (`LazyList`).
#[model]
#[derive(Clone)]
pub struct OnThisDayItem {
    pub page_name: String,
    #[observe]
    pub preview: String,
}

#[model]
impl OnThisDayItem {
    pub fn page_name(&self) -> String {
        self.page_name.clone()
    }
}

/// Fixed-height row item for the sidebar Calendar date pages list (`LazyList`).
#[model]
#[derive(Clone)]
pub struct CalendarDayItem {
    pub page_name: String,
    #[observe]
    pub meta_label: String,
}

#[model]
impl CalendarDayItem {
    pub fn page_name(&self) -> String {
        self.page_name.clone()
    }
}
