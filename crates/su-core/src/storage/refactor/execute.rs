use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

use crate::model::{Block, DeleteMode, RefactorAction, RefactorResult, now_millis};
use crate::refactor::{
    RefactorError, apply_patches, compute_delete_patches, compute_rename_patches,
};
use crate::storage::links::sync_block_links;
use crate::storage::refactor::{
    BlockSnapshot, RefactorSnapshot, insert_refactor_log, merge_page_rows, update_page_name,
};
use crate::storage::{SuStorage, fts_delete, fts_insert};

impl SuStorage {
    /// Execute a global refactor inside a single `BEGIN IMMEDIATE` transaction,
    /// recording a full undo snapshot in `refactor_log` (rolling keep 10).
    pub fn execute_refactor(
        &mut self,
        action: &RefactorAction,
    ) -> Result<RefactorResult, RefactorError> {
        let now = now_millis();
        match action {
            RefactorAction::Rename {
                page_id,
                new_name,
                cascade_children,
                keep_old_as_alias,
            } => self.execute_rename(
                *page_id,
                new_name,
                *cascade_children,
                *keep_old_as_alias,
                now,
            ),
            RefactorAction::Merge {
                source_page_id,
                target_page_id,
                keep_old_as_alias,
            } => self.execute_merge(*source_page_id, *target_page_id, *keep_old_as_alias, now),
            RefactorAction::DeleteLinks { page_id, mode } => {
                self.execute_delete_links(*page_id, *mode, now)
            }
        }
    }

