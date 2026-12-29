use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{OptionalExtension, TransactionBehavior, params};

use crate::model::{
    Block, HeatmapDay, Page, PageViewData, SuggestItem, SuggestMode, TagTreeNode, UnlinkedMention,
    format_journal_day,
};
use crate::parser::{find_unlinked_occurrences, make_snippet};
use crate::refactor::RefactorError;
use crate::storage::{SuStorage, escape_like, infer_journal_day, row_to_block};

impl SuStorage {
    /// Fetch all pages with alias lists, own block counts, and incoming backlink counts.
    pub fn list_all_pages(&self) -> Result<Vec<Page>, RefactorError> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, p.journal_day, p.is_explicit, p.pinned, p.created_at,
                    (SELECT COUNT(*) FROM blocks b WHERE b.page_id = p.id) as block_count,
                    COUNT(DISTINCT l.block_id) as backlink_count,
                    SUM(CASE WHEN l.style = 'wikilink' THEN 1 ELSE 0 END) as wl_cnt,
                    SUM(CASE WHEN l.style = 'hashtag' THEN 1 ELSE 0 END) as ht_cnt
             FROM pages p
             LEFT JOIN block_links l ON l.target_page_id = p.id
             GROUP BY p.id
             ORDER BY p.pinned DESC, backlink_count DESC, block_count DESC, p.name ASC",
        )?;

        let aliases_map = self.load_all_aliases_map()?;
        let rows = stmt
            .query_map([], |row| map_page_row(row, &aliases_map))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Fetch a single page by canonical name.
    pub fn find_page_by_name(&self, name: &str) -> Result<Option<Page>, RefactorError> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, p.journal_day, p.is_explicit, p.pinned, p.created_at,
                    (SELECT COUNT(*) FROM blocks b WHERE b.page_id = p.id) as block_count,
                    COUNT(DISTINCT l.block_id) as backlink_count,
                    SUM(CASE WHEN l.style = 'wikilink' THEN 1 ELSE 0 END) as wl_cnt,
                    SUM(CASE WHEN l.style = 'hashtag' THEN 1 ELSE 0 END) as ht_cnt
             FROM pages p
             LEFT JOIN block_links l ON l.target_page_id = p.id
             WHERE p.name = ?1
             GROUP BY p.id",
        )?;
        let aliases_map = self.load_all_aliases_map()?;
        let row = stmt
            .query_row(params![name], |row| map_page_row(row, &aliases_map))
            .optional()?;
        Ok(row)
    }

    /// Fetch pages referenced from blocks on a specific journal day.
    pub fn list_day_linked_pages(&self, journal_day: i32) -> Result<Vec<Page>, RefactorError> {
        let mut stmt = self.conn.prepare(
            "SELECT tp.id, tp.name, tp.journal_day, tp.is_explicit, tp.pinned, tp.created_at,
                    (SELECT COUNT(*) FROM blocks b2 WHERE b2.page_id = tp.id) as block_count,
                    COUNT(DISTINCT l.block_id) as backlink_count,
                    SUM(CASE WHEN l.style = 'wikilink' THEN 1 ELSE 0 END) as wl_cnt,
                    SUM(CASE WHEN l.style = 'hashtag' THEN 1 ELSE 0 END) as ht_cnt
             FROM pages tp
             INNER JOIN block_links l ON l.target_page_id = tp.id
             INNER JOIN blocks b ON b.id = l.block_id
             INNER JOIN pages sp ON sp.id = b.page_id
             WHERE sp.journal_day = ?1
             GROUP BY tp.id
             ORDER BY backlink_count DESC, tp.name ASC",
        )?;

        let aliases_map = self.load_all_aliases_map()?;
        let rows = stmt
            .query_map(params![journal_day], |row| map_page_row(row, &aliases_map))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Load own blocks belonging directly to `page_id` in document order (`sort_order ASC`).
    pub fn load_blocks_for_page_id(&self, page_id: i64) -> Result<Vec<Block>, RefactorError> {
        let mut stmt = self.conn.prepare(
            "SELECT b.id, b.page_id, p.name, p.journal_day, b.created_at, b.updated_at, b.content
             FROM blocks b
             INNER JOIN pages p ON p.id = b.page_id
             WHERE b.page_id = ?1
             ORDER BY b.sort_order ASC, b.created_at ASC, b.id ASC",
        )?;
        let rows = stmt
            .query_map(params![page_id], row_to_block)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Load all incoming backlink blocks pointing to `canonical_name` (or its hierarchical sub-paths `name/...`),
    /// excluding blocks that already live on the exact same page.
    pub fn load_backlinks_for_page_name(
        &self,
        canonical_name: &str,
    ) -> Result<Vec<Block>, RefactorError> {
        let like_pattern = format!("{}/%", escape_like(canonical_name));
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT b.id, b.page_id, sp.name, sp.journal_day, b.created_at, b.updated_at, b.content
             FROM blocks b
             INNER JOIN pages sp ON sp.id = b.page_id
             INNER JOIN block_links l ON l.block_id = b.id
             INNER JOIN pages tp ON tp.id = l.target_page_id
             WHERE (tp.name = ?1 OR tp.name LIKE ?2 ESCAPE '\\')
               AND sp.name != ?1
             ORDER BY COALESCE(sp.journal_day, 0) DESC, b.created_at DESC",
        )?;
        let rows = stmt
            .query_map(params![canonical_name, &like_pattern], row_to_block)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Unified loader for opening any Page (journal date page or topic/entity page):
    /// returns the page metadata, its own blocks, incoming backlinks, unlinked mentions,
    /// child path pages, and backlink frequency heatmap.
    pub fn load_page_view(&self, name_or_alias: &str) -> Result<PageViewData, RefactorError> {
        let canonical = self
            .resolve_canonical_name(name_or_alias)?
            .unwrap_or_else(|| name_or_alias.trim().to_string());

        let all_pages = self.list_all_pages()?;
        let all_canonical_names: HashSet<String> =
            all_pages.iter().map(|p| p.name.clone()).collect();
        let direct_page = all_pages.iter().find(|p| p.name == canonical).cloned();

        let prefix = format!("{canonical}/");
        let child_pages: Vec<Page> = all_pages
            .into_iter()
            .filter(|p| p.name.starts_with(&prefix))
            .collect();

        let backlinks = self.load_backlinks_for_page_name(&canonical)?;

        let mut day_counts: BTreeMap<i32, usize> = BTreeMap::new();
        for blk in &backlinks {
            if let Some(day) = blk.page_journal_day {
                *day_counts.entry(day).or_insert(0) += 1;
            }
        }
        let heatmap: Vec<HeatmapDay> = day_counts
            .into_iter()
            .map(|(journal_day, count)| HeatmapDay { journal_day, count })
            .collect();

        let page = direct_page.unwrap_or(Page {
            id: 0,
            name: canonical.clone(),
            journal_day: infer_journal_day(&canonical),
            is_explicit: false,
            pinned: false,
            created_at: 0,
            aliases: Vec::new(),
            block_count: 0,
            backlink_count: backlinks.len(),
            has_wikilink: false,
            has_hashtag: !child_pages.is_empty(),
        });

        let blocks = if page.id > 0 {
            self.load_blocks_for_page_id(page.id)?
        } else {
            Vec::new()
        };

        let shadowed_aliases: Vec<String> = page
            .aliases
            .iter()
            .filter(|alias| **alias != page.name && all_canonical_names.contains(alias.as_str()))
            .cloned()
            .collect();

        let unlinked_mentions = self.find_unlinked_mentions(&page)?;

        Ok(PageViewData {
            page,
            blocks,
            backlinks,
            unlinked_mentions,
            child_pages,
            heatmap,
            shadowed_aliases,
        })
    }

    fn find_unlinked_mentions(&self, page: &Page) -> Result<Vec<UnlinkedMention>, RefactorError> {
        let mut needles: Vec<String> = Vec::new();
        if !page.name.is_empty() {
            needles.push(page.name.clone());
        }
        for alias in &page.aliases {
            if !alias.is_empty() && !needles.contains(alias) {
                needles.push(alias.clone());
            }
        }
        if needles.is_empty() {
            return Ok(Vec::new());
        }

        let mut results = Vec::new();
        let mut seen: HashSet<(i64, usize)> = HashSet::new();

        for needle in needles {
            let pattern = format!("%{}%", escape_like(&needle));
            let mut stmt = self.conn.prepare(
                "SELECT b.id, b.page_id, p.name, p.journal_day, b.created_at, b.updated_at, b.content
                 FROM blocks b
                 INNER JOIN pages p ON p.id = b.page_id
                 WHERE b.content LIKE ?1 ESCAPE '\\'
                   AND p.name != ?2
                 ORDER BY COALESCE(p.journal_day, 0) DESC, b.created_at DESC
                 LIMIT 100",
            )?;
            let candidates: Vec<Block> = stmt
                .query_map(params![pattern, &page.name], row_to_block)?
                .collect::<Result<Vec<_>, _>>()?;

            for blk in candidates {
                for range in find_unlinked_occurrences(&blk.content, &needle) {
                    if seen.insert((blk.id, range.start)) {
                        let snippet = make_snippet(&blk.content, range.start, range.end, 28);
                        results.push(UnlinkedMention {
                            block_id: blk.id,
                            page_name: blk.page_name.clone(),
                            page_journal_day: blk.page_journal_day,
                            created_at: blk.created_at,
                            snippet,
                            matched_text: blk.content[range.clone()].to_string(),
                            byte_start: range.start,
                            byte_end: range.end,
                        });
                    }
                }
            }
        }

        results.sort_by(|a, b| {
            b.page_journal_day
                .unwrap_or(0)
                .cmp(&a.page_journal_day.unwrap_or(0))
                .then_with(|| b.created_at.cmp(&a.created_at))
        });
        results.truncate(50);
        Ok(results)
    }

    /// Build hierarchical tag tree for the sidebar from all hashtag-used or path-structured pages.
    pub fn build_tag_tree(&self) -> Result<Vec<TagTreeNode>, RefactorError> {
        let pages = self.list_all_pages()?;
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();

        for page in &pages {
            if page.has_hashtag || page.name.contains('/') {
                counts.insert(page.name.clone(), page.backlink_count);
            }
        }

        #[derive(Default)]
        struct TrieNode {
            direct_count: usize,
            children: BTreeMap<String, TrieNode>,
        }

        let mut root = TrieNode::default();
        for (path, count) in counts {
            let mut cur = &mut root;
            for seg in path.split('/').filter(|s| !s.is_empty()) {
                cur = cur.children.entry(seg.to_string()).or_default();
            }
            cur.direct_count = count;
        }

        fn to_nodes(map: &BTreeMap<String, TrieNode>, prefix: &str) -> Vec<TagTreeNode> {
            let mut list = Vec::new();
            for (seg, node) in map {
                let full_path = if prefix.is_empty() {
                    seg.clone()
                } else {
                    format!("{prefix}/{seg}")
                };
                let children = to_nodes(&node.children, &full_path);
                let child_total: usize = children.iter().map(|c| c.total_count).sum();
                list.push(TagTreeNode {
                    segment: seg.clone(),
                    full_path,
                    direct_count: node.direct_count,
                    total_count: node.direct_count + child_total,
                    children,
                });
            }
            list.sort_by(|a, b| {
                b.total_count
                    .cmp(&a.total_count)
                    .then_with(|| a.segment.cmp(&b.segment))
            });
            list
        }

        Ok(to_nodes(&root.children, ""))
    }

    /// Query autocomplete candidates for WikiLink or Hashtag mode across all pages.
    pub fn query_suggest(
        &self,
        mode: SuggestMode,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SuggestItem>, RefactorError> {
        let q_lower = query.trim().to_lowercase();
        let all = self.list_all_pages()?;

        let mut scored: Vec<(i32, SuggestItem)> = Vec::new();
        for page in all {
            if page.backlink_count == 0 && page.block_count == 0 && !page.is_explicit {
                continue;
            }

            let name_lower = page.name.to_lowercase();
            let mut matched_alias: Option<String> = None;
            let mut match_score = score_text_match(&name_lower, &q_lower);

            if match_score == 0 {
                for alias in &page.aliases {
                    let s = score_text_match(&alias.to_lowercase(), &q_lower);
                    if s > 0 {
                        match_score = s.saturating_sub(10).max(1);
                        matched_alias = Some(alias.clone());
                        break;
                    }
                }
            }
            if match_score == 0 {
                continue;
            }

            if page.pinned {
                match_score += 25;
            }
            match mode {
                SuggestMode::Hashtag if page.has_hashtag || page.name.contains('/') => {
                    match_score += 20;
                }
                SuggestMode::WikiLink if page.has_wikilink || page.block_count > 0 => {
                    match_score += 10;
                }
                _ => {}
            }
            match_score += (page.backlink_count.min(50) as i32) * 2;

            scored.push((
                match_score,
                SuggestItem {
                    page_id: page.id,
                    page_name: page.name,
                    matched_alias,
                    backlink_count: page.backlink_count,
                    pinned: page.pinned,
                },
            ));
        }

        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.backlink_count.cmp(&a.1.backlink_count))
                .then_with(|| a.1.page_name.cmp(&b.1.page_name))
        });
        scored.truncate(limit);

        Ok(scored.into_iter().map(|(_, item)| item).collect())
    }

    /// Update a page's explicit metadata (pinned, aliases).
    pub fn update_page_meta(
        &mut self,
        page_id: i64,
        pinned: bool,
        aliases: &[String],
    ) -> Result<Page, RefactorError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let page_name: String = tx
            .query_row(
                "SELECT name FROM pages WHERE id = ?1",
                params![page_id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(RefactorError::PageNotFound(page_id))?;

        let clean_aliases: Vec<String> = aliases
            .iter()
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty() && a != &page_name)
            .collect();

        let is_explicit = pinned || !clean_aliases.is_empty();

        tx.execute(
            "UPDATE pages
             SET pinned = ?1, is_explicit = CASE WHEN ?2 = 1 THEN 1 ELSE is_explicit END
             WHERE id = ?3",
            params![pinned as i64, is_explicit as i64, page_id],
        )?;

        tx.execute(
            "DELETE FROM page_aliases WHERE page_id = ?1",
            params![page_id],
        )?;

        for alias in &clean_aliases {
            tx.execute(
                "INSERT OR IGNORE INTO page_aliases (alias, page_id) VALUES (?1, ?2)",
                params![alias, page_id],
            )?;
        }

        tx.commit()?;

        self.find_page_by_name(&page_name)?
            .ok_or(RefactorError::PageNotFound(page_id))
    }

    pub(crate) fn resolve_canonical_name(
        &self,
        name_or_alias: &str,
    ) -> Result<Option<String>, RefactorError> {
        let trimmed = name_or_alias.trim();
        let direct: Option<String> = self
            .conn
            .query_row(
                "SELECT name FROM pages WHERE name = ?1",
                params![trimmed],
                |row| row.get(0),
            )
            .optional()?;
        if direct.is_some() {
            return Ok(direct);
        }

        let via_alias: Option<String> = self
            .conn
            .query_row(
                "SELECT p.name
                 FROM page_aliases a
                 INNER JOIN pages p ON p.id = a.page_id
                 WHERE a.alias = ?1",
                params![trimmed],
                |row| row.get(0),
            )
            .optional()?;
        Ok(via_alias)
    }

    fn load_all_aliases_map(&self) -> Result<HashMap<i64, Vec<String>>, RefactorError> {
        let mut stmt = self
            .conn
            .prepare("SELECT page_id, alias FROM page_aliases ORDER BY alias ASC")?;
        let mut map: HashMap<i64, Vec<String>> = HashMap::new();
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for r in rows {
            let (pid, alias) = r?;
            map.entry(pid).or_default().push(alias);
        }
        Ok(map)
    }

    /// Convenience helper for loading a journal day by YYYYMMDD as a unified `PageViewData`.
    pub fn load_journal_day_view(&self, journal_day: i32) -> Result<PageViewData, RefactorError> {
        self.load_page_view(&format_journal_day(journal_day))
    }
}

fn map_page_row(
    row: &rusqlite::Row<'_>,
    aliases_map: &HashMap<i64, Vec<String>>,
) -> rusqlite::Result<Page> {
    let id: i64 = row.get(0)?;
    Ok(Page {
        id,
        name: row.get(1)?,
        journal_day: row.get(2)?,
        is_explicit: row.get::<_, i64>(3)? != 0,
        pinned: row.get::<_, i64>(4)? != 0,
        created_at: row.get(5)?,
        aliases: aliases_map.get(&id).cloned().unwrap_or_default(),
        block_count: row.get::<_, i64>(6)? as usize,
        backlink_count: row.get::<_, i64>(7)? as usize,
        has_wikilink: row.get::<_, Option<i64>>(8)?.unwrap_or(0) > 0,
        has_hashtag: row.get::<_, Option<i64>>(9)?.unwrap_or(0) > 0,
    })
}

fn score_text_match(candidate_lower: &str, query_lower: &str) -> i32 {
    if query_lower.is_empty() {
        10
    } else if candidate_lower == query_lower {
        100
    } else if candidate_lower.starts_with(query_lower) {
        80
    } else if candidate_lower.contains(query_lower) {
        50
    } else {
        0
    }
}
