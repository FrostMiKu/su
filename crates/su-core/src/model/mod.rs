mod commands;

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};

pub use commands::{
    BlockDirection, BlockWriteOp, CoreCmd, CoreEvent, DeleteMode, RefactorAction, RefactorLogEntry,
    RefactorPreview, RefactorResult,
};

/// Format YYYYMMDD integer for today in local timezone.
pub fn today_journal_day() -> i32 {
    journal_day(Local::now().date_naive())
}

pub fn journal_day(date: NaiveDate) -> i32 {
    date.year() * 10000 + date.month() as i32 * 100 + date.day() as i32
}

/// Offset a local calendar day, keeping the original day for out-of-range dates.
pub fn shift_journal_day(day: i32, delta_days: i64) -> i32 {
    let y = day / 10000;
    let m = ((day / 100) % 100) as u32;
    let d = (day % 100) as u32;
    if let Some(date) = NaiveDate::from_ymd_opt(y, m, d)
        && let Some(delta) = chrono::Duration::try_days(delta_days)
        && let Some(shifted) = date.checked_add_signed(delta)
    {
        return journal_day(shifted);
    }
    day
}

/// Canonical page name for today's daily journal page, e.g. `"2026-12-29"`.
pub fn today_page_name() -> String {
    format_journal_day(today_journal_day())
}

/// Current Unix timestamp in milliseconds.
pub fn now_millis() -> i64 {
    Local::now().timestamp_millis()
}

/// Format YYYYMMDD integer as canonical journal page name `"YYYY-MM-DD"`.
pub fn format_journal_day(day: i32) -> String {
    let y = day / 10000;
    let m = (day / 100) % 100;
    let d = day % 100;
    format!("{y:04}-{m:02}-{d:02}")
}

/// Parse a canonical `"YYYY-MM-DD"` page name into `YYYYMMDD` integer if valid.
pub fn parse_journal_day_name(name: &str) -> Option<i32> {
    let trimmed = name.trim();
    if trimmed.len() != 10 {
        return None;
    }
    let nd = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()?;
    Some(journal_day(nd))
}

/// Format YYYYMMDD integer as a friendly Chinese date heading, e.g. `"2026年12月29日 · 星期二"`.
pub fn format_journal_day_zh(day: i32) -> String {
    let y = day / 10000;
    let m = ((day / 100) % 100) as u32;
    let d = (day % 100) as u32;
    let weekday = NaiveDate::from_ymd_opt(y, m, d)
        .map(|nd| match nd.weekday() {
            chrono::Weekday::Mon => "星期一",
            chrono::Weekday::Tue => "星期二",
            chrono::Weekday::Wed => "星期三",
            chrono::Weekday::Thu => "星期四",
            chrono::Weekday::Fri => "星期五",
            chrono::Weekday::Sat => "星期六",
            chrono::Weekday::Sun => "星期日",
        })
        .unwrap_or("");
    if weekday.is_empty() {
        format!("{y}年{m}月{d}日")
    } else {
        format!("{y}年{m}月{d}日 · {weekday}")
    }
}

/// Format a page's display title: journal pages show friendly Chinese date, regular pages show name.
pub fn format_page_heading(name: &str, journal_day: Option<i32>) -> String {
    match journal_day {
        Some(day) => format_journal_day_zh(day),
        None => name.to_string(),
    }
}

/// Format Unix millisecond timestamp as `"HH:MM"`.
pub fn format_time_hm(ts_ms: i64) -> String {
    Local
        .timestamp_millis_opt(ts_ms)
        .single()
        .map(|dt| dt.format("%H:%M").to_string())
        .unwrap_or_else(|| "--:--".to_string())
}

/// Link syntax style preserved in `block_links`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkStyle {
    WikiLink,
    Hashtag,
}

impl LinkStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WikiLink => "wikilink",
            Self::Hashtag => "hashtag",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "hashtag" => Self::Hashtag,
            _ => Self::WikiLink,
        }
    }
}

/// Parsed inline reference with exact UTF-8 byte offsets into `Block::content`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineSpan {
    pub style: LinkStyle,
    pub target: String,
    pub display_text: Option<String>,
    pub byte_start: usize,
    pub byte_end: usize,
}

/// Inline text formatting flags for reading-mode rich spans.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub code: bool,
}

/// Pre-parsed inline span for reading-mode rich text rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RichSpan {
    Text {
        text: String,
        style: InlineStyle,
    },
    Hyperlink {
        url: String,
        display: String,
        style: InlineStyle,
    },
    WikiLink {
        target: String,
        display: String,
        style: InlineStyle,
    },
    Hashtag {
        tag: String,
        style: InlineStyle,
    },
}

/// Unified note Page: daily journals (`journal_day: Some(YYYYMMDD)`) and regular pages (`None`)
/// share the exact same model, block storage, and bidirectional backlink graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub id: i64,
    pub name: String,
    pub journal_day: Option<i32>,
    pub is_explicit: bool,
    pub pinned: bool,
    pub created_at: i64,
    /// Creation time until the first edit to the title or content, in Unix milliseconds.
    pub updated_at: i64,
    pub aliases: Vec<String>,
    /// Whether the saved Markdown contains more than blank lines.
    pub has_content: bool,
    pub backlink_count: usize,
}

/// Keep stored edits tied to the original record across renames. A virtual
/// page acquires its ID in the transaction that saves the first edit.
#[derive(Debug, Clone)]
pub enum PageTarget {
    Stored(i64),
    Virtual(String),
}