    fn execute_rename(
        &mut self,
        page_id: i64,
        raw_new_name: &str,
        cascade_children: bool,
        keep_old_as_alias: bool,
        now: i64,
    ) -> Result<RefactorResult, RefactorError> {
        let new_name = raw_new_name.trim().to_string();
        if new_name.is_empty() {
            return Err(RefactorError::EmptyName);
        }

        // If target page already exists, seamlessly route into Merge.
        let collision_id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM pages WHERE name = ?1 AND id != ?2",
                params![&new_name, page_id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(target_id) = collision_id {
            return self.execute_merge(page_id, target_id, keep_old_as_alias, now);
        }

        let root_page = self.fetch_page_snapshot_conn(page_id)?;
        let (rename_map, alias_map, affected_page_ids, _) =
            self.build_rename_plan(&root_page, &new_name, cascade_children)?;

        let candidate_blocks = self.fetch_blocks_referencing_page_ids(&affected_page_ids)?;

        let mut page_snapshots = Vec::new();
        for pid in &affected_page_ids {
            page_snapshots.push(self.fetch_page_snapshot_conn(*pid)?);
        }

        // Detect cascaded children colliding with pre-existing pages
        let mut merged_into_existing: HashMap<i64, i64> = HashMap::new();
        let mut extra_snapshots = Vec::new();
        let mut own_blocks_to_snapshot = Vec::new();
        for snap in &page_snapshots {
            if let Some(target_name) = rename_map.get(&snap.name) {
                if let Some(existing_id) = self
                    .conn
                    .query_row(
                        "SELECT id FROM pages WHERE name = ?1 AND id != ?2",
                        params![target_name, snap.id],
                        |row| row.get::<_, i64>(0),
                    )
                    .optional()?
                {
                    merged_into_existing.insert(snap.id, existing_id);
                    if !affected_page_ids.contains(&existing_id) {
                        extra_snapshots.push(self.fetch_page_snapshot_conn(existing_id)?);
                    }
                    own_blocks_to_snapshot.extend(self.load_blocks_for_page_id(snap.id)?);
                }
            }
        }
        page_snapshots.extend(extra_snapshots);

        let (mut block_snapshots, patched_blocks, total_occurrences) =
            collect_rename_patches(candidate_blocks, &rename_map, &alias_map)?;
        append_own_block_snapshots(&mut block_snapshots, own_blocks_to_snapshot);

        let summary = format!(
            "重命名 {} → {}（{} 处）",
            root_page.name, new_name, total_occurrences
        );

        let snapshot = RefactorSnapshot {
            blocks: block_snapshots,
            pages: page_snapshots.clone(),
            touched_page_ids: page_snapshots.iter().map(|p| p.id).collect(),
        };
        let snapshot_json = serde_json::to_string(&snapshot)?;

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let log_id = insert_refactor_log(&tx, now, &summary, &snapshot_json)?;

        for snap in &page_snapshots {
            let Some(target_name) = rename_map.get(&snap.name) else {
                continue;
            };
            if let Some(&target_id) = merged_into_existing.get(&snap.id) {
                merge_page_rows(&tx, snap, target_id, keep_old_as_alias)?;
            } else {
                update_page_name(&tx, snap.id, target_name)?;
                if keep_old_as_alias && snap.name != *target_name {
                    tx.execute(
                        "INSERT OR IGNORE INTO page_aliases (alias, page_id) VALUES (?1, ?2)",
                        params![&snap.name, snap.id],
                    )?;
                    tx.execute(
                        "UPDATE pages SET is_explicit = 1 WHERE id = ?1",
                        params![snap.id],
                    )?;
                }
            }
        }

        commit_patched_blocks(&tx, &patched_blocks, now)?;
        tx.commit()?;

        Ok(RefactorResult {
            log_id,
            summary,
            affected_blocks: patched_blocks.len(),
            affected_occurrences: total_occurrences,
        })
    }

    fn execute_merge(
        &mut self,
        source_page_id: i64,
        target_page_id: i64,
        keep_old_as_alias: bool,
        now: i64,
    ) -> Result<RefactorResult, RefactorError> {
        if source_page_id == target_page_id {
            return Err(RefactorError::SelfMerge);
        }
        let src = self.fetch_page_snapshot_conn(source_page_id)?;
        let dst = self.fetch_page_snapshot_conn(target_page_id)?;
        let (rename_map, alias_map, affected_page_ids, _) =
            self.build_rename_plan(&src, &dst.name, false)?;

        let candidate_blocks = self.fetch_blocks_referencing_page_ids(&affected_page_ids)?;
        let src_own_blocks = self.load_blocks_for_page_id(src.id)?;
        let (mut block_snapshots, patched_blocks, total_occurrences) =
            collect_rename_patches(candidate_blocks, &rename_map, &alias_map)?;
        append_own_block_snapshots(&mut block_snapshots, src_own_blocks);

        let summary = format!("合并 {} → {}（{} 处）", src.name, dst.name, total_occurrences);
        let snapshot = RefactorSnapshot {
            blocks: block_snapshots,
            pages: vec![src.clone(), dst.clone()],
            touched_page_ids: vec![src.id, dst.id],
        };
        let snapshot_json = serde_json::to_string(&snapshot)?;

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let log_id = insert_refactor_log(&tx, now, &summary, &snapshot_json)?;

        merge_page_rows(&tx, &src, dst.id, keep_old_as_alias)?;
        commit_patched_blocks(&tx, &patched_blocks, now)?;
        tx.commit()?;

        Ok(RefactorResult {
            log_id,
            summary,
            affected_blocks: patched_blocks.len(),
            affected_occurrences: total_occurrences,
        })
    }

    fn execute_delete_links(
        &mut self,
        page_id: i64,
        mode: DeleteMode,
        now: i64,
    ) -> Result<RefactorResult, RefactorError> {
        let page = self.fetch_page_snapshot_conn(page_id)?;
        let mut targets = HashSet::new();
        targets.insert(page.name.clone());
        for a in &page.aliases {
            targets.insert(a.clone());
        }

        let candidate_blocks = self.fetch_blocks_referencing_page_ids(&[page_id])?;
        let mut block_snapshots = Vec::new();
        let mut patched_blocks: Vec<(Block, String)> = Vec::new();
        let mut total_occurrences = 0usize;

        for blk in candidate_blocks {
            let patches = compute_delete_patches(&blk.content, &targets, mode);
            if !patches.is_empty() {
                total_occurrences += patches.len();
                let new_content = apply_patches(&blk.content, patches)?;
                block_snapshots.push(BlockSnapshot {
                    id: blk.id,
                    old_page_id: blk.page_id,
                    old_content: blk.content.clone(),
                    old_updated_at: blk.updated_at,
                });
                patched_blocks.push((blk, new_content));
            }
        }

        let summary = format!("移除链接 {}（{} 处）", page.name, total_occurrences);
        let snapshot = RefactorSnapshot {
            blocks: block_snapshots,
            pages: vec![page.clone()],
            touched_page_ids: vec![page.id],
        };
        let snapshot_json = serde_json::to_string(&snapshot)?;

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let log_id = insert_refactor_log(&tx, now, &summary, &snapshot_json)?;
        commit_patched_blocks(&tx, &patched_blocks, now)?;
        tx.commit()?;

        Ok(RefactorResult {
            log_id,
            summary,
            affected_blocks: patched_blocks.len(),
            affected_occurrences: total_occurrences,
        })
    }
}

fn collect_rename_patches(
    candidate_blocks: Vec<Block>,
    rename_map: &HashMap<String, String>,
    alias_map: &HashMap<String, String>,
) -> Result<(Vec<BlockSnapshot>, Vec<(Block, String)>, usize), RefactorError> {
    let mut block_snapshots = Vec::new();
    let mut patched_blocks = Vec::new();
    let mut total_occurrences = 0usize;

    for blk in candidate_blocks {
        let patches = compute_rename_patches(&blk.content, rename_map, alias_map);
        if !patches.is_empty() {
            total_occurrences += patches.len();
            let new_content = apply_patches(&blk.content, patches)?;
            block_snapshots.push(BlockSnapshot {
                id: blk.id,
                old_page_id: blk.page_id,
                old_content: blk.content.clone(),
                old_updated_at: blk.updated_at,
            });
            patched_blocks.push((blk, new_content));
        }
    }

    Ok((block_snapshots, patched_blocks, total_occurrences))
}

fn append_own_block_snapshots(snapshots: &mut Vec<BlockSnapshot>, own_blocks: Vec<Block>) {
    let existing_ids: HashSet<i64> = snapshots.iter().map(|s| s.id).collect();
    for blk in own_blocks {
        if !existing_ids.contains(&blk.id) {
            snapshots.push(BlockSnapshot {
                id: blk.id,
                old_page_id: blk.page_id,
                old_content: blk.content,
                old_updated_at: blk.updated_at,
            });
        }
    }
}

fn commit_patched_blocks(
    tx: &Transaction<'_>,
    patched_blocks: &[(Block, String)],
    now: i64,
) -> rusqlite::Result<()> {
    for (blk, new_content) in patched_blocks {
        tx.execute(
            "UPDATE blocks SET content = ?1, updated_at = ?2 WHERE id = ?3",
            params![new_content, now, blk.id],
        )?;
        fts_delete(tx, blk.id, &blk.content)?;
        fts_insert(tx, blk.id, new_content)?;
        sync_block_links(tx, blk.id, new_content, now)?;
    }
    Ok(())
}
