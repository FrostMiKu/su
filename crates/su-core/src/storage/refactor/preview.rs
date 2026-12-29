use std::collections::HashSet;

use rusqlite::{OptionalExtension, params};

use crate::model::{DeleteMode, RefactorAction, RefactorPreview};
use crate::refactor::{RefactorError, compute_delete_patches};
use crate::storage::SuStorage;

impl SuStorage {
    /// Preview impact of a global refactor without mutating any rows.
    pub fn preview_refactor(
        &self,
        action: &RefactorAction,
    ) -> Result<RefactorPreview, RefactorError> {
        match action {
            RefactorAction::Rename {
                page_id,
                new_name,
                cascade_children,
                ..
            } => {
                let new_name = new_name.trim();
                if new_name.is_empty() {
                    return Err(RefactorError::EmptyName);
                }
                let page = self.fetch_page_snapshot_conn(*page_id)?;
                let collision = self
                    .conn
                    .query_row(
                        "SELECT id, name FROM pages WHERE name = ?1 AND id != ?2",
                        params![new_name, page_id],
                        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
                    )
                    .optional()?;

                let (rename_map, alias_map, affected_page_ids, affected_children) =
                    self.build_rename_plan(&page, new_name, *cascade_children)?;

                let (block_count, occ_count) =
                    self.count_rename_impact(&affected_page_ids, &rename_map, &alias_map)?;

                let summary = if collision.is_some() {
                    format!(
                        "目标页面「{}」已存在，将合并「{}」→「{}」（影响 {} 条笔记块、{} 处）",
                        new_name, page.name, new_name, block_count, occ_count
                    )
                } else {
                    format!(
                        "重命名 {} → {}（{} 条笔记块，{} 处引用）",
                        page.name, new_name, block_count, occ_count
                    )
                };

                Ok(RefactorPreview {
                    summary,
                    affected_blocks: block_count,
                    affected_occurrences: occ_count,
                    is_collision: collision.is_some(),
                    collision_target_id: collision.as_ref().map(|c| c.0),
                    collision_target_name: collision.map(|c| c.1),
                    affected_children,
                })
            }
            RefactorAction::Merge {
                source_page_id,
                target_page_id,
                ..
            } => {
                if source_page_id == target_page_id {
                    return Err(RefactorError::SelfMerge);
                }
                let src = self.fetch_page_snapshot_conn(*source_page_id)?;
                let dst = self.fetch_page_snapshot_conn(*target_page_id)?;
                let (rename_map, alias_map, affected_page_ids, _) =
                    self.build_rename_plan(&src, &dst.name, false)?;
                let (block_count, occ_count) =
                    self.count_rename_impact(&affected_page_ids, &rename_map, &alias_map)?;

                Ok(RefactorPreview {
                    summary: format!(
                        "合并 {} → {}（{} 条笔记块，{} 处引用）",
                        src.name, dst.name, block_count, occ_count
                    ),
                    affected_blocks: block_count,
                    affected_occurrences: occ_count,
                    is_collision: false,
                    collision_target_id: None,
                    collision_target_name: None,
                    affected_children: Vec::new(),
                })
            }
            RefactorAction::DeleteLinks { page_id, mode } => {
                let page = self.fetch_page_snapshot_conn(*page_id)?;
                let mut targets = HashSet::new();
                targets.insert(page.name.clone());
                for a in &page.aliases {
                    targets.insert(a.clone());
                }
                let blocks = self.fetch_blocks_referencing_page_ids(&[*page_id])?;
                let mut affected_blocks = 0usize;
                let mut affected_occurrences = 0usize;
                for blk in &blocks {
                    let patches = compute_delete_patches(&blk.content, &targets, *mode);
                    if !patches.is_empty() {
                        affected_blocks += 1;
                        affected_occurrences += patches.len();
                    }
                }
                let mode_desc = match mode {
                    DeleteMode::UnwrapText => "脱壳保留文字",
                    DeleteMode::RemoveHashtagAndSpaces => "移除标签及多余空格",
                };
                Ok(RefactorPreview {
                    summary: format!(
                        "全局移除链接 {}（{}，{} 条笔记块，{} 处）",
                        page.name, mode_desc, affected_blocks, affected_occurrences
                    ),
                    affected_blocks,
                    affected_occurrences,
                    is_collision: false,
                    collision_target_id: None,
                    collision_target_name: None,
                    affected_children: Vec::new(),
                })
            }
        }
    }
}
