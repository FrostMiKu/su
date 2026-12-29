mod execute;
mod preview;
mod undo;

use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::model::{Block, DeleteMode, RefactorAction};
use crate::refactor::{
    RefactorError, apply_patches, compute_delete_patches, compute_rename_patches,
};
use crate::storage::{SuStorage, escape_like, infer_journal_day, row_to_block};

const MAX_REFACTOR_LOG_KEEP: i64 = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct BlockSnapshot {
    pub id: i64,
    pub old_page_id: i64,
    pub post_page_id: i64,
    pub old_content: String,
    pub old_updated_at: i64,
    pub post_content: String,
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
    #[serde(default)]
    pub post_name: Option<String>,
    #[serde(default)]
    pub post_pinned: Option<bool>,
    #[serde(default)]
    pub post_is_explicit: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct MovedAlias {
    pub from_page_id: i64,
    pub to_page_id: i64,
    pub alias: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct RefactorSnapshot {
    pub blocks: Vec<BlockSnapshot>,
    pub pages: Vec<PageSnapshot>,
    pub touched_page_ids: Vec<i64>,
    #[serde(default)]
    pub created_page_ids: Vec<i64>,
    #[serde(default)]
    pub added_aliases: Vec<(i64, String)>,
    #[serde(default)]
    pub moved_aliases: Vec<MovedAlias>,
}

pub(super) type RenameMaps = (
    HashMap<String, String>,
    HashMap<String, String>,
    Vec<i64>,
    Vec<String>,
);

pub(super) struct RenameTargetPlan {
    pub root: PageSnapshot,
    pub new_name: String,
    pub keep_old_as_alias: bool,
    pub rename_map: HashMap<String, String>,
    pub alias_map: HashMap<String, String>,
    pub affected_page_ids: Vec<i64>,
    pub affected_children: Vec<String>,
}

pub(super) struct MergeTargetPlan {
    pub src: PageSnapshot,
    pub dst: PageSnapshot,
    pub keep_old_as_alias: bool,
    pub from_rename_collision: bool,
    pub collision_via_alias: bool,
    pub requested_target_name: Option<String>,
    pub rename_map: HashMap<String, String>,
    pub alias_map: HashMap<String, String>,
    pub affected_page_ids: Vec<i64>,
}

pub(super) struct DeleteLinksPlan {
    pub page: PageSnapshot,
    pub mode: DeleteMode,
    pub targets: HashSet<String>,
}

pub(super) enum RefactorPlan {
    Rename(RenameTargetPlan),
    Merge(MergeTargetPlan),
    DeleteLinks(DeleteLinksPlan),
}

pub(super) struct PlanImpact {
    pub block_snapshots: Vec<BlockSnapshot>,
    pub patched_blocks: Vec<(Block, String)>,
    pub affected_occurrences: usize,
}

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
                        post_name: None,
                        post_pinned: None,
                        post_is_explicit: None,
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

    /// Find another page (`id != exclude_page_id`) that owns `target_name` either as its
    /// canonical name or as an alias. Returns `(target_page_id, matched_via_alias)`.
    pub(super) fn find_name_or_alias_collision(
        &self,
        target_name: &str,
        exclude_page_id: i64,
    ) -> Result<Option<(i64, bool)>, RefactorError> {
        if let Some(id) = self
            .conn
            .query_row(
                "SELECT id FROM pages WHERE name = ?1 AND id != ?2",
                params![target_name, exclude_page_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
        {
            return Ok(Some((id, false)));
        }
        if let Some(id) = self
            .conn
            .query_row(
                "SELECT page_id FROM page_aliases WHERE alias = ?1 AND page_id != ?2",
                params![target_name, exclude_page_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
        {
            return Ok(Some((id, true)));
        }
        Ok(None)
    }

    /// Build the single authoritative execution & preview plan for a refactor action.
    pub(super) fn build_refactor_plan(
        &self,
        action: &RefactorAction,
    ) -> Result<RefactorPlan, RefactorError> {
        match action {
            RefactorAction::Rename {
                page_id,
                new_name,
                cascade_children,
                keep_old_as_alias,
            } => {
                let trimmed = new_name.trim();
                if trimmed.is_empty() {
                    return Err(RefactorError::EmptyName);
                }
                let root = self.fetch_page_snapshot_conn(*page_id)?;
                if let Some((target_id, collision_via_alias)) =
                    self.find_name_or_alias_collision(trimmed, *page_id)?
                {
                    let dst = self.fetch_page_snapshot_conn(target_id)?;
                    let (rename_map, alias_map, affected_page_ids, _) =
                        self.build_rename_maps(&root, &dst.name, false)?;
                    return Ok(RefactorPlan::Merge(MergeTargetPlan {
                        src: root,
                        dst,
                        keep_old_as_alias: *keep_old_as_alias,
                        from_rename_collision: true,
                        collision_via_alias,
                        requested_target_name: Some(trimmed.to_string()),
                        rename_map,
                        alias_map,
                        affected_page_ids,
                    }));
                }

                let (rename_map, alias_map, affected_page_ids, affected_children) =
                    self.build_rename_maps(&root, trimmed, *cascade_children)?;
                Ok(RefactorPlan::Rename(RenameTargetPlan {
                    root,
                    new_name: trimmed.to_string(),
                    keep_old_as_alias: *keep_old_as_alias,
                    rename_map,
                    alias_map,
                    affected_page_ids,
                    affected_children,
                }))
            }
            RefactorAction::Merge {
                source_page_id,
                target_page_id,
                keep_old_as_alias,
            } => {
                if source_page_id == target_page_id {
                    return Err(RefactorError::SelfMerge);
                }
                let src = self.fetch_page_snapshot_conn(*source_page_id)?;
                let dst = self.fetch_page_snapshot_conn(*target_page_id)?;
                let (rename_map, alias_map, affected_page_ids, _) =
                    self.build_rename_maps(&src, &dst.name, false)?;
                Ok(RefactorPlan::Merge(MergeTargetPlan {
                    src,
                    dst,
                    keep_old_as_alias: *keep_old_as_alias,
                    from_rename_collision: false,
                    collision_via_alias: false,
                    requested_target_name: None,
                    rename_map,
                    alias_map,
                    affected_page_ids,
                }))
            }
            RefactorAction::DeleteLinks { page_id, mode } => {
                let page = self.fetch_page_snapshot_conn(*page_id)?;
                let mut targets = HashSet::new();
                targets.insert(page.name.clone());
                for alias in self.active_aliases_for_page(&page)? {
                    targets.insert(alias);
                }
                Ok(RefactorPlan::DeleteLinks(DeleteLinksPlan {
                    page,
                    mode: *mode,
                    targets,
                }))
            }
        }
    }

    /// Compute the exact set of block patches for a plan so preview counts always match applied writes.
    pub(super) fn compute_plan_impact(
        &self,
        plan: &RefactorPlan,
    ) -> Result<PlanImpact, RefactorError> {
        match plan {
            RefactorPlan::Rename(p) => self.collect_rename_plan_impact(
                &p.affected_page_ids,
                &p.rename_map,
                &p.alias_map,
            ),
            RefactorPlan::Merge(p) => self.collect_rename_plan_impact(
                &p.affected_page_ids,
                &p.rename_map,
                &p.alias_map,
            ),
            RefactorPlan::DeleteLinks(p) => {
                let candidate_blocks = self.fetch_blocks_referencing_page_ids(&[p.page.id])?;
                let mut block_snapshots = Vec::new();
                let mut patched_blocks = Vec::new();
                let mut affected_occurrences = 0usize;

                for blk in candidate_blocks {
                    let patches = compute_delete_patches(&blk.content, &p.targets, p.mode);
                    if !patches.is_empty() {
                        affected_occurrences += patches.len();
                        let new_content = apply_patches(&blk.content, patches)?;
                        block_snapshots.push(BlockSnapshot {
                            id: blk.id,
                            old_page_id: blk.page_id,
                            post_page_id: blk.page_id,
                            old_content: blk.content.clone(),
                            old_updated_at: blk.updated_at,
                            post_content: new_content.clone(),
                        });
                        patched_blocks.push((blk, new_content));
                    }
                }

                Ok(PlanImpact {
                    block_snapshots,
                    patched_blocks,
                    affected_occurrences,
                })
            }
        }
    }

    fn collect_rename_plan_impact(
        &self,
        affected_page_ids: &[i64],
        rename_map: &HashMap<String, String>,
        alias_map: &HashMap<String, String>,
    ) -> Result<PlanImpact, RefactorError> {
        let candidate_blocks = self.fetch_blocks_referencing_page_ids(affected_page_ids)?;
        let mut block_snapshots = Vec::new();
        let mut patched_blocks = Vec::new();
        let mut affected_occurrences = 0usize;

        for blk in candidate_blocks {
            let patches = compute_rename_patches(&blk.content, rename_map, alias_map);
            if !patches.is_empty() {
                affected_occurrences += patches.len();
                let new_content = apply_patches(&blk.content, patches)?;
                block_snapshots.push(BlockSnapshot {
                    id: blk.id,
                    old_page_id: blk.page_id,
                    post_page_id: blk.page_id,
                    old_content: blk.content.clone(),
                    old_updated_at: blk.updated_at,
                    post_content: new_content.clone(),
                });
                patched_blocks.push((blk, new_content));
            }
        }

        Ok(PlanImpact {
            block_snapshots,
            patched_blocks,
            affected_occurrences,
        })
    }

    /// Return only aliases of `page` that are distinct from every other page's canonical name.
    pub(super) fn active_aliases_for_page(
        &self,
        page: &PageSnapshot,
    ) -> Result<Vec<String>, RefactorError> {
        let mut active = Vec::new();
        for alias in &page.aliases {
            let names_other_page = self
                .conn
                .query_row(
                    "SELECT 1 FROM pages WHERE name = ?1 AND id != ?2 LIMIT 1",
                    params![alias, page.id],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if !names_other_page {
                active.push(alias.clone());
            }
        }
        Ok(active)
    }

    fn build_rename_maps(
        &self,
        root: &PageSnapshot,
        new_name: &str,
        cascade_children: bool,
    ) -> Result<RenameMaps, RefactorError> {
        let mut rename_map = HashMap::new();
        let mut alias_map = HashMap::new();
        let mut affected_ids = vec![root.id];
        let mut affected_children = Vec::new();

        rename_map.insert(root.name.clone(), new_name.to_string());
        for alias in self.active_aliases_for_page(root)? {
            alias_map.insert(alias, root.name.clone());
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
                    for alias in self.active_aliases_for_page(&child_snap)? {
                        alias_map.insert(alias, cname.clone());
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
