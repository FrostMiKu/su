use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

use crate::model::now_millis;
use crate::refactor::RefactorError;
use crate::storage::links::sync_block_links;
use crate::storage::refactor::RefactorSnapshot;
use crate::storage::{SuStorage, fts_delete, fts_insert};

impl SuStorage {
    /// Transactionally roll back a batch reference refactor snapshot from `refactor_log`,
    /// preserving any blocks edited or pages created after the refactor.
    pub fn undo_refactor(&mut self, log_id: Option<i64>) -> Result<String, RefactorError> {
        let now = now_millis();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let row: Option<(i64, String, String)> = match log_id {
            Some(id) => tx
                .query_row(
                    "SELECT id, summary, snapshot_json FROM refactor_log WHERE id = ?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?,
            None => tx
                .query_row(
                    "SELECT id, summary, snapshot_json FROM refactor_log ORDER BY id DESC LIMIT 1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?,
        };

        let Some((id, summary, snapshot_json)) = row else {
            return Err(RefactorError::NothingToUndo);
        };

        let snapshot: RefactorSnapshot = serde_json::from_str(&snapshot_json)?;
        let snapshot_page_ids: HashSet<i64> = snapshot.pages.iter().map(|p| p.id).collect();

        // Detect pages created outside this refactor that already hold a snapshotted page's name.
        // Preserve those user-created pages intact instead of deleting them.
        let mut external_conflict_ids: HashMap<i64, i64> = HashMap::new();
        for page in &snapshot.pages {
            let existing_id: Option<i64> = tx
                .query_row(
                    "SELECT id FROM pages WHERE name = ?1",
                    params![&page.name],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(other_id) = existing_id
                && !snapshot_page_ids.contains(&other_id)
            {
                external_conflict_ids.insert(page.id, other_id);
            }
        }
        // Propagate skips when a skipped snapshot page currently holds another snapshot page's
        // target name so restoring remaining pages never collides with UNIQUE(pages.name).
        loop {
            let mut added = false;
            for page in &snapshot.pages {
                if external_conflict_ids.contains_key(&page.id) {
                    continue;
                }
                let holder_id: Option<i64> = tx
                    .query_row(
                        "SELECT id FROM pages WHERE name = ?1",
                        params![&page.name],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(holder) = holder_id
                    && external_conflict_ids.contains_key(&holder)
                {
                    external_conflict_ids.insert(page.id, holder);
                    added = true;
                }
            }
            if !added {
                break;
            }
        }

        // Move restorable snapshot pages to temporary names to avoid internal swap/cascade collisions.
        for (idx, page) in snapshot.pages.iter().enumerate() {
            if external_conflict_ids.contains_key(&page.id) {
                tx.execute(
                    "DELETE FROM page_aliases WHERE page_id = ?1 AND alias = ?2",
                    params![page.id, &page.name],
                )?;
                continue;
            }
            let tmp_name = format!("__su_undo_tmp_{}_{}_{}", id, page.id, idx);
            tx.execute(
                "UPDATE pages SET name = ?1 WHERE id = ?2",
                params![tmp_name, page.id],
            )?;
            tx.execute(
                "DELETE FROM page_aliases WHERE page_id = ?1",
                params![page.id],
            )?;
        }

        for page in &snapshot.pages {
            if external_conflict_ids.contains_key(&page.id) {
                continue;
            }

            let exists: bool = tx
                .query_row("SELECT 1 FROM pages WHERE id = ?1", params![page.id], |_| {
                    Ok(())
                })
                .optional()?
                .is_some();

            if exists {
                tx.execute(
                    "UPDATE pages
                     SET name = ?1, journal_day = ?2, is_explicit = ?3, pinned = ?4, created_at = ?5
                     WHERE id = ?6",
                    params![
                        &page.name,
                        page.journal_day,
                        page.is_explicit as i64,
                        page.pinned as i64,
                        page.created_at,
                        page.id
                    ],
                )?;
            } else {
                tx.execute(
                    "INSERT INTO pages (id, name, journal_day, is_explicit, pinned, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        page.id,
                        &page.name,
                        page.journal_day,
                        page.is_explicit as i64,
                        page.pinned as i64,
                        page.created_at
                    ],
                )?;
            }
        }

        for page in &snapshot.pages {
            if external_conflict_ids.contains_key(&page.id) {
                continue;
            }
            for alias in &page.aliases {
                tx.execute(
                    "INSERT OR IGNORE INTO page_aliases (alias, page_id) VALUES (?1, ?2)",
                    params![alias, page.id],
                )?;
            }
        }

        // Restore each snapshotted block only when its content still matches the post-refactor text.
        for blk_snap in &snapshot.blocks {
            let current_row: Option<(i64, String)> = tx
                .query_row(
                    "SELECT page_id, content FROM blocks WHERE id = ?1",
                    params![blk_snap.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;

            let Some((cur_page_id, cur_content)) = current_row else {
                continue;
            };

            if cur_content == blk_snap.post_content {
                let target_page_id = resolve_restore_page_id(
                    &tx,
                    blk_snap.old_page_id,
                    cur_page_id,
                    &external_conflict_ids,
                )?;
                tx.execute(
                    "UPDATE blocks SET page_id = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
                    params![
                        target_page_id,
                        &blk_snap.old_content,
                        blk_snap.old_updated_at,
                        blk_snap.id
                    ],
                )?;
                fts_delete(&tx, blk_snap.id, &cur_content)?;
                fts_insert(&tx, blk_snap.id, &blk_snap.old_content)?;
                sync_block_links(&tx, blk_snap.id, &blk_snap.old_content, now)?;
            } else {
                sync_block_links(&tx, blk_snap.id, &cur_content, now)?;
            }
        }

        // Delete only empty pages created by this refactor itself, strictly by id.
        for &created_id in &snapshot.created_page_ids {
            let own_blocks: i64 = tx.query_row(
                "SELECT COUNT(*) FROM blocks WHERE page_id = ?1",
                params![created_id],
                |r| r.get(0),
            )?;
            let backlinks: i64 = tx.query_row(
                "SELECT COUNT(*) FROM block_links WHERE target_page_id = ?1",
                params![created_id],
                |r| r.get(0),
            )?;
            if own_blocks == 0 && backlinks == 0 {
                tx.execute("DELETE FROM pages WHERE id = ?1", params![created_id])?;
            }
        }

        tx.execute("DELETE FROM refactor_log WHERE id = ?1", params![id])?;
        tx.commit()?;

        Ok(summary)
    }
}

fn resolve_restore_page_id(
    tx: &Transaction<'_>,
    old_page_id: i64,
    fallback_page_id: i64,
    external_conflict_ids: &HashMap<i64, i64>,
) -> rusqlite::Result<i64> {
    let old_exists = tx
        .query_row("SELECT 1 FROM pages WHERE id = ?1", params![old_page_id], |_| {
            Ok(())
        })
        .optional()?
        .is_some();
    if old_exists {
        return Ok(old_page_id);
    }
    if let Some(&conflict_id) = external_conflict_ids.get(&old_page_id) {
        return Ok(conflict_id);
    }
    Ok(fallback_page_id)
}
