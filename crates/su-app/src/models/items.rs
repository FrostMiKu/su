use mirui::prelude::*;
use su_core::model::{LinkStyle, Page, format_journal_day, format_page_heading, format_time_hm};
use su_core::parser::parse_inline_spans;

/// Breadcrumb ancestor entries `(segment_label, full_ancestor_page_name)` for a hierarchical page.
///
/// For `"工作/研发/架构"` returns `[("工作", "工作"), ("研发", "工作/研发")]`.
/// Flat pages and journal date pages return an empty vector.
pub fn page_parent_breadcrumbs(page_name: &str) -> Vec<(String, String)> {
    let mut segments: Vec<&str> = page_name.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() <= 1 {
        return Vec::new();
    }
    segments.pop();
    let mut acc = String::new();
    let mut out = Vec::with_capacity(segments.len());
    for seg in segments {
        if !acc.is_empty() {
            acc.push('/');
        }
        acc.push_str(seg);
        out.push((seg.to_string(), acc.clone()));
    }
    out
}

/// Display heading for the leaf segment of a page (date pages keep formatted journal headings;
/// hierarchical pages show their leaf segment below the clickable parent breadcrumb).
pub fn page_leaf_heading(page_name: &str, journal_day: Option<i32>) -> String {
    if journal_day.is_some() {
        return format_page_heading(page_name, journal_day);
    }
    page_name
        .rsplit('/')
        .find(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| page_name.to_string())
}

/// Compose a canonical child page name under `parent_name`, stripping outer whitespace and `/`.
pub fn compose_subpage_name(parent_name: &str, raw_child: &str) -> Option<String> {
    let parent = parent_name.trim().trim_matches('/');
    let child = raw_child.trim().trim_matches('/');
    if parent.is_empty() || child.is_empty() {
        return None;
    }
    Some(format!("{parent}/{child}"))
}

/// Relative display label for `child_name` listed under `parent_name`.
pub fn relative_subpage_label<'a>(parent_name: &str, child_name: &'a str) -> &'a str {
    child_name
        .strip_prefix(parent_name)
        .and_then(|rest| rest.strip_prefix('/'))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(child_name)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GraphForces {
    pub center: i32,
    pub repulsion: i32,
    pub distance: i32,
    pub strength: i32,
}

impl Default for GraphForces {
    fn default() -> Self {
        Self {
            center: 4,
            repulsion: 46,
            distance: 78,
            strength: 32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolbarMenu {
    Journal,
    Page,
    Filters,
    Layout,
}

impl ToolbarMenu {
    pub fn supports(self, route: Option<&Route>) -> bool {
        matches!(
            (self, route),
            (Self::Journal, None)
                | (Self::Page, Some(Route::Page(_)))
                | (Self::Filters | Self::Layout, Some(Route::Graph))
        )
    }
}

/// Prepared navigation stack depth shared across runtime and tests.
pub const NAV_PATH_CAPACITY: usize = 4096;

/// NavigationStack routes pushed over the main infinite Journal stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// Unified Page view for both standalone pages and date pages.
    Page(String),
    Search,
    AllPages,
    Graph,
    Settings,
}

impl Route {
    pub fn title(&self) -> &str {
        match self {
            Self::Page(name) => name,
            Self::Search => "搜索",
            Self::AllPages => "全部页面",
            Self::Graph => "关系图谱",
            Self::Settings => "设置",
        }
    }

    pub fn page_name(&self) -> Option<&str> {
        match self {
            Self::Page(name) => Some(name.as_str()),
            Self::Search | Self::AllPages | Self::Graph | Self::Settings => None,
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

    pub fn is_journal_day(&self) -> bool {
        self.page_journal_day.is_some()
    }

    pub fn display_page(&self) -> String {
        match self.page_journal_day {
            Some(day) => format_journal_day(day),
            None => self.page_name.clone(),
        }
    }

    pub fn time_label(&self) -> String {
        format_time_hm(self.created_at)
    }

    /// Clean prose preview for search hit rows (unwraps `[[target|display]]`, `[[target]]`,
    /// leading heading hashes, and raw task checkboxes).
    pub fn clean_snippet(&self) -> String {
        clean_search_snippet(&self.snippet)
    }
}

fn clean_search_snippet(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed
        .trim_start_matches('#')
        .trim_start()
        .strip_prefix("- [ ] ")
        .or_else(|| trimmed.strip_prefix("- [x] "))
        .or_else(|| trimmed.strip_prefix("- [X] "))
        .or_else(|| trimmed.strip_prefix("> "))
        .unwrap_or_else(|| {
            if trimmed.starts_with('#') && trimmed.trim_start_matches('#').starts_with(' ') {
                trimmed.trim_start_matches('#').trim_start()
            } else {
                trimmed
            }
        });

    let mut out = String::with_capacity(stripped.len());
    let mut start = 0;
    for link in parse_inline_spans(stripped) {
        if link.style == LinkStyle::WikiLink {
            out.push_str(&stripped[start..link.byte_start]);
            out.push_str(link.display_text.as_deref().unwrap_or(&link.target));
            start = link.byte_end;
        }
    }
    out.push_str(&stripped[start..]);
    out.replace("**", "").replace("~~", "")
}

/// Fixed-height row item for the unified Page directory & sidebar day links (`LazyList`).
#[model]
#[derive(Clone)]
pub struct PageRowItem {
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
            page_name: p.name,
            journal_day: p.journal_day,
            block_count: p.block_count,
            backlink_count: p.backlink_count,
            pinned: p.pinned,
            aliases: p.aliases,
        }
    }

    pub fn alias_suffix(&self) -> String {
        if self.aliases.is_empty() {
            String::new()
        } else {
            format!(" · {}", self.aliases.join("、"))
        }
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

/// A single selectable preset or installed family in the font picker.
#[model]
#[derive(Clone)]
pub struct FontOptionItem {
    #[observe]
    pub choice: crate::fonts::FontChoice,
}

#[model]
impl FontOptionItem {}

#[cfg(test)]
mod tests {
    use super::clean_search_snippet;

    #[test]
    fn search_snippet_preserves_literal_brackets_alongside_wikilinks() {
        assert_eq!(
            clean_search_snippet("[[ wow ]] [[Project Notes|项目]] #工作 [[未写完"),
            "[[ wow ]] 项目 #工作 [[未写完"
        );
    }
}
