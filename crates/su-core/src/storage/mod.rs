mod document;
mod export;
mod graph;
mod journal_queries;
mod links;
mod page_queries;
mod refactor;
mod search_queries;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::model::{Block, BlockDirection, DeleteMode, now_millis, parse_journal_day_name};
use crate::refactor::{RefactorError, apply_patches, compute_delete_patches};
use crate::storage::links::{
    cleanup_implicit_orphans, fetch_linked_page_ids, resolve_or_create_page, sync_block_links,
};

pub struct SuStorage {
    pub(crate) conn: Connection,
    excerpts: HashMap<i64, document::Excerpt>,
}

impl SuStorage {
    /// Open (or create) the SQLite database at `path` and initialize the unified Page/Block schema.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, RefactorError> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        Self::from_connection(Connection::open(path)?)
    }

    /// Open an in-memory SQLite database (for unit tests).
    pub fn open_in_memory() -> Result<Self, RefactorError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(conn: Connection) -> Result<Self, RefactorError> {
        let mut storage = Self {
            conn,
            excerpts: HashMap::new(),
        };
        storage.init_schema()?;
        Ok(storage)
    }

    fn init_schema(&mut self) -> Result<(), RefactorError> {
        self.conn.execute_batch(
            r#"
            PRAGMA foreign_keys = ON;
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS pages (
                id          INTEGER PRIMARY KEY AUTOINCREMENT,
                name        TEXT    NOT NULL UNIQUE,
                journal_day INTEGER,
                is_explicit INTEGER NOT NULL DEFAULT 0,
                pinned      INTEGER NOT NULL DEFAULT 0,
                created_at  INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_pages_name ON pages(name);
            CREATE INDEX IF NOT EXISTS idx_pages_journal_day ON pages(journal_day DESC);

            CREATE TABLE IF NOT EXISTS blocks (
                id         INTEGER PRIMARY KEY AUTOINCREMENT,
                page_id    INTEGER NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
                sort_order REAL    NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                content    TEXT    NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_blocks_page ON blocks(page_id, sort_order ASC, created_at ASC);

            CREATE TABLE IF NOT EXISTS page_aliases (
                alias   TEXT    PRIMARY KEY,
                page_id INTEGER NOT NULL REFERENCES pages(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS block_links (
                block_id       INTEGER NOT NULL REFERENCES blocks(id) ON DELETE CASCADE,
                target_page_id INTEGER NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
                style          TEXT    NOT NULL CHECK (style IN ('wikilink', 'hashtag')),
                display_text   TEXT,
                byte_start     INTEGER NOT NULL,
                byte_end       INTEGER NOT NULL,
                PRIMARY KEY (block_id, byte_start)
            );
            CREATE INDEX IF NOT EXISTS idx_block_links_target ON block_links(target_page_id, block_id DESC);

            CREATE VIRTUAL TABLE IF NOT EXISTS blocks_fts USING fts5(
                content,
                content='blocks',
                content_rowid='id',
                tokenize='trigram'
            );

            CREATE TABLE IF NOT EXISTS refactor_log (
                id            INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at    INTEGER NOT NULL,
                summary       TEXT    NOT NULL,
                snapshot_json TEXT    NOT NULL
            );
            "#,
        )?;
        // Ensure `sort_order` exists on databases created before block ordering was added
        let _ = self.conn.execute(
            "ALTER TABLE blocks ADD COLUMN sort_order REAL NOT NULL DEFAULT 0",
            [],
        );
        let version: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version < 1 {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            links::refresh_wikilink_index(&tx)?;
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        }
        if version < 2 {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            document::split_linked_records(&tx)?;
            tx.pragma_update(None, "user_version", 2)?;
            tx.commit()?;
        }
        if version < 3 {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            if !tx
                .prepare("SELECT * FROM pages LIMIT 0")?
                .column_names()
                .contains(&"last_edited_at")
            {
                tx.execute("ALTER TABLE pages ADD COLUMN last_edited_at INTEGER", [])?;
            }
            tx.execute_batch(include_str!("page_edits.sql"))?;
            tx.pragma_update(None, "user_version", 3)?;
            tx.commit()?;
        }
        // Derive presence from saved Markdown on read. Empty lines remain
        // editable but do not make a journal day active.
        self.conn.execute_batch(
            "CREATE TEMP VIEW page_documents AS
             SELECT p.*, EXISTS (
                 SELECT 1 FROM blocks b WHERE b.page_id = p.id
                   AND trim(b.content, char(9, 10, 13, 32)) <> ''
             ) AS has_content FROM pages p",
        )?;
        Ok(())
    }

    /// Ensure a page exists explicitly (used for creating standalone pages or today's journal page).
    pub fn ensure_page(&mut self, page_name: &str, explicit: bool) -> Result<i64, RefactorError> {
        let trimmed = page_name.trim();
        let now = now_millis();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let page_id = resolve_or_create_page(&tx, trimmed, now, explicit)?;
        tx.commit()?;
        Ok(page_id)
    }

    /// Create a new block inside any page, optionally inserted immediately after `after_block_id`.
    pub fn create_block(&mut self, page_name: &str, content: &str) -> Result<Block, RefactorError> {
        self.create_block_after_with_ts(page_name, None, content, now_millis())
    }

    pub fn create_block_after(
        &mut self,
        page_name: &str,
        after_block_id: Option<i64>,
        content: &str,
    ) -> Result<Block, RefactorError> {
        self.create_block_after_with_ts(page_name, after_block_id, content, now_millis())
    }

    pub fn create_block_with_ts(
        &mut self,
        page_name: &str,
        content: &str,
        ts_ms: i64,
    ) -> Result<Block, RefactorError> {
        self.create_block_after_with_ts(page_name, None, content, ts_ms)
    }

    pub fn create_block_after_with_ts(
        &mut self,
        page_name: &str,
        after_block_id: Option<i64>,
        content: &str,
        ts_ms: i64,
    ) -> Result<Block, RefactorError> {
        let trimmed = page_name.trim();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let page_id = resolve_or_create_page(&tx, trimmed, ts_ms, true)?;
        let (canonical_name, journal_day): (String, Option<i32>) = tx.query_row(
            "SELECT name, journal_day FROM pages WHERE id = ?1",
            params![page_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        let sort_order = compute_insert_sort_order(&tx, page_id, after_block_id)?;

        tx.execute(
            "INSERT INTO blocks (page_id, sort_order, created_at, updated_at, content) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![page_id, sort_order, ts_ms, ts_ms, content],
        )?;
        let block_id = tx.last_insert_rowid();
        fts_insert(&tx, block_id, content)?;
        sync_block_links(&tx, block_id, content, ts_ms)?;
        tx.commit()?;

        Ok(Block {
            id: block_id,
            page_id,
            page_name: canonical_name,
            page_journal_day: journal_day,
            created_at: ts_ms,
            updated_at: ts_ms,
            content: content.to_string(),
        })
    }

    /// Update an existing block's content, re-indexing links, FTS5, and cleaning implicit orphans.
    pub fn update_block(
        &mut self,
        block_id: i64,
        new_content: &str,
    ) -> Result<Block, RefactorError> {
        let now = now_millis();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let block = write_block_content(&tx, block_id, new_content, now)?;
        sync_block_links(&tx, block_id, new_content, now)?;
        tx.commit()?;
        Ok(block)
    }

    /// Atomically update `block_id` to `left_content` and insert a new block containing
    /// `right_content` immediately after it in sort order within a single SQLite transaction.
    pub fn split_block(
        &mut self,
        block_id: i64,
        left_content: &str,
        right_content: &str,
    ) -> Result<(Block, Block), RefactorError> {
        let now = now_millis();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let original_block = write_block_content(&tx, block_id, left_content, now)?;
        let page_id = original_block.page_id;
        let new_sort_order = compute_insert_sort_order(&tx, page_id, Some(block_id))?;
        tx.execute(
            "INSERT INTO blocks (page_id, sort_order, created_at, updated_at, content)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![page_id, new_sort_order, now, now, right_content],
        )?;
        let new_block_id = tx.last_insert_rowid();
        fts_insert(&tx, new_block_id, right_content)?;

        // Sync links on the right half first so implicit pages moved across the split keep their IDs.
        sync_block_links(&tx, new_block_id, right_content, now)?;
        sync_block_links(&tx, block_id, left_content, now)?;
        tx.commit()?;

        let new_block = Block {
            id: new_block_id,
            page_id,
            page_name: original_block.page_name.clone(),
            page_journal_day: original_block.page_journal_day,
            created_at: now,
            updated_at: now,
            content: right_content.to_string(),
        };
        Ok((original_block, new_block))
    }

    /// Remove one boundary, retaining the left block and the exact join offset.
    /// Read the neighbor inside the transaction so queued saves are included.
    pub fn merge_blocks(
        &mut self,
        block_id: i64,
        neighbor_id: i64,
        direction: BlockDirection,
        draft: &str,
    ) -> Result<(Block, usize), RefactorError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (left_id, right_id) = match direction {
            BlockDirection::Previous => (neighbor_id, block_id),
            BlockDirection::Next => (block_id, neighbor_id),
        };
        // Match the page's full display order, including ties after reordering.
        let pair = tx
            .query_row(
                "SELECT l.content, r.content FROM blocks l
             JOIN blocks r ON r.id = (
                 SELECT b.id FROM blocks b
                 WHERE b.page_id = l.page_id AND (b.sort_order, b.created_at, b.id)
                       > (l.sort_order, l.created_at, l.id)
                 ORDER BY b.sort_order, b.created_at, b.id LIMIT 1
             )
             WHERE l.id = ?1 AND r.id = ?2",
                params![left_id, right_id],
                |row| match direction {
                    BlockDirection::Previous => Ok((row.get::<_, String>(0)?, draft.to_owned())),
                    BlockDirection::Next => Ok((draft.to_owned(), row.get::<_, String>(1)?)),
                },
            )
            .optional()?
            .ok_or(RefactorError::BlocksNotAdjacent)?;
        let (mut content, right) = pair;
        let caret = content.len();
        content.push_str(&right);
        let now = now_millis();
        let merged = write_block_content(&tx, left_id, &content, now)?;
        // Index the retained links before cleaning up the removed block's targets.
        sync_block_links(&tx, left_id, &content, now)?;
        delete_block_tx(&tx, right_id)?;
        tx.commit()?;
        Ok((merged, caret))
    }

    /// Delete a block, updating FTS5 and removing newly orphaned implicit pages.
    pub fn delete_block(&mut self, block_id: i64) -> Result<Option<String>, RefactorError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let page_name = delete_block_tx(&tx, block_id)?;
        tx.commit()?;
        Ok(page_name)
    }

    /// Permanently delete a page and its own blocks, unwrapping incoming links from
    /// other pages into plain text so future edits keep the page deleted.
    pub fn delete_page(&mut self, page_id: i64) -> Result<(String, usize), RefactorError> {
        let now = now_millis();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let Some(page_name) = tx
            .query_row(
                "SELECT name FROM pages WHERE id = ?1",
                params![page_id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        else {
            return Err(RefactorError::PageNotFound(page_id));
        };

        let mut matched_targets = HashSet::new();
        matched_targets.insert(page_name.clone());
        {
            let mut stmt = tx.prepare("SELECT alias FROM page_aliases WHERE page_id = ?1")?;
            let aliases = stmt.query_map(params![page_id], |r| r.get::<_, String>(0))?;
            for alias in aliases {
                matched_targets.insert(alias?);
            }
        }

        // 1. Unwrap incoming links in blocks belonging to other pages.
        let incoming_blocks: Vec<(i64, String)> = {
            let mut stmt = tx.prepare(
                "SELECT DISTINCT b.id, b.content
                 FROM blocks b
                 INNER JOIN block_links l ON l.block_id = b.id
                 WHERE l.target_page_id = ?1 AND b.page_id != ?1",
            )?;
            let rows = stmt
                .query_map(params![page_id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };

        let mut unwrapped_links = 0usize;
        for (block_id, old_content) in incoming_blocks {
            let patches =
                compute_delete_patches(&old_content, &matched_targets, DeleteMode::UnwrapText);
            if patches.is_empty() {
                continue;
            }
            unwrapped_links += patches.len();
            let new_content = apply_patches(&old_content, patches)?;
            fts_delete(&tx, block_id, &old_content)?;
            tx.execute(
                "UPDATE blocks SET content = ?1, updated_at = ?2 WHERE id = ?3",
                params![&new_content, now, block_id],
            )?;
            fts_insert(&tx, block_id, &new_content)?;
            sync_block_links(&tx, block_id, &new_content, now)?;
        }

        // 2. Delete all own blocks from FTS and collect linked targets for orphan cleanup.
        let own_blocks: Vec<(i64, String)> = {
            let mut stmt = tx.prepare("SELECT id, content FROM blocks WHERE page_id = ?1")?;
            let rows = stmt
                .query_map(params![page_id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        let mut linked_targets = Vec::new();
        for (block_id, content) in own_blocks {
            linked_targets.extend(fetch_linked_page_ids(&tx, block_id)?);
            fts_delete(&tx, block_id, &content)?;
            tx.execute("DELETE FROM blocks WHERE id = ?1", params![block_id])?;
        }

        // 3. Delete the page itself (cascading aliases and remaining link rows).
        tx.execute("DELETE FROM pages WHERE id = ?1", params![page_id])?;

        // 4. Remove any implicit pages that became orphaned by deleting this page's blocks.
        linked_targets.retain(|&id| id != page_id);
        linked_targets.sort_unstable();
        linked_targets.dedup();
        cleanup_implicit_orphans(&tx, &linked_targets)?;

        tx.commit()?;
        Ok((page_name, unwrapped_links))
    }

    /// Remove all pages, blocks, aliases, links, FTS entries, and refactor history
    /// to return the workspace to a clean empty state.
    pub fn clear_all_data(&mut self) -> Result<usize, RefactorError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("DELETE FROM block_links", [])?;
        tx.execute("DELETE FROM page_aliases", [])?;
        tx.execute("DELETE FROM blocks", [])?;
        let deleted_pages = tx.execute("DELETE FROM pages", [])?;
        tx.execute("DELETE FROM refactor_log", [])?;
        tx.execute("INSERT INTO blocks_fts(blocks_fts) VALUES('rebuild')", [])?;

        tx.commit()?;
        Ok(deleted_pages)
    }

    /// Reorder or move `block_id` into `target_page_name` right after `after_block_id`
    /// (`None` places it at the very beginning of the page).
    pub fn move_block(
        &mut self,
        block_id: i64,
        target_page_name: &str,
        after_block_id: Option<i64>,
    ) -> Result<bool, RefactorError> {
        if after_block_id == Some(block_id) {
            return Ok(false);
        }
        let trimmed = target_page_name.trim();
        if trimmed.is_empty() {
            return Ok(false);
        }
        let now = now_millis();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let exists: Option<i64> = tx
            .query_row(
                "SELECT id FROM blocks WHERE id = ?1",
                params![block_id],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(false);
        }

        let target_page_id = resolve_or_create_page(&tx, trimmed, now, true)?;
        let new_order = match after_block_id {
            Some(after_id) => compute_insert_sort_order(&tx, target_page_id, Some(after_id))?,
            None => {
                let min_order: Option<f64> = tx.query_row(
                    "SELECT MIN(sort_order) FROM blocks WHERE page_id = ?1 AND id != ?2",
                    params![target_page_id, block_id],
                    |r| r.get::<_, Option<f64>>(0),
                )?;
                min_order.unwrap_or(1000.0) - 1000.0
            }
        };

        tx.execute(
            "UPDATE blocks SET page_id = ?1, sort_order = ?2, updated_at = ?3 WHERE id = ?4",
            params![target_page_id, new_order, now, block_id],
        )?;
        tx.commit()?;
        Ok(true)
    }

    pub fn get_block(&self, block_id: i64) -> Result<Option<Block>, RefactorError> {
        let row = self
            .conn
            .query_row(
                "SELECT b.id, b.page_id, p.name, p.journal_day, b.created_at, b.updated_at, b.content
                 FROM blocks b
                 INNER JOIN pages p ON p.id = b.page_id
                 WHERE b.id = ?1",
                params![block_id],
                row_to_block,
            )
            .optional()?;
        Ok(row)
    }
}

fn write_block_content(
    tx: &Transaction<'_>,
    block_id: i64,
    content: &str,
    now: i64,
) -> Result<Block, RefactorError> {
    let (page_id, page_name, page_journal_day, created_at, old_content): (
        i64,
        String,
        Option<i32>,
        i64,
        String,
    ) = tx
        .query_row(
            "SELECT b.page_id, p.name, p.journal_day, b.created_at, b.content
             FROM blocks b
             INNER JOIN pages p ON p.id = b.page_id
             WHERE b.id = ?1",
            params![block_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()?
        .ok_or(RefactorError::BlockNotFound(block_id))?;

    tx.execute(
        "UPDATE blocks SET content = ?1, updated_at = ?2 WHERE id = ?3",
        params![content, now, block_id],
    )?;
    fts_delete(tx, block_id, &old_content)?;
    fts_insert(tx, block_id, content)?;
    Ok(Block {
        id: block_id,
        page_id,
        page_name,
        page_journal_day,
        created_at,
        updated_at: now,
        content: content.to_owned(),
    })
}

fn delete_block_tx(tx: &Transaction<'_>, block_id: i64) -> Result<Option<String>, RefactorError> {
    let row: Option<(i64, String, String)> = tx
        .query_row(
            "SELECT b.page_id, p.name, b.content
             FROM blocks b
             INNER JOIN pages p ON p.id = b.page_id
             WHERE b.id = ?1",
            params![block_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let Some((page_id, page_name, old_content)) = row else {
        return Ok(None);
    };

    let mut candidates = fetch_linked_page_ids(tx, block_id)?;
    candidates.push(page_id);

    fts_delete(tx, block_id, &old_content)?;
    tx.execute("DELETE FROM blocks WHERE id = ?1", params![block_id])?;
    cleanup_implicit_orphans(tx, &candidates)?;

    Ok(Some(page_name))
}

pub(crate) fn row_to_block(row: &rusqlite::Row<'_>) -> rusqlite::Result<Block> {
    let content: String = row.get(6)?;
    Ok(Block {
        id: row.get(0)?,
        page_id: row.get(1)?,
        page_name: row.get(2)?,
        page_journal_day: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        content,
    })
}

pub(crate) fn fts_insert(
    tx: &Transaction<'_>,
    block_id: i64,
    content: &str,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO blocks_fts(rowid, content) VALUES (?1, ?2)",
        params![block_id, content],
    )?;
    Ok(())
}

pub(crate) fn fts_delete(
    tx: &Transaction<'_>,
    block_id: i64,
    old_content: &str,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO blocks_fts(blocks_fts, rowid, content) VALUES ('delete', ?1, ?2)",
        params![block_id, old_content],
    )?;
    Ok(())
}

pub(crate) fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub(crate) fn infer_journal_day(name: &str) -> Option<i32> {
    parse_journal_day_name(name)
}

fn compute_insert_sort_order(
    tx: &Transaction<'_>,
    page_id: i64,
    after_block_id: Option<i64>,
) -> rusqlite::Result<f64> {
    if let Some(after_id) = after_block_id {
        if let Some(order) = try_midpoint_after(tx, page_id, after_id)? {
            return Ok(order);
        }
        rebalance_page_sort_order(tx, page_id)?;
        if let Some(order) = try_midpoint_after(tx, page_id, after_id)? {
            return Ok(order);
        }
    }
    let max_order: Option<f64> = tx.query_row(
        "SELECT MAX(sort_order) FROM blocks WHERE page_id = ?1",
        params![page_id],
        |r| r.get::<_, Option<f64>>(0),
    )?;
    Ok(max_order.unwrap_or(0.0) + 1000.0)
}

fn try_midpoint_after(
    tx: &Transaction<'_>,
    page_id: i64,
    after_id: i64,
) -> rusqlite::Result<Option<f64>> {
    let Some(prev_order) = tx
        .query_row(
            "SELECT sort_order FROM blocks WHERE id = ?1 AND page_id = ?2",
            params![after_id, page_id],
            |r| r.get::<_, f64>(0),
        )
        .optional()?
    else {
        return Ok(None);
    };

    let has_tie = tx
        .query_row(
            "SELECT 1 FROM blocks WHERE page_id = ?1 AND sort_order = ?2 AND id != ?3 LIMIT 1",
            params![page_id, prev_order, after_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if has_tie {
        return Ok(None);
    }

    let next_order: Option<f64> = tx
        .query_row(
            "SELECT sort_order FROM blocks
             WHERE page_id = ?1 AND sort_order > ?2
             ORDER BY sort_order ASC LIMIT 1",
            params![page_id, prev_order],
            |r| r.get::<_, f64>(0),
        )
        .optional()?;

    match next_order {
        Some(next) => {
            let mid = (prev_order + next) * 0.5;
            if mid > prev_order && mid < next {
                Ok(Some(mid))
            } else {
                Ok(None)
            }
        }
        None => Ok(Some(prev_order + 1000.0)),
    }
}

fn rebalance_page_sort_order(tx: &Transaction<'_>, page_id: i64) -> rusqlite::Result<()> {
    let mut stmt = tx.prepare(
        "SELECT id FROM blocks
         WHERE page_id = ?1
         ORDER BY sort_order ASC, created_at ASC, id ASC",
    )?;
    let ids: Vec<i64> = stmt
        .query_map(params![page_id], |r| r.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    for (idx, id) in ids.into_iter().enumerate() {
        let new_order = ((idx + 1) as f64) * 1000.0;
        tx.execute(
            "UPDATE blocks SET sort_order = ?1 WHERE id = ?2",
            params![new_order, id],
        )?;
    }
    Ok(())
}
