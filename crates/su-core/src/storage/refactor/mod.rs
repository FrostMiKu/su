mod execute;
mod preview;
mod undo;

use std::collections::HashMap;

use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::model::Block;
use crate::refactor::{RefactorError, compute_rename_patches};
use crate::storage::{SuStorage, escape_like, infer_journal_day, row_to_block};

const MAX_REFACTOR_LOG_KEEP: i64 = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct BlockSnapshot {
    pub id: i64,
    pub old_page_id: i64,
    pub old_content: String,
    pub old_updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct PageSnapshot {
    pub id: i64,
    pub name: String,
    pub journal_day: Option<i32>,
    pub is_explicit: bool,
    pub pinned: bool,
    pub created_at: i64,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct RefactorSnapshot {
    pub blocks: Vec<BlockSnapshot>,
    pub pages: Vec<PageSnapshot>,
    pub touched_page_ids: Vec<i64>,
}

pub(super) type RenamePlan = (
    HashMap<String, String>,
    HashMap<String, String>,
    Vec<i64>,
    Vec<String>,
);

impl SuStorage {
    pub(super) fn fetch_page_snapshot_conn(
        &self,
        page_id: i64,
    ) -> Result<PageSnapshot, RefactorError> {
        let row = self
            .conn
            .query_row(
                "SELECT id, name, journal_day, is_explicit, pinned, created_at
                 FROM pages WHERE id = ?1",
                params![page_id],
                |r| {
                    Ok(PageSnapshot {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        journal_day: r.get(2)?,
                        is_explicit: r.get::<_, i64>(3)? != 0,
                        pinned: r.get::<_, i64>(4)? != 0,
                        created_at: r.get(5)?,
                        aliases: Vec::new(),
                    })
                },
            )
            .optional()?
            .ok_or(RefactorError::PageNotFound(page_id))?;

        let mut stmt = self
            .conn
            .prepare("SELECT alias FROM page_aliases WHERE page_id = ?1 ORDER BY alias ASC")?;
        let aliases = stmt
            .query_map(params![page_id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(PageSnapshot { aliases, ..row })
    }

    pub(super) fn build_rename_plan(
        &self,
        root: &PageSnapshot,
        new_name: &str,
        cascade_children: bool,
    ) -> Result<RenamePlan, RefactorError> {
        let mut rename_map = HashMap::new();
        let mut alias_map = HashMap::new();
        let mut affected_ids = vec![root.id];
        let mut affected_children = Vec::new();

        rename_map.insert(root.name.clone(), new_name.to_string());
        for a in &root.aliases {
            alias_map.insert(a.clone(), root.name.clone());
        }

        if cascade_children {
            let prefix = format!("{}/", root.name);
            let like_pattern = format!("{}/%", escape_like(&root.name));
            let mut stmt = self
                .conn
                .prepare("SELECT id, name FROM pages WHERE name LIKE ?1 ESCAPE '\\'")?;
            let children: Vec<(i64, String)> = stmt
                .query_map(params![like_pattern], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;

            for (cid, cname) in children {
                if let Some(suffix) = cname.strip_prefix(&prefix) {
                    let new_child_name = format!("{new_name}/{suffix}");
                    rename_map.insert(cname.clone(), new_child_name);
                    affected_ids.push(cid);
                    affected_children.push(cname.clone());

                    let child_snap = self.fetch_page_snapshot_conn(cid)?;
                    for a in child_snap.aliases {
                        alias_map.insert(a, cname.clone());
                    }
                }
            }
        }

        Ok((rename_map, alias_map, affected_ids, affected_children))
    }

    pub(super) fn fetch_blocks_referencing_page_ids(
        &self,
        page_ids: &[i64],
    ) -> Result<Vec<Block>, RefactorError> {
        if page_ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; page_ids.len()].join(", ");
        let sql = format!(
            "SELECT DISTINCT b.id, b.page_id, p.name, p.journal_day, b.created_at, b.updated_at, b.content
             FROM blocks b
             INNER JOIN pages p ON p.id = b.page_id
             INNER JOIN block_links l ON l.block_id = b.id
             WHERE l.target_page_id IN ({placeholders})
             ORDER BY b.id ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(page_ids.iter()), row_to_block)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub(super) fn count_rename_impact(
        &self,
        page_ids: &[i64],
        rename_map: &HashMap<String, String>,
        alias_map: &HashMap<String, String>,
    ) -> Result<(usize, usize), RefactorError> {
        let blocks = self.fetch_blocks_referencing_page_ids(page_ids)?;
        let mut affected_blocks = 0usize;
        let mut affected_occurrences = 0usize;
        for b in &blocks {
            let patches = compute_rename_patches(&b.content, rename_map, alias_map);
            if !patches.is_empty() {
                affected_blocks += 1;
                affected_occurrences += patches.len();
            }
        }
        Ok((affected_blocks, affected_occurrences))
    }
}

pub(super) fn merge_page_rows(
    tx: &Transaction<'_>,
    src: &PageSnapshot,
    dst_id: i64,
    keep_old_as_alias: bool,
) -> rusqlite::Result<()> {
    let (dst_name, dst_pinned, dst_explicit): (String, i64, i64) = tx.query_row(
        "SELECT name, pinned, is_explicit FROM pages WHERE id = ?1",
        params![dst_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;

    let merged_pinned = (dst_pinned != 0 || src.pinned) as i64;
    let merged_explicit = (dst_explicit != 0 || src.is_explicit || keep_old_as_alias) as i64;

    tx.execute(
        "UPDATE pages SET pinned = ?1, is_explicit = ?2 WHERE id = ?3",
        params![merged_pinned, merged_explicit, dst_id],
    )?;

    // Migrate all own blocks from source page into destination page
    tx.execute(
        "UPDATE blocks SET page_id = ?1 WHERE page_id = ?2",
        params![dst_id, src.id],
    )?;

    tx.execute(
        "UPDATE OR IGNORE page_aliases SET page_id = ?1 WHERE page_id = ?2",
        params![dst_id, src.id],
    )?;

    tx.execute("DELETE FROM pages WHERE id = ?1", params![src.id])?;

    if keep_old_as_alias && src.name != dst_name {
        tx.execute(
            "INSERT OR IGNORE INTO page_aliases (alias, page_id) VALUES (?1, ?2)",
            params![&src.name, dst_id],
        )?;
    }

    Ok(())
}

pub(super) fn update_page_name(
    tx: &Transaction<'_>,
    page_id: i64,
    new_name: &str,
) -> rusqlite::Result<()> {
    let journal_day = infer_journal_day(new_name);
    tx.execute(
        "UPDATE pages SET name = ?1, journal_day = ?2 WHERE id = ?3",
        params![new_name, journal_day, page_id],
    )?;
    Ok(())
}

pub(super) fn insert_refactor_log(
    tx: &Transaction<'_>,
    created_at: i64,
    summary: &str,
    snapshot_json: &str,
) -> rusqlite::Result<i64> {
    tx.execute(
        "INSERT INTO refactor_log (created_at, summary, snapshot_json) VALUES (?1, ?2, ?3)",
        params![created_at, summary, snapshot_json],
    )?;
    let log_id = tx.last_insert_rowid();

    tx.execute(
        "DELETE FROM refactor_log
         WHERE id NOT IN (
             SELECT id FROM refactor_log ORDER BY id DESC LIMIT ?1
         )",
        params![MAX_REFACTOR_LOG_KEEP],
    )?;

    Ok(log_id)
}
