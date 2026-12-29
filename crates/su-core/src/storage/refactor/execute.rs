use std::collections::{HashMap, HashSet};

use rusqlite::{Transaction, TransactionBehavior, params};

use crate::model::{Block, RefactorAction, RefactorResult, now_millis};
use crate::refactor::RefactorError;
use crate::storage::links::sync_block_links;
use crate::storage::refactor::{
    BlockSnapshot, DeleteLinksPlan, MergeTargetPlan, MovedAlias, PlanImpact, RefactorPlan,
    RefactorSnapshot, RenameTargetPlan, insert_refactor_log, merge_page_rows, update_page_name,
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

        // Detect cascaded children colliding with pre-existing pages (by name or alias)
        let mut merged_into_existing: HashMap<i64, i64> = HashMap::new();
        let mut extra_snapshots = Vec::new();
        let mut own_blocks_to_snapshot: Vec<(i64, Vec<Block>)> = Vec::new();
        for snap in &page_snapshots {
            if let Some(target_name) = plan.rename_map.get(&snap.name)
                && let Some((existing_id, _)) =
                    self.find_name_or_alias_collision(target_name, snap.id)?
            {
                merged_into_existing.insert(snap.id, existing_id);
                if !plan.affected_page_ids.contains(&existing_id) {
                    extra_snapshots.push(self.fetch_page_snapshot_conn(existing_id)?);
                }
                own_blocks_to_snapshot
                    .push((existing_id, self.load_blocks_for_page_id(snap.id)?));
            }
        }
        page_snapshots.extend(extra_snapshots);

        let PlanImpact {
            mut block_snapshots,
            patched_blocks,
            affected_occurrences,
        } = impact;
        for (src_id, dst_id) in &merged_into_existing {
            for b in &mut block_snapshots {
                if b.old_page_id == *src_id {
                    b.post_page_id = *dst_id;
                }
            }
        }
        for (dst_id, own_blocks) in own_blocks_to_snapshot {
            append_own_block_snapshots(&mut block_snapshots, own_blocks, dst_id);
        }

        let mut added_aliases: Vec<(i64, String)> = Vec::new();
        let mut moved_aliases: Vec<MovedAlias> = Vec::new();
        let dst_meta: HashMap<i64, (String, bool, bool, HashSet<String>)> = page_snapshots
            .iter()
            .map(|p| {
                (
                    p.id,
                    (
                        p.name.clone(),
                        p.pinned,
                        p.is_explicit,
                        p.aliases.iter().cloned().collect(),
                    ),
                )
            })
            .collect();
        let mut dst_post_flags: HashMap<i64, (bool, bool)> = HashMap::new();

        for snap in &mut page_snapshots {
            let Some(target_name) = plan.rename_map.get(&snap.name).cloned() else {
                continue;
            };
            if let Some(&target_id) = merged_into_existing.get(&snap.id) {
                if let Some((dst_name, dst_pinned, dst_explicit, dst_aliases)) =
                    dst_meta.get(&target_id)
                {
                    let entry = dst_post_flags
                        .entry(target_id)
                        .or_insert((*dst_pinned, *dst_explicit));
                    entry.0 = entry.0 || snap.pinned;
                    entry.1 = entry.1 || snap.is_explicit || plan.keep_old_as_alias;
                    for alias in &snap.aliases {
                        if !dst_aliases.contains(alias) && alias != dst_name {
                            moved_aliases.push(MovedAlias {
                                from_page_id: snap.id,
                                to_page_id: target_id,
                                alias: alias.clone(),
                            });
                        }
                    }
                    if plan.keep_old_as_alias
                        && snap.name != *dst_name
                        && !dst_aliases.contains(&snap.name)
                    {
                        added_aliases.push((target_id, snap.name.clone()));
                    }
                }
            } else {
                snap.post_name = Some(target_name.clone());
                snap.post_pinned = Some(snap.pinned);
                let became_explicit =
                    snap.is_explicit || (plan.keep_old_as_alias && snap.name != target_name);
                snap.post_is_explicit = Some(became_explicit);
                if plan.keep_old_as_alias
                    && snap.name != target_name
                    && !snap.aliases.contains(&snap.name)
                {
                    added_aliases.push((snap.id, snap.name.clone()));
                }
            }
        }
        for snap in &mut page_snapshots {
            if let Some(&(post_pinned, post_explicit)) = dst_post_flags.get(&snap.id) {
                snap.post_name = Some(snap.name.clone());
                snap.post_pinned = Some(post_pinned);
                snap.post_is_explicit = Some(post_explicit);
            }
        }

        let summary = format!(
            "重命名 {} → {}（{} 处）",
            plan.root.name, plan.new_name, affected_occurrences
        );

        let snapshot = RefactorSnapshot {
            blocks: block_snapshots,
            pages: page_snapshots.clone(),
            touched_page_ids: page_snapshots.iter().map(|p| p.id).collect(),
            created_page_ids: Vec::new(),
            added_aliases,
            moved_aliases,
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
                tx.execute(
                    "DELETE FROM page_aliases WHERE page_id = ?1 AND alias = ?2",
                    params![snap.id, target_name],
                )?;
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
            renamed_from: Some(plan.root.name),
            renamed_to: Some(plan.new_name),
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
        for b in &mut block_snapshots {
            if b.old_page_id == plan.src.id {
                b.post_page_id = plan.dst.id;
            }
        }
        append_own_block_snapshots(&mut block_snapshots, src_own_blocks, plan.dst.id);

        let dst_aliases: HashSet<&str> = plan.dst.aliases.iter().map(String::as_str).collect();
        let mut added_aliases = Vec::new();
        let mut moved_aliases = Vec::new();
        for alias in &plan.src.aliases {
            if !dst_aliases.contains(alias.as_str()) && alias != &plan.dst.name {
                moved_aliases.push(MovedAlias {
                    from_page_id: plan.src.id,
                    to_page_id: plan.dst.id,
                    alias: alias.clone(),
                });
            }
        }
        if plan.keep_old_as_alias
            && plan.src.name != plan.dst.name
            && !dst_aliases.contains(plan.src.name.as_str())
        {
            added_aliases.push((plan.dst.id, plan.src.name.clone()));
        }

        let mut dst_snap = plan.dst.clone();
        dst_snap.post_name = Some(plan.dst.name.clone());
        dst_snap.post_pinned = Some(plan.dst.pinned || plan.src.pinned);
        dst_snap.post_is_explicit =
            Some(plan.dst.is_explicit || plan.src.is_explicit || plan.keep_old_as_alias);

        let summary = format!(
            "合并 {} → {}（{} 处）",
            plan.src.name, plan.dst.name, affected_occurrences
        );
        let snapshot = RefactorSnapshot {
            blocks: block_snapshots,
            pages: vec![plan.src.clone(), dst_snap],
            touched_page_ids: vec![plan.src.id, plan.dst.id],
            created_page_ids: Vec::new(),
            added_aliases,
            moved_aliases,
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
            renamed_from: Some(plan.src.name),
            renamed_to: Some(plan.dst.name),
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

        let mut page_snap = plan.page.clone();
        page_snap.post_name = Some(plan.page.name.clone());
        page_snap.post_pinned = Some(plan.page.pinned);
        page_snap.post_is_explicit = Some(plan.page.is_explicit);

        let summary = format!("移除链接 {}（{} 处）", plan.page.name, affected_occurrences);
        let snapshot = RefactorSnapshot {
            blocks: block_snapshots,
            pages: vec![page_snap],
            touched_page_ids: vec![plan.page.id],
            created_page_ids: Vec::new(),
            added_aliases: Vec::new(),
            moved_aliases: Vec::new(),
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
            renamed_from: None,
            renamed_to: None,
        })
    }
}

fn append_own_block_snapshots(
    snapshots: &mut Vec<BlockSnapshot>,
    own_blocks: Vec<Block>,
    post_page_id: i64,
) {
    let existing_ids: HashSet<i64> = snapshots.iter().map(|s| s.id).collect();
    for blk in own_blocks {
        if !existing_ids.contains(&blk.id) {
            snapshots.push(BlockSnapshot {
                id: blk.id,
                old_page_id: blk.page_id,
                post_page_id,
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
