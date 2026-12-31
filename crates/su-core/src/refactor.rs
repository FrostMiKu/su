use std::collections::{HashMap, HashSet};

use thiserror::Error;

use crate::model::{DeleteMode, LinkStyle};
use crate::parser::{is_valid_hashtag_name, parse_inline_spans};

#[derive(Debug, Error)]
pub enum RefactorError {
    #[error("页面内容已更新，本次编辑已保留，请先复制草稿。")]
    DocumentChanged,
    #[error("无效的字节边界区间: {start}..{end} (len={len})")]
    InvalidBoundary {
        start: usize,
        end: usize,
        len: usize,
    },
    #[error("补丁区间重叠: {prev_start} < {cur_end}")]
    OverlappingPatches { prev_start: usize, cur_end: usize },
    #[error("页面不存在: id={0}")]
    PageNotFound(i64),
    #[error("笔记块不存在: id={0}")]
    BlockNotFound(i64),
    #[error("块的顺序已变化，请确认相邻内容后重试。")]
    BlocksNotAdjacent,
    #[error("该处文本已变更，请刷新页面后重试")]
    MentionStale,
    #[error("当前文本或目标页面名包含双链保留符号，请直接编辑正文")]
    InvalidWikiLinkMention,
    #[error("请输入新名称")]
    EmptyName,
    #[error("请选择不同的目标页面")]
    SelfMerge,
    #[error("暂无可撤销的批量修改引用记录")]
    NothingToUndo,
    #[error("数据库错误: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("序列化错误: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("文件读写错误: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BytePatch {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

/// Apply UTF-8 byte-range patches in strictly descending `start` order.
/// Never uses `str::replace`; checks `is_char_boundary` and non-overlap before mutating.
pub fn apply_patches(content: &str, mut patches: Vec<BytePatch>) -> Result<String, RefactorError> {
    if patches.is_empty() {
        return Ok(content.to_string());
    }

    patches.sort_by(|a, b| b.start.cmp(&a.start));

    let len = content.len();
    let mut prev_start = usize::MAX;
    for patch in &patches {
        if patch.start > patch.end
            || patch.end > len
            || !content.is_char_boundary(patch.start)
            || !content.is_char_boundary(patch.end)
        {
            return Err(RefactorError::InvalidBoundary {
                start: patch.start,
                end: patch.end,
                len,
            });
        }
        if prev_start < patch.end {
            return Err(RefactorError::OverlappingPatches {
                prev_start,
                cur_end: patch.end,
            });
        }
        prev_start = patch.start;
    }

    let mut out = content.to_string();
    for patch in patches {
        out.replace_range(patch.start..patch.end, &patch.replacement);
    }
    Ok(out)
}

/// Compute rename/merge patches for a single block.
///
/// - `canonical_rename_map`: maps `old_canonical_name -> new_canonical_name`.
/// - `alias_to_canonical`: maps `alias -> canonical_name` for any aliases pointing to affected entities.
pub fn compute_rename_patches(
    content: &str,
    canonical_rename_map: &HashMap<String, String>,
    alias_to_canonical: &HashMap<String, String>,
) -> Vec<BytePatch> {
    let spans = parse_inline_spans(content);
    let mut patches = Vec::new();

    for span in spans {
        let resolved = alias_to_canonical
            .get(&span.target)
            .map(String::as_str)
            .unwrap_or(span.target.as_str());

        let Some(new_name) = canonical_rename_map.get(resolved) else {
            continue;
        };

        let replacement = match span.style {
            LinkStyle::Hashtag => {
                if is_valid_hashtag_name(new_name) {
                    format!("#{new_name}")
                } else {
                    format!("[[{new_name}]]")
                }
            }
            LinkStyle::WikiLink => {
                if let Some(disp) = &span.display_text {
                    // Alias protection: preserve explicit display text (`[[老王|他]]` -> `[[王先生|他]]`).
                    format!("[[{new_name}|{disp}]]")
                } else if span.target != resolved && span.target != *new_name {
                    // Written via alias without explicit pipe: keep original visible word as display alias.
                    format!("[[{new_name}|{}]]", span.target)
                } else {
                    format!("[[{new_name}]]")
                }
            }
        };

        patches.push(BytePatch {
            start: span.byte_start,
            end: span.byte_end,
            replacement,
        });
    }

    patches
}

/// Compute global link deletion patches for a single block.
///
/// - `matched_targets`: set containing the page's canonical name plus all its aliases.
pub fn compute_delete_patches(
    content: &str,
    matched_targets: &HashSet<String>,
    mode: DeleteMode,
) -> Vec<BytePatch> {
    let spans = parse_inline_spans(content);
    let mut patches: Vec<BytePatch> = Vec::new();

    for span in spans {
        if !matched_targets.contains(&span.target) {
            continue;
        }

        match (span.style, mode) {
            (LinkStyle::WikiLink, _) => {
                let text = span.display_text.unwrap_or(span.target);
                patches.push(BytePatch {
                    start: span.byte_start,
                    end: span.byte_end,
                    replacement: text,
                });
            }
            (LinkStyle::Hashtag, DeleteMode::UnwrapText) => {
                patches.push(BytePatch {
                    start: span.byte_start,
                    end: span.byte_end,
                    replacement: span.target,
                });
            }
            (LinkStyle::Hashtag, DeleteMode::RemoveHashtagAndSpaces) => {
                let (mut start, mut end) = (span.byte_start, span.byte_end);
                let bytes = content.as_bytes();

                let prev_end_limit = patches.last().map(|p| p.end).unwrap_or(0);
                let has_left_space =
                    start > prev_end_limit && matches!(bytes[start - 1], b' ' | b'\t');
                let has_right_space = end < bytes.len() && matches!(bytes[end], b' ' | b'\t');

                let at_line_start = start == 0 || bytes[start - 1] == b'\n';
                let at_line_end = end == bytes.len() || bytes[end] == b'\n' || bytes[end] == b'\r';

                if has_left_space && has_right_space {
                    // Consume trailing horizontal space so `"今天 #失眠 很累"` -> `"今天 很累"`.
                    while end < bytes.len() && matches!(bytes[end], b' ' | b'\t') {
                        end += 1;
                    }
                } else if at_line_start && has_right_space {
                    // `"#失眠 今天"` -> `"今天"`
                    while end < bytes.len() && matches!(bytes[end], b' ' | b'\t') {
                        end += 1;
                    }
                } else if at_line_end && has_left_space {
                    // `"今天 #失眠"` -> `"今天"`
                    while start > prev_end_limit && matches!(bytes[start - 1], b' ' | b'\t') {
                        start -= 1;
                    }
                }

                patches.push(BytePatch {
                    start,
                    end,
                    replacement: String::new(),
                });
            }
        }
    }

    patches
}