impl From<i64> for PageTarget {
    fn from(id: i64) -> Self {
        Self::Stored(id)
    }
}

impl Page {
    pub fn target(&self) -> PageTarget {
        if self.id > 0 {
            PageTarget::Stored(self.id)
        } else {
            PageTarget::Virtual(self.name.clone())
        }
    }

    /// A virtual parent or an unopened date can have incoming links before its first edit.
    pub(crate) fn virtual_page(name: &str, backlink_count: usize) -> Self {
        Self {
            id: 0,
            name: name.to_owned(),
            journal_day: parse_journal_day_name(name),
            is_explicit: false,
            pinned: false,
            created_at: 0,
            updated_at: 0,
            aliases: Vec::new(),
            has_content: false,
            backlink_count,
        }
    }

    pub fn has_content_or_backlinks(&self) -> bool {
        self.has_content || self.backlink_count > 0
    }
}

/// A consistent snapshot of the page graph, including isolated pages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageGraph {
    pub pages: Vec<GraphPage>,
    pub links: Vec<GraphLink>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphPage {
    pub id: i64,
    pub name: String,
    pub is_journal: bool,
    pub is_explicit: bool,
}

/// Each pair of pages shares one link, with references counted by direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphLink {
    pub a: i64,
    pub b: i64,
    pub a_to_b: usize,
    pub b_to_a: usize,
}

impl GraphLink {
    pub fn references(&self) -> usize {
        self.a_to_b + self.b_to_a
    }
}

/// A single Markdown note Block belonging to a `Page`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub id: i64,
    pub page_id: i64,
    pub page_name: String,
    pub page_journal_day: Option<i32>,
    pub created_at: i64,
    pub updated_at: i64,
    pub content: String,
}

/// One daily journal page rendered in the infinite-scrolling Journal stream,
/// containing both its own blocks and any incoming backlinks referencing this date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalPageBundle {
    pub page: Page,
    pub blocks: Vec<Block>,
    pub backlinks: Vec<Block>,
}

/// Full data bundle for opening any unified Page (journal date page or regular topic/entity page).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageViewData {
    pub page: Page,
    pub blocks: Vec<Block>,
    /// Blocks that directly link to this page.
    pub backlinks: Vec<Block>,
    /// Blocks edited in this page's backlink section during the current visit
    /// that currently have no link to this page.
    #[serde(default)]
    pub retained_blocks: Vec<Block>,
    /// Display order (block IDs) across `backlinks` and `retained_blocks`
    /// following source-page document order.
    #[serde(default)]
    pub backlink_order: Vec<i64>,
    /// Direct children, including virtual parents of deeper pages.
    pub child_pages: Vec<Page>,
    /// Stored pages at every level below this page, used for cascade renames.
    pub descendant_count: usize,
    pub heatmap: Vec<HeatmapDay>,
    /// Aliases configured on `page` that equal another existing page's canonical name,
    /// so route matching treats those names as belonging to that other page.
    #[serde(default)]
    pub shadowed_aliases: Vec<String>,
}

impl PageViewData {
    /// Returns true when the view represents a persisted page or an active virtual parent
    /// with backlinks, retained blocks, or child pages.
    pub fn has_page_record(&self) -> bool {
        self.page.id > 0
            || !self.blocks.is_empty()
            || self.has_backlink_section()
            || !self.child_pages.is_empty()
    }

    /// Single source of truth for whether the backlink section should be visible.
    pub fn has_backlink_section(&self) -> bool {
        !self.backlinks.is_empty() || !self.retained_blocks.is_empty()
    }

    /// All blocks shown in the backlink section in source-page document order,
    /// paired with whether each block directly links to this page.
    pub fn backlink_section_items(&self) -> Vec<(&Block, bool)> {
        let mut by_id: std::collections::HashMap<i64, (&Block, bool)> =
            std::collections::HashMap::with_capacity(
                self.backlinks.len() + self.retained_blocks.len(),
            );
        for block in &self.backlinks {
            by_id.insert(block.id, (block, true));
        }
        for block in &self.retained_blocks {
            by_id.entry(block.id).or_insert((block, false));
        }
        let mut ordered = Vec::with_capacity(by_id.len());
        for id in &self.backlink_order {
            if let Some(item) = by_id.remove(id) {
                ordered.push(item);
            }
        }
        for block in &self.backlinks {
            if let Some(item) = by_id.remove(&block.id) {
                ordered.push(item);
            }
        }
        for block in &self.retained_blocks {
            if let Some(item) = by_id.remove(&block.id) {
                ordered.push(item);
            }
        }
        ordered
    }
}

/// Activity point for page backlink frequency heatmap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeatmapDay {
    pub journal_day: i32,
    pub count: usize,
}

/// An unlinked plain-text mention of a page inside another block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnlinkedMention {
    pub block_id: i64,
    pub page_name: String,
    pub page_journal_day: Option<i32>,
    pub created_at: i64,
    pub snippet: String,
    pub matched_text: String,
    pub byte_start: usize,
    pub byte_end: usize,
}

/// Search hit returned by FTS5 / substring search across all blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub block_id: i64,
    pub page_name: String,
    pub page_journal_day: Option<i32>,
    pub created_at: i64,
    pub snippet: String,
    pub content: String,
}

/// Autocomplete mode for the inline suggestion popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SuggestMode {
    WikiLink,
    Hashtag,
}

/// Autocomplete candidate page item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuggestItem {
    pub page_id: i64,
    pub page_name: String,
    pub matched_alias: Option<String>,
    pub backlink_count: usize,
    pub pinned: bool,
}
