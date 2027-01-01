use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::{OptionalExtension, TransactionBehavior, params, params_from_iter};

use crate::model::{
    Block, HeatmapDay, Page, PageTarget, PageViewData, SuggestItem, SuggestMode, UnlinkedMention,
    format_journal_day,
};
use crate::parser::{
    find_unlinked_occurrences_multi, is_valid_wikilink_display, is_valid_wikilink_target,
    make_snippet,
};
use crate::refactor::RefactorError;
use crate::storage::{SuStorage, escape_like, row_to_block};

const PAGE_FIELDS: &str = "p.id, p.name, p.journal_day, p.is_explicit, p.pinned, p.created_at,
    p.has_content,
    COUNT(DISTINCT l.block_id) AS backlink_count, p.updated_at";
const PAGE_ORDER: &str =
    "COALESCE(p.pinned, 0) DESC, backlink_count DESC, COALESCE(p.updated_at, 0) DESC";
const BACKLINK_ORDER: &str = "sp.journal_day DESC NULLS LAST, sp.created_at DESC, sp.name ASC,
    b.sort_order ASC, b.created_at ASC, b.id ASC";

struct BacklinkSectionData {
    backlinks: Vec<Block>,
    retained_blocks: Vec<Block>,
    order: Vec<i64>,
}

