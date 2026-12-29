use rusqlite::{OptionalExtension, TransactionBehavior, params};

use crate::model::now_millis;
use crate::refactor::RefactorError;
use crate::storage::links::sync_block_links;
use crate::storage::refactor::RefactorSnapshot;
use crate::storage::{SuStorage, fts_delete, fts_insert};

impl SuStorage {
    /// Transactionally roll back a global refactor snapshot from `refactor_log`.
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

        for (idx, page) in snapshot.pages.iter().enumerate() {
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
            tx.execute(
                "DELETE FROM pages WHERE name = ?1 AND id != ?2",
                params![&page.name, page.id],
            )?;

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
            for alias in &page.aliases {
                tx.execute(
                    "INSERT OR REPLACE INTO page_aliases (alias, page_id) VALUES (?1, ?2)",
                    params![alias, page.id],
                )?;
            }
        }

        for blk_snap in &snapshot.blocks {
            let current_content: Option<String> = tx
                .query_row(
                    "SELECT content FROM blocks WHERE id = ?1",
                    params![blk_snap.id],
                    |r| r.get(0),
                )
                .optional()?;

            if let Some(cur) = current_content {
                tx.execute(
                    "UPDATE blocks SET page_id = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
                    params![
                        blk_snap.old_page_id,
                        &blk_snap.old_content,
                        blk_snap.old_updated_at,
                        blk_snap.id
                    ],
                )?;
                fts_delete(&tx, blk_snap.id, &cur)?;
                fts_insert(&tx, blk_snap.id, &blk_snap.old_content)?;
                sync_block_links(&tx, blk_snap.id, &blk_snap.old_content, now)?;
            }
        }

        tx.execute("DELETE FROM refactor_log WHERE id = ?1", params![id])?;
        tx.commit()?;

        Ok(summary)
    }
}
