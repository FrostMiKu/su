use std::collections::HashSet;

use mirui::prelude::*;
use mirui::ui::widgets::tree_view::{TreeNodeId, TreeRow, TreeSource};
use su_core::model::{Page, TagTreeNode, format_journal_day, format_time_hm};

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
    pub has_hashtag: bool,
    pub has_wikilink: bool,
}

/// Snapshot of one visible hierarchical tag row rendered in the sidebar Tags section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagTreeDisplayRow {
    pub node_id: u32,
    pub full_path: String,
    pub segment: String,
    pub total_count: usize,
    pub depth: u8,
    pub has_children: bool,
    pub expanded: bool,
}

/// Anchored right-click context menu target for a sidebar or directory page entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageContextMenu {
    pub menu_seq: u64,
    pub page_name: String,
    pub anchor_x: Fixed,
    pub anchor_y: Fixed,
    pub from_recent: bool,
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
    #[observe]
    pub has_hashtag: bool,
    #[observe]
    pub has_wikilink: bool,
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
            has_hashtag: p.has_hashtag,
            has_wikilink: p.has_wikilink,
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

/// Visible projected row for the sidebar hierarchical tag `TreeView` (`LazyList` + `TreeGuides`).
#[model]
#[derive(Clone)]
pub struct TagRowItem {
    pub node_id: u32,
    pub full_path: String,
    #[observe]
    pub segment: String,
    #[observe]
    pub total_count: usize,
    #[observe]
    pub depth: u8,
    #[observe]
    pub has_children: bool,
    #[observe]
    pub expanded: bool,
    #[observe]
    pub is_last: bool,
    #[observe]
    pub guides_mask: u64,
}

#[model]
impl TagRowItem {
    pub fn full_path(&self) -> String {
        self.full_path.clone()
    }

    pub fn node_id(&self) -> u32 {
        self.node_id
    }
}

#[derive(Clone, Debug)]
pub(crate) struct TagStoreNode {
    pub segment: String,
    pub full_path: String,
    pub total_count: usize,
    pub children: Vec<TreeNodeId>,
}

/// Hierarchical tag data source implementing `mirui`'s `TreeSource` for GUI & TUI `TreeView`.
#[derive(Clone, Debug, Default)]
pub(crate) struct TagTreeStore {
    pub nodes: Vec<TagStoreNode>,
    pub roots: Vec<TreeNodeId>,
    pub collapsed: HashSet<String>,
}

impl TagTreeStore {
    pub fn rebuild_from(&mut self, tree: &[TagTreeNode]) {
        self.nodes.clear();
        self.roots.clear();
        for node in tree {
            let id = self.insert_recursive(node);
            self.roots.push(id);
        }
    }

    fn insert_recursive(&mut self, node: &TagTreeNode) -> TreeNodeId {
        let id = TreeNodeId(self.nodes.len() as u32);
        self.nodes.push(TagStoreNode {
            segment: node.segment.clone(),
            full_path: node.full_path.clone(),
            total_count: node.total_count,
            children: Vec::new(),
        });
        let mut child_ids = Vec::with_capacity(node.children.len());
        for child in &node.children {
            child_ids.push(self.insert_recursive(child));
        }
        self.nodes[id.0 as usize].children = child_ids;
        id
    }

    pub fn get(&self, id: TreeNodeId) -> Option<&TagStoreNode> {
        self.nodes.get(id.0 as usize)
    }

    pub fn toggle_node(&mut self, id: TreeNodeId) -> bool {
        let Some(node) = self.nodes.get(id.0 as usize) else {
            return false;
        };
        if node.children.is_empty() {
            return false;
        }
        let path = node.full_path.clone();
        if !self.collapsed.remove(&path) {
            self.collapsed.insert(path);
        }
        true
    }

    pub fn set_expanded(&mut self, id: TreeNodeId, expand: bool) -> bool {
        let Some(node) = self.nodes.get(id.0 as usize) else {
            return false;
        };
        if node.children.is_empty() {
            return false;
        }
        if expand {
            self.collapsed.remove(&node.full_path)
        } else {
            self.collapsed.insert(node.full_path.clone())
        }
    }

    pub fn to_row_item(&self, row: TreeRow) -> Option<TagRowItem> {
        let node = self.get(row.id)?;
        Some(TagRowItem {
            node_id: row.id.0,
            full_path: node.full_path.clone(),
            segment: node.segment.clone(),
            total_count: node.total_count,
            depth: row.depth,
            has_children: row.has_children,
            expanded: row.expanded,
            is_last: row.is_last,
            guides_mask: row.guides_mask,
        })
    }
}

impl TreeSource for TagTreeStore {
    fn root_count(&self) -> usize {
        self.roots.len()
    }

    fn root_at(&self, index: usize) -> TreeNodeId {
        self.roots[index]
    }

    fn child_count(&self, id: TreeNodeId) -> usize {
        self.nodes
            .get(id.0 as usize)
            .map_or(0, |n| n.children.len())
    }

    fn child_at(&self, id: TreeNodeId, index: usize) -> TreeNodeId {
        self.nodes[id.0 as usize].children[index]
    }

    fn is_expanded(&self, id: TreeNodeId) -> bool {
        self.nodes
            .get(id.0 as usize)
            .is_some_and(|n| !self.collapsed.contains(&n.full_path))
    }
}