impl SuStorage {
    /// Fetch the directory with aliases and incoming backlink counts.
    pub fn list_all_pages(&self) -> Result<Vec<Page>, RefactorError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {PAGE_FIELDS}
             FROM page_documents p
             LEFT JOIN block_links l ON l.target_page_id = p.id
             GROUP BY p.id
             ORDER BY {PAGE_ORDER}, p.name",
        ))?;

        let aliases_map = self.load_all_aliases_map()?;
        let rows = stmt
            .query_map([], |row| map_page_row(row, &aliases_map))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Fetch a single page by canonical name.
    pub fn find_page_by_name(&self, name: &str) -> Result<Option<Page>, RefactorError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {PAGE_FIELDS}
             FROM page_documents p
             LEFT JOIN block_links l ON l.target_page_id = p.id
             WHERE p.name = ?1
             GROUP BY p.id",
        ))?;
        let empty_aliases = HashMap::new();
        let Some(mut page) = stmt
            .query_row(params![name], |row| map_page_row(row, &empty_aliases))
            .optional()?
        else {
            return Ok(None);
        };
        page.aliases = self.load_aliases_for_page_id(page.id)?;
        Ok(Some(page))
    }

    /// Group descendants by their first path segment. Missing intermediate pages stay virtual.
    /// The rename preview covers every stored descendant, including deeper levels.
    fn list_child_pages(&self, canonical_name: &str) -> Result<(Vec<Page>, usize), RefactorError> {
        let lower_bound = format!("{canonical_name}/");
        // ASCII '/' (0x2F) + 1 == '0' (0x30), so `[prefix, upper)` matches exact UTF-8 prefix.
        let upper_bound = format!("{canonical_name}0");
        // A stored child has its own backlink count. A virtual child gathers distinct
        // referring blocks from its descendants, just as when opening that page.
        let mut stmt = self.conn.prepare(&format!(
            "WITH paths AS (
                 SELECT id, substr(name, length(?1) + 1) AS suffix
                 FROM pages WHERE name >= ?1 AND name < ?2
             ), children AS (
                 SELECT id, ?1 || substr(suffix, 1, instr(suffix || '/', '/') - 1) AS child_name
                 FROM paths WHERE suffix <> '' AND substr(suffix, 1, 1) <> '/'
             )
             SELECT {PAGE_FIELDS}, c.child_name, COUNT(DISTINCT c.id) AS subtree_size
             FROM children c
             LEFT JOIN page_documents p ON p.name = c.child_name
             LEFT JOIN block_links l ON l.target_page_id = c.id AND (p.id IS NULL OR p.id = c.id)
             GROUP BY c.child_name
             ORDER BY {PAGE_ORDER}, c.child_name",
        ))?;
        let empty_aliases = HashMap::new();
        let mut rows = stmt.query(params![lower_bound, upper_bound])?;
        let mut children = Vec::new();
        let mut descendant_count = 0;
        while let Some(row) = rows.next()? {
            descendant_count += row.get::<_, usize>("subtree_size")?;
            let child = if row.get::<_, Option<i64>>("id")?.is_some() {
                map_page_row(row, &empty_aliases)?
            } else {
                Page::virtual_page(
                    &row.get::<_, String>("child_name")?,
                    row.get("backlink_count")?,
                )
            };
            children.push(child);
        }
        let ids: Vec<_> = children.iter().map(|p| p.id).filter(|&id| id > 0).collect();
        let mut aliases = self.load_aliases_for_page_ids(&ids)?;
        for page in &mut children {
            page.aliases = aliases.remove(&page.id).unwrap_or_default();
        }
        Ok((children, descendant_count))
    }

    /// Fetch pages referenced from blocks on a specific journal day.
    pub fn list_day_linked_pages(&self, journal_day: i32) -> Result<Vec<Page>, RefactorError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {PAGE_FIELDS}
             FROM page_documents p
             INNER JOIN block_links l ON l.target_page_id = p.id
             INNER JOIN blocks b ON b.id = l.block_id
             INNER JOIN pages sp ON sp.id = b.page_id
             WHERE sp.journal_day = ?1
             GROUP BY p.id
             ORDER BY backlink_count DESC, p.name ASC",
        ))?;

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

    /// Resolve `name_or_alias` to its stored canonical page name, falling back to
    /// the trimmed input when the page has no persisted record yet.
    pub fn canonical_page_name(&self, name_or_alias: &str) -> Result<String, RefactorError> {
        Ok(self
            .resolve_canonical_name(name_or_alias)?
            .unwrap_or_else(|| name_or_alias.trim().to_string()))
    }

    /// Load all incoming backlink blocks pointing to `canonical_name` (or its hierarchical sub-paths `name/...`),
    /// excluding blocks that already live on the exact same page.
    pub fn load_backlinks_for_page_name(
        &self,
        canonical_name: &str,
    ) -> Result<Vec<Block>, RefactorError> {
        let like_pattern = format!("{}/%", escape_like(canonical_name));
        let mut stmt = self.conn.prepare(&format!(
            "SELECT DISTINCT b.id, b.page_id, sp.name, sp.journal_day, b.created_at, b.updated_at, b.content
             FROM blocks b
             INNER JOIN pages sp ON sp.id = b.page_id
             INNER JOIN block_links l ON l.block_id = b.id
             INNER JOIN pages tp ON tp.id = l.target_page_id
             WHERE (tp.name = ?1 OR tp.name LIKE ?2 ESCAPE '\\')
               AND sp.name != ?1
             ORDER BY {BACKLINK_ORDER}",
        ))?;
        let rows = stmt
            .query_map(params![canonical_name, &like_pattern], row_to_block)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Load linked backlinks together with any visit-retained unlinked blocks from other pages,
    /// preserving a single authoritative source-page document order across both sets.
    fn load_backlink_section(
        &self,
        canonical_name: &str,
        retained_ids: &BTreeSet<i64>,
    ) -> Result<BacklinkSectionData, RefactorError> {
        if retained_ids.is_empty() {
            let backlinks = self.load_backlinks_for_page_name(canonical_name)?;
            let order = backlinks.iter().map(|b| b.id).collect();
            return Ok(BacklinkSectionData {
                backlinks,
                retained_blocks: Vec::new(),
                order,
            });
        }

        let like_pattern = format!("{}/%", escape_like(canonical_name));
        let placeholders = (0..retained_ids.len())
            .map(|idx| format!("?{}", idx + 3))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT b.id, b.page_id, sp.name, sp.journal_day, b.created_at, b.updated_at, b.content,
                    EXISTS (
                        SELECT 1
                        FROM block_links l
                        INNER JOIN pages tp ON tp.id = l.target_page_id
                        WHERE l.block_id = b.id
                          AND (tp.name = ?1 OR tp.name LIKE ?2 ESCAPE '\\')
                    ) AS is_linked
             FROM blocks b
             INNER JOIN pages sp ON sp.id = b.page_id
             WHERE sp.name != ?1
               AND (
                   EXISTS (
                       SELECT 1
                       FROM block_links l
                       INNER JOIN pages tp ON tp.id = l.target_page_id
                       WHERE l.block_id = b.id
                         AND (tp.name = ?1 OR tp.name LIKE ?2 ESCAPE '\\')
                   )
                   OR b.id IN ({placeholders})
               )
             ORDER BY {BACKLINK_ORDER}"
        );
        let mut bind_values: Vec<rusqlite::types::Value> =
            Vec::with_capacity(2 + retained_ids.len());
        bind_values.push(canonical_name.to_string().into());
        bind_values.push(like_pattern.into());
        for &id in retained_ids {
            bind_values.push(id.into());
        }
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params_from_iter(bind_values), |row| {
                let block = row_to_block(row)?;
                let is_linked = row.get::<_, i64>(7)? != 0;
                Ok((block, is_linked))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut backlinks = Vec::new();
        let mut retained_blocks = Vec::new();
        let mut order = Vec::with_capacity(rows.len());
        for (block, is_linked) in rows {
            order.push(block.id);
            if is_linked {
                backlinks.push(block);
            } else {
                retained_blocks.push(block);
            }
        }
        Ok(BacklinkSectionData {
            backlinks,
            retained_blocks,
            order,
        })
    }

    /// Unified loader for opening any Page (journal date page or topic/entity page):
    /// returns the page metadata, its own blocks, incoming backlinks,
    /// child path pages, and backlink frequency heatmap.
    /// Unlinked mentions are queried lazily via `load_unlinked_mentions`.
    pub fn load_page_view(&self, name_or_alias: &str) -> Result<PageViewData, RefactorError> {
        self.load_page_view_with_retained(name_or_alias, &BTreeSet::new())
    }

    /// Load a page view including any unlinked blocks retained during the current page visit.
    pub fn load_page_view_with_retained(
        &self,
        name_or_alias: &str,
        retained_ids: &BTreeSet<i64>,
    ) -> Result<PageViewData, RefactorError> {
        let canonical = self.canonical_page_name(name_or_alias)?;

        let direct_page = self.find_page_by_name(&canonical)?;
        let (child_pages, descendant_count) = self.list_child_pages(&canonical)?;
        let BacklinkSectionData {
            backlinks,
            retained_blocks,
            order: backlink_order,
        } = self.load_backlink_section(&canonical, retained_ids)?;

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

        let page = direct_page.unwrap_or_else(|| Page::virtual_page(&canonical, backlinks.len()));

        let blocks = if page.id > 0 {
            self.load_blocks_for_page_id(page.id)?
        } else {
            Vec::new()
        };

        let shadowed_aliases = self.find_shadowed_aliases(&page.name, &page.aliases)?;

        Ok(PageViewData {
            page,
            blocks,
            backlinks,
            retained_blocks,
            backlink_order,
            child_pages,
            descendant_count,
            heatmap,
            shadowed_aliases,
        })
    }

    /// Lazily discover unlinked plain-text mentions of `name_or_alias` (and its active aliases)
    /// across other pages. Returns `(canonical_page_name, mentions)`.
    pub fn load_unlinked_mentions(
        &self,
        name_or_alias: &str,
    ) -> Result<(String, Vec<UnlinkedMention>), RefactorError> {
        let canonical = self.canonical_page_name(name_or_alias)?;
        let page = self
            .find_page_by_name(&canonical)?
            .unwrap_or_else(|| Page::virtual_page(&canonical, 0));
        let shadowed_aliases = self.find_shadowed_aliases(&page.name, &page.aliases)?;
        let mentions = self.find_unlinked_mentions(&page, &shadowed_aliases)?;
        Ok((page.name, mentions))
    }

    fn find_shadowed_aliases(
        &self,
        page_name: &str,
        aliases: &[String],
    ) -> Result<Vec<String>, RefactorError> {
        let candidates: Vec<&str> = aliases
            .iter()
            .map(String::as_str)
            .filter(|alias| *alias != page_name)
            .collect();
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = (1..=candidates.len())
            .map(|idx| format!("?{idx}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!("SELECT name FROM pages WHERE name IN ({placeholders})");
        let mut stmt = self.conn.prepare(&sql)?;
        let existing: HashSet<String> = stmt
            .query_map(params_from_iter(candidates.iter().copied()), |row| {
                row.get::<_, String>(0)
            })?
            .collect::<Result<HashSet<_>, _>>()?;
        Ok(aliases
            .iter()
            .filter(|alias| **alias != page_name && existing.contains(alias.as_str()))
            .cloned()
            .collect())
    }

    fn find_unlinked_mentions(
        &self,
        page: &Page,
        shadowed_aliases: &[String],
    ) -> Result<Vec<UnlinkedMention>, RefactorError> {
        const MAX_CANDIDATES_PER_QUERY: i64 = 200;
        const MAX_MENTIONS: usize = 50;

        if !is_valid_wikilink_target(&page.name) {
            return Ok(Vec::new());
        }

        let shadowed: HashSet<&str> = shadowed_aliases.iter().map(String::as_str).collect();
        let mut needles: Vec<String> = Vec::new();
        needles.push(page.name.clone());
        for alias in &page.aliases {
            if !shadowed.contains(alias.as_str())
                && is_valid_wikilink_display(alias)
                && !needles.contains(alias)
            {
                needles.push(alias.clone());
            }
        }

        let fts_needles: Vec<&str> = needles
            .iter()
            .map(String::as_str)
            .filter(|n| n.chars().count() >= 3)
            .collect();
        let short_needles: Vec<&str> = needles
            .iter()
            .map(String::as_str)
            .filter(|n| n.chars().count() < 3)
            .collect();

        let mut candidates_by_id: HashMap<i64, MentionCandidate> = HashMap::new();

        if !fts_needles.is_empty() {
            let match_expr = fts_needles
                .iter()
                .map(|n| format!("\"{}\"", n.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(" OR ");
            let mut stmt = self.conn.prepare(
                "SELECT b.id, p.name, p.journal_day, b.created_at, b.content
                 FROM blocks_fts f
                 INNER JOIN blocks b ON b.id = f.rowid
                 INNER JOIN pages p ON p.id = b.page_id
                 WHERE blocks_fts MATCH ?1
                   AND p.name != ?2
                 ORDER BY COALESCE(p.journal_day, 0) DESC, b.created_at DESC
                 LIMIT ?3",
            )?;
            let rows = stmt.query_map(
                params![&match_expr, &page.name, MAX_CANDIDATES_PER_QUERY],
                map_mention_candidate,
            )?;
            for row in rows {
                let cand = row?;
                candidates_by_id.entry(cand.block_id).or_insert(cand);
            }
        }

        if !short_needles.is_empty() {
            let like_clauses = (0..short_needles.len())
                .map(|idx| format!("b.content LIKE ?{} ESCAPE '\\'", idx + 2))
                .collect::<Vec<_>>()
                .join(" OR ");
            let limit_param = short_needles.len() + 2;
            let sql = format!(
                "SELECT b.id, p.name, p.journal_day, b.created_at, b.content
                 FROM blocks b
                 INNER JOIN pages p ON p.id = b.page_id
                 WHERE p.name != ?1
                   AND ({like_clauses})
                 ORDER BY COALESCE(p.journal_day, 0) DESC, b.created_at DESC
                 LIMIT ?{limit_param}"
            );
            let mut sql_params: Vec<rusqlite::types::Value> =
                Vec::with_capacity(short_needles.len() + 2);
            sql_params.push(rusqlite::types::Value::Text(page.name.clone()));
            for needle in &short_needles {
                sql_params.push(rusqlite::types::Value::Text(format!(
                    "%{}%",
                    escape_like(needle)
                )));
            }
            sql_params.push(rusqlite::types::Value::Integer(MAX_CANDIDATES_PER_QUERY));

            let mut stmt = self.conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(sql_params), map_mention_candidate)?;
            for row in rows {
                let cand = row?;
                candidates_by_id.entry(cand.block_id).or_insert(cand);
            }
        }

        if candidates_by_id.is_empty() {
            return Ok(Vec::new());
        }

        let mut candidates: Vec<MentionCandidate> = candidates_by_id.into_values().collect();
        candidates.sort_by(|a, b| {
            b.page_journal_day
                .unwrap_or(0)
                .cmp(&a.page_journal_day.unwrap_or(0))
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| b.block_id.cmp(&a.block_id))
        });

        let needle_refs: Vec<&str> = needles.iter().map(String::as_str).collect();
        let mut results = Vec::new();
        for cand in candidates {
            for range in find_unlinked_occurrences_multi(&cand.content, &needle_refs) {
                let snippet = make_snippet(&cand.content, range.start, range.end, 28);
                results.push(UnlinkedMention {
                    block_id: cand.block_id,
                    page_name: cand.page_name.clone(),
                    page_journal_day: cand.page_journal_day,
                    created_at: cand.created_at,
                    snippet,
                    matched_text: cand.content[range.clone()].to_string(),
                    byte_start: range.start,
                    byte_end: range.end,
                });
                if results.len() >= MAX_MENTIONS {
                    return Ok(results);
                }
            }
        }

        Ok(results)
    }

    /// Query autocomplete candidates across all pages uniformly for both `[[` and `#` links.
    pub fn query_suggest(
        &self,
        _mode: SuggestMode,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SuggestItem>, RefactorError> {
        let q_lower = query.trim().to_lowercase();
        let all = self.list_all_pages()?;

        let mut scored: Vec<(i32, SuggestItem)> = Vec::new();
        for page in all
            .into_iter()
            .filter(|page| page.is_explicit || page.has_content_or_backlinks())
        {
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
            if page.has_content {
                match_score += 10;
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

    /// A parent with only child pages becomes an explicit page on its first pin.
    pub fn toggle_page_pin(&mut self, page_name: &str) -> Result<(), RefactorError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let id = super::resolve_or_create_page(
            &tx, page_name.trim(), crate::model::now_millis(), true,
        )?;
        tx.execute(
            "UPDATE pages SET pinned = NOT pinned WHERE id = ?1",
            params![id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Update a page's explicit metadata (pinned, aliases).
    pub fn update_page_meta(
        &mut self,
        target: impl Into<PageTarget>,
        pinned: bool,
        aliases: &[String],
    ) -> Result<Page, RefactorError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let page_id = match target.into() {
            PageTarget::Stored(id) => id,
            PageTarget::Virtual(name) => {
                super::resolve_or_create_page(&tx, &name, crate::model::now_millis(), true)?
            }
        };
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

    fn load_aliases_for_page_id(&self, page_id: i64) -> Result<Vec<String>, RefactorError> {
        let mut stmt = self
            .conn
            .prepare("SELECT alias FROM page_aliases WHERE page_id = ?1 ORDER BY alias ASC")?;
        let rows = stmt
            .query_map(params![page_id], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn load_aliases_for_page_ids(
        &self,
        page_ids: &[i64],
    ) -> Result<HashMap<i64, Vec<String>>, RefactorError> {
        if page_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let placeholders = (1..=page_ids.len())
            .map(|idx| format!("?{idx}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT page_id, alias FROM page_aliases WHERE page_id IN ({placeholders}) ORDER BY alias ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut map: HashMap<i64, Vec<String>> = HashMap::new();
        let rows = stmt.query_map(params_from_iter(page_ids.iter().copied()), |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        for r in rows {
            let (pid, alias) = r?;
            map.entry(pid).or_default().push(alias);
        }
        Ok(map)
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

struct MentionCandidate {
    block_id: i64,
    page_name: String,
    page_journal_day: Option<i32>,
    created_at: i64,
    content: String,
}

fn map_mention_candidate(row: &rusqlite::Row<'_>) -> rusqlite::Result<MentionCandidate> {
    Ok(MentionCandidate {
        block_id: row.get(0)?,
        page_name: row.get(1)?,
        page_journal_day: row.get(2)?,
        created_at: row.get(3)?,
        content: row.get(4)?,
    })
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
        has_content: row.get(6)?,
        backlink_count: row.get::<_, i64>(7)? as usize,
        updated_at: row.get(8)?,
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
