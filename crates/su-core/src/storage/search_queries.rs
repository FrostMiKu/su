use rusqlite::params;

use crate::model::{Block, LinkStyle, RefactorLogEntry, SearchHit};
use crate::parser::{
    is_unlinked_range, is_valid_wikilink_display, is_valid_wikilink_target, make_snippet,
    parse_inline_spans,
};
use crate::refactor::{BytePatch, RefactorError, apply_patches};
use crate::storage::{SuStorage, escape_like, row_to_block};

impl SuStorage {
    /// Convert a plain-text unlinked mention into a WikiLink in a single transaction,
    /// verifying that the target byte range still matches `expected_text` as plain text
    /// and round-trips cleanly as a valid WikiLink.
    pub fn convert_unlinked_mention(
        &mut self,
        block_id: i64,
        byte_start: usize,
        byte_end: usize,
        expected_text: &str,
        target_page_name: &str,
    ) -> Result<Block, RefactorError> {
        let target = target_page_name.trim();
        if !is_valid_wikilink_target(target) {
            return Err(RefactorError::InvalidWikiLinkMention);
        }
        let Some(block) = self.get_block(block_id)? else {
            return Err(RefactorError::BlockNotFound(block_id));
        };
        if byte_start >= byte_end
            || byte_end > block.content.len()
            || !block.content.is_char_boundary(byte_start)
            || !block.content.is_char_boundary(byte_end)
        {
            return Err(RefactorError::MentionStale);
        }
        let matched = &block.content[byte_start..byte_end];
        if matched != expected_text || !is_unlinked_range(&block.content, byte_start, byte_end) {
            return Err(RefactorError::MentionStale);
        }
        let replacement = if matched == target {
            format!("[[{target}]]")
        } else {
            if !is_valid_wikilink_display(matched) {
                return Err(RefactorError::InvalidWikiLinkMention);
            }
            format!("[[{target}|{matched}]]")
        };
        let expected_end = byte_start + replacement.len();
        let patched = apply_patches(
            &block.content,
            vec![BytePatch {
                start: byte_start,
                end: byte_end,
                replacement,
            }],
        )?;
        let valid_roundtrip = parse_inline_spans(&patched).into_iter().any(|span| {
            span.style == LinkStyle::WikiLink
                && span.byte_start == byte_start
                && span.byte_end == expected_end
                && span.target == target
        });
        if !valid_roundtrip {
            return Err(RefactorError::InvalidWikiLinkMention);
        }
        self.update_block(block_id, &patched)
    }

    /// Full-text search across all blocks (both journal pages and regular pages) using FTS5 trigram.
    pub fn search_blocks(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, RefactorError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let blocks: Vec<Block> = if trimmed.chars().count() >= 3 {
            let escaped_fts = format!("\"{}\"", trimmed.replace('"', "\"\""));
            let mut stmt = self.conn.prepare(
                "SELECT b.id, b.page_id, p.name, p.journal_day, b.created_at, b.updated_at, b.content
                 FROM blocks_fts f
                 INNER JOIN blocks b ON b.id = f.rowid
                 INNER JOIN pages p ON p.id = b.page_id
                 WHERE blocks_fts MATCH ?1
                 ORDER BY COALESCE(p.journal_day, 0) DESC, b.created_at DESC
                 LIMIT ?2",
            )?;
            stmt.query_map(params![escaped_fts, limit as i64], row_to_block)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            let pattern = format!("%{}%", escape_like(trimmed));
            let mut stmt = self.conn.prepare(
                "SELECT b.id, b.page_id, p.name, p.journal_day, b.created_at, b.updated_at, b.content
                 FROM blocks b
                 INNER JOIN pages p ON p.id = b.page_id
                 WHERE b.content LIKE ?1 ESCAPE '\\'
                 ORDER BY COALESCE(p.journal_day, 0) DESC, b.created_at DESC
                 LIMIT ?2",
            )?;
            stmt.query_map(params![pattern, limit as i64], row_to_block)?
                .collect::<Result<Vec<_>, _>>()?
        };

        let q_lower = trimmed.to_lowercase();
        let hits = blocks
            .into_iter()
            .map(|b| {
                let (pos_start, pos_end) = b
                    .content
                    .find(trimmed)
                    .map(|p| (p, p + trimmed.len()))
                    .or_else(|| {
                        let lower = b.content.to_lowercase();
                        lower.find(&q_lower).map(|p| {
                            (
                                p.min(b.content.len()),
                                (p + q_lower.len()).min(b.content.len()),
                            )
                        })
                    })
                    .unwrap_or((0, 0));
                let snippet = if pos_end > pos_start
                    && b.content.is_char_boundary(pos_start)
                    && b.content.is_char_boundary(pos_end)
                {
                    make_snippet(&b.content, pos_start, pos_end, 36)
                } else {
                    make_snippet(&b.content, 0, 0, 56)
                };
                SearchHit {
                    block_id: b.id,
                    page_name: b.page_name,
                    page_journal_day: b.page_journal_day,
                    created_at: b.created_at,
                    snippet,
                    content: b.content,
                }
            })
            .collect();

        Ok(hits)
    }

    /// List recent refactor undo log records.
    pub fn list_recent_refactors(&self) -> Result<Vec<RefactorLogEntry>, RefactorError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, created_at, summary FROM refactor_log ORDER BY id DESC LIMIT 10",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(RefactorLogEntry {
                    id: row.get(0)?,
                    created_at: row.get(1)?,
                    summary: row.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}
