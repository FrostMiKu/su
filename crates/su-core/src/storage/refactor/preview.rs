use crate::model::{DeleteMode, RefactorAction, RefactorPreview};
use crate::refactor::RefactorError;
use crate::storage::SuStorage;
use crate::storage::refactor::RefactorPlan;

impl SuStorage {
    /// Preview impact of a batch reference refactor without mutating any rows.
    pub fn preview_refactor(
        &self,
        action: &RefactorAction,
    ) -> Result<RefactorPreview, RefactorError> {
        let plan = self.build_refactor_plan(action)?;
        let impact = self.compute_plan_impact(&plan)?;
        let affected_blocks = impact.patched_blocks.len();
        let affected_occurrences = impact.affected_occurrences;

        match plan {
            RefactorPlan::Rename(p) => Ok(RefactorPreview {
                summary: format!(
                    "重命名 {} → {}（{} 条笔记块，{} 处引用）",
                    p.root.name, p.new_name, affected_blocks, affected_occurrences
                ),
                affected_blocks,
                affected_occurrences,
                is_collision: false,
                collision_target_id: None,
                collision_target_name: None,
                affected_children: p.affected_children,
            }),
            RefactorPlan::Merge(p) => {
                let summary = if p.from_rename_collision && p.collision_via_alias {
                    let req = p
                        .requested_target_name
                        .as_deref()
                        .unwrap_or(p.dst.name.as_str());
                    format!(
                        "目标名称「{}」已是页面「{}」的别名，将合并「{}」→「{}」（影响 {} 条笔记块、{} 处）",
                        req, p.dst.name, p.src.name, p.dst.name, affected_blocks, affected_occurrences
                    )
                } else if p.from_rename_collision {
                    format!(
                        "目标页面「{}」已存在，将合并「{}」→「{}」（影响 {} 条笔记块、{} 处）",
                        p.dst.name, p.src.name, p.dst.name, affected_blocks, affected_occurrences
                    )
                } else {
                    format!(
                        "合并 {} → {}（{} 条笔记块，{} 处引用）",
                        p.src.name, p.dst.name, affected_blocks, affected_occurrences
                    )
                };
                Ok(RefactorPreview {
                    summary,
                    affected_blocks,
                    affected_occurrences,
                    is_collision: p.from_rename_collision,
                    collision_target_id: p.from_rename_collision.then_some(p.dst.id),
                    collision_target_name: p.from_rename_collision.then(|| p.dst.name.clone()),
                    affected_children: Vec::new(),
                })
            }
            RefactorPlan::DeleteLinks(p) => {
                let mode_desc = match p.mode {
                    DeleteMode::UnwrapText => "保留文字并移除链接",
                    DeleteMode::RemoveHashtagAndSpaces => "移除标签及多余空格",
                };
                Ok(RefactorPreview {
                    summary: format!(
                        "批量修改引用：移除 {} 链接（{}，{} 条笔记块，{} 处）",
                        p.page.name, mode_desc, affected_blocks, affected_occurrences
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
