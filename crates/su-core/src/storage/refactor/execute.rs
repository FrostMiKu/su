use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

use crate::model::{Block, RefactorAction, RefactorResult, now_millis};
use crate::refactor::RefactorError;
use crate::storage::links::sync_block_links;
use crate::storage::refactor::{
    BlockSnapshot, DeleteLinksPlan, MergeTargetPlan, PlanImpact, RefactorPlan, RefactorSnapshot,
    RenameTargetPlan, insert_refactor_log, merge_page_rows, update_page_name,
};
use crate::storage::{SuStorage, fts_delete, fts_insert};

impl SuStorage {
    /// Execute a batch reference refactor inside a single `BEGIN IMMEDIATE` transaction,
    /// recording an undo snapshot in `refactor_log` (rolling keep 10).
    pub fn execute_refactor(
        &mut self,
        action: &RefactorAction,
    ) -> Result<RefactorResult, RefactorError> {
        let now = now_millis();
        let plan = self.build_refactor_plan(action)?;
        let impact = self.compute_plan_impact(&plan)?;

        match plan {
            RefactorPlan::Rename(p) => self.apply_rename_plan(p, impact, now),
            RefactorPlan::Merge(p) => self.apply_merge_plan(p, impact, now),
            RefactorPlan::DeleteLinks(p) => self.apply_delete_links_plan(p, impact, now),
        }
    }

    fn apply_rename_plan(
        &mut self,
        plan: RenameTargetPlan,
        impact: PlanImpact,
        now: i64,
    ) -> Result<RefactorResult, RefactorError> {
        let mut page_snapshots = Vec::new();
        for pid in &plan.affected_page_ids {
            page_snapshots.push(self.fetch_page_snapshot_conn(*pid)?);
        }

        // Detect cascaded children colliding with pre-existing pages
        let mut merged_into_existing: HashMap<i64, i64> = HashMap::new();
        let mut extra_snapshots = Vec::new();
        let mut own_blocks_to_snapshot = Vec::new();
        for snap in &page_snapshots {
            if let Some(target_name) = plan.rename_map.get(&snap.name)
                && let Some(existing_id) = self
                    .conn
                    .query_row(
                        "SELECT id FROM pages WHERE name = ?1 AND id != ?2",
                        params![target_name, snap.id],
                        |row| row.get::<_, i64>(0),
                    )
                    .optional()?
            {
                merged_into_existing.insert(snap.id, existing_id);
                if !plan.affected_page_ids.contains(&existing_id) {
                    extra_snapshots.push(self.fetch_page_snapshot_conn(existing_id)?);
                }
                own_blocks_to_snapshot.extend(self.load_blocks_for_page_id(snap.id)?);
            }
        }
        page_snapshots.extend(extra_snapshots);

        let PlanImpact {
            mut block_snapshots,
            patched_blocks,
            affected_occurrences,
        } = impact;
        append_own_block_snapshots(&mut block_snapshots, own_blocks_to_snapshot);

        let summary = format!(
            "重命名 {} → {}（{} 处）",
            plan.root.name, plan.new_name, affected_occurrences
        );

        let snapshot = RefactorSnapshot {
            blocks: block_snapshots,
            pages: page_snapshots.clone(),
            touched_page_ids: page_snapshots.iter().map(|p| p.id).collect(),
            created_page_ids: Vec::new(),
        };
        let snapshot_json = serde_json::to_string(&snapshot)?;

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        let log_id = insert_refactor_log(&tx, now, &summary, &snapshot_json)?;

        for snap in &page_snapshots {
            let Some(target_name) = plan.rename_map.get(&snap.name) else {
                continue;
            };
            if let Some(&target_id) = merged_into_existing.get(&snap.id) {
                merge_page_rows(&tx, snap, target_id, plan.keep_old_as_alias)?;
            } else {
                update_page_name(&tx, snap.id, target_name)?;
                if plan.keep_old_as_alias && snap.name != *target_name {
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
            affected_occurrences,
        })
    }

    fn apply_merge_plan(
        &mut self,
        plan: MergeTargetPlan,
        impact: PlanImpact,
        now: i64,
    ) -> Result<RefactorResult, RefactorError> {
        let src_own_blocks = self.load_blocks_for_page_id(plan.src.id)?;
        let PlanImpact {
            mut block_snapshots,
            patched_blocks,
            affected_occurrences,
        } = impact;
        append_own_block_snapshots(&mut block_snapshots, src_own_blocks);

        let summary = format!(
            "合并 {} → {}（{} 处）",
            plan.src.name, plan.dst.name, affected_occurrences
        );
        let snapshot = RefactorSnapshot {
            blocks: block_snapshots,
            pages: vec![plan.src.clone(), plan.dst.clone()],
            touched_page_ids: vec![plan.src.id, plan.dst.id],
            created_page_ids: Vec::new(),
        };
        let snapshot_json = serde_json::to_string(&snapshot)?;

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let log_id = insert_refactor_log(&tx, now, &summary, &snapshot_json)?;

        merge_page_rows(&tx, &plan.src, plan.dst.id, plan.keep_old_as_alias)?;
        commit_patched_blocks(&tx, &patched_blocks, now)?;
        tx.commit()?;

        Ok(RefactorResult {
            log_id,
            summary,
            affected_blocks: patched_blocks.len(),
            affected_occurrences,
        })
    }

    fn apply_delete_links_plan(
        &mut self,
        plan: DeleteLinksPlan,
        impact: PlanImpact,
        now: i64,
    ) -> Result<RefactorResult, RefactorError> {
        let PlanImpact {
            block_snapshots,
            patched_blocks,
            affected_occurrences,
        } = impact;

        let summary = format!("移除链接 {}（{} 处）", plan.page.name, affected_occurrences);
        let snapshot = RefactorSnapshot {
            blocks: block_snapshots,
            pages: vec![plan.page.clone()],
            touched_page_ids: vec![plan.page.id],
            created_page_ids: Vec::new(),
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
            affected_occurrences,
        })
    }
}

fn append_own_block_snapshots(snapshots: &mut Vec<BlockSnapshot>, own_blocks: Vec<Block>) {
    let existing_ids: HashSet<i64> = snapshots.iter().map(|s| s.id).collect();
    for blk in own_blocks {
        if !existing_ids.contains(&blk.id) {
            snapshots.push(BlockSnapshot {
                id: blk.id,
                old_page_id: blk.page_id,
                old_content: blk.content.clone(),
                old_updated_at: blk.updated_at,
                post_content: blk.content,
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
