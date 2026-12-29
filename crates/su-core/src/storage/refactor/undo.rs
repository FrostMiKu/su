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
        // Leave user-added aliases untouched; only undo alias changes made by the refactor itself.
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
        }

        // Remove only aliases that this refactor itself added.
        for (page_id, alias) in &snapshot.added_aliases {
            tx.execute(
                "DELETE FROM page_aliases WHERE page_id = ?1 AND alias = ?2",
                params![page_id, alias],
            )?;
        }

        // Restore page rows while preserving post-refactor pin and explicit metadata.
        for page in &snapshot.pages {
            if external_conflict_ids.contains_key(&page.id) {
                continue;
            }

            let existing_meta: Option<(bool, bool)> = tx
                .query_row(
                    "SELECT pinned, is_explicit FROM pages WHERE id = ?1",
                    params![page.id],
                    |r| Ok((r.get::<_, i64>(0)? != 0, r.get::<_, i64>(1)? != 0)),
                )
                .optional()?;

            if let Some((cur_pinned, cur_explicit)) = existing_meta {
                let restored_pinned = if page
                    .post_pinned
                    .is_some_and(|post_p| post_p != page.pinned && cur_pinned == post_p)
                {
                    page.pinned
                } else {
                    cur_pinned
                };
                let restored_explicit = if restored_pinned {
                    true
                } else if page
                    .post_is_explicit
                    .is_some_and(|post_e| post_e != page.is_explicit && cur_explicit == post_e)
                {
                    page.is_explicit
                } else {
                    cur_explicit
                };
                tx.execute(
                    "UPDATE pages
                     SET name = ?1, journal_day = ?2, is_explicit = ?3, pinned = ?4, created_at = ?5
                     WHERE id = ?6",
                    params![
                        &page.name,
                        page.journal_day,
                        restored_explicit as i64,
                        restored_pinned as i64,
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

        // Move back aliases that were migrated from a merged source page into a destination page.
        for moved in &snapshot.moved_aliases {
            if external_conflict_ids.contains_key(&moved.from_page_id) {
                continue;
            }
            tx.execute(
                "UPDATE page_aliases SET page_id = ?1 WHERE alias = ?2 AND page_id = ?3",
                params![moved.from_page_id, &moved.alias, moved.to_page_id],
            )?;
        }

        // Restore original aliases of restored pages without deleting aliases added afterwards.
        for page in &snapshot.pages {
            if external_conflict_ids.contains_key(&page.id) {
                continue;
            }
            for alias in &page.aliases {
                if alias != &page.name {
                    tx.execute(
                        "INSERT OR IGNORE INTO page_aliases (alias, page_id) VALUES (?1, ?2)",
                        params![alias, page.id],
                    )?;
                }
            }
            let remaining_aliases: i64 = tx.query_row(
                "SELECT COUNT(*) FROM page_aliases WHERE page_id = ?1",
                params![page.id],
                |r| r.get(0),
            )?;
            if remaining_aliases > 0 {
                tx.execute(
                    "UPDATE pages SET is_explicit = 1 WHERE id = ?1",
                    params![page.id],
                )?;
            }
        }

        // Restore only content/page ownership that this refactor itself changed and that still
        // matches the post-refactor state.
        let mut synced_block_ids: HashSet<i64> = HashSet::new();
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

            let refactor_moved_block = blk_snap.old_page_id != blk_snap.post_page_id;
            let target_page_id = if refactor_moved_block && cur_page_id == blk_snap.post_page_id {
                resolve_restore_page_id(
                    &tx,
                    blk_snap.old_page_id,
                    cur_page_id,
                    &external_conflict_ids,
                )?
            } else {
                cur_page_id
            };

            if cur_content == blk_snap.post_content {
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
                if target_page_id != cur_page_id {
                    tx.execute(
                        "UPDATE blocks SET page_id = ?1 WHERE id = ?2",
                        params![target_page_id, blk_snap.id],
                    )?;
                }
                sync_block_links(&tx, blk_snap.id, &cur_content, now)?;
            }
            synced_block_ids.insert(blk_snap.id);
        }

        // Re-index any blocks created or edited after the refactor that still link to a restored
        // page (e.g. a newly written `[[乙]]` indexed to 甲's id while 甲 was named 乙).
        let mut reindex_page_ids: HashSet<i64> = snapshot.touched_page_ids.iter().copied().collect();
        reindex_page_ids.extend(snapshot.pages.iter().map(|p| p.id));
        reindex_page_ids.extend(external_conflict_ids.values().copied());
        if !reindex_page_ids.is_empty() {
            let ids_vec: Vec<i64> = reindex_page_ids.into_iter().collect();
            let placeholders = vec!["?"; ids_vec.len()].join(", ");
            let sql = format!(
                "SELECT DISTINCT b.id, b.content
                 FROM blocks b
                 INNER JOIN block_links l ON l.block_id = b.id
                 WHERE l.target_page_id IN ({placeholders})"
            );
            let blocks_to_reindex: Vec<(i64, String)> = {
                let mut stmt = tx.prepare(&sql)?;
                let rows = stmt.query_map(rusqlite::params_from_iter(ids_vec.iter()), |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?;
                rows.collect::<Result<Vec<_>, _>>()?
            };
            for (block_id, content) in blocks_to_reindex {
                if synced_block_ids.insert(block_id) {
                    sync_block_links(&tx, block_id, &content, now)?;
                }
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
