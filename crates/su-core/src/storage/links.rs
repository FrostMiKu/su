use std::collections::HashSet;

use rusqlite::{OptionalExtension, Transaction, params};

use crate::model::{LinkStyle, now_millis};
use crate::parser::parse_inline_spans;
use crate::storage::infer_journal_day;

/// The stricter opening delimiter can only remove WikiLinks. Reindex affected blocks
/// once so their backlinks match the editor even before the next edit.
pub(super) fn refresh_wikilink_index(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let mut changed = Vec::new();
    {
        let mut stmt = tx.prepare(
            "SELECT b.id, b.content, COUNT(*) FROM block_links l
             JOIN blocks b ON b.id = l.block_id
             WHERE l.style = 'wikilink' GROUP BY l.block_id",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let content: String = row.get(1)?;
            let count = parse_inline_spans(&content)
                .iter()
                .filter(|span| span.style == LinkStyle::WikiLink)
                .count();
            if count != row.get::<_, usize>(2)? {
                changed.push((row.get::<_, i64>(0)?, content));
            }
        }
    }

    let now = now_millis();
    let mut dropped = HashSet::new();
    for (id, content) in changed {
        dropped.extend(replace_block_links(tx, id, &content, now)?);
    }
    cleanup_implicit_orphans(tx, &dropped.into_iter().collect::<Vec<_>>())
}

pub(crate) fn fetch_linked_page_ids(
    tx: &Transaction<'_>,
    block_id: i64,
) -> rusqlite::Result<Vec<i64>> {
    let mut stmt =
        tx.prepare("SELECT DISTINCT target_page_id FROM block_links WHERE block_id = ?1")?;
    let ids = stmt
        .query_map(params![block_id], |r| r.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ids)
}

pub(crate) fn sync_block_links(
    tx: &Transaction<'_>,
    block_id: i64,
    content: &str,
    now_ms: i64,
) -> rusqlite::Result<()> {
    let dropped = replace_block_links(tx, block_id, content, now_ms)?;
    cleanup_implicit_orphans(tx, &dropped)
}

/// Batch writers collect candidates until every edited record has its new links.
pub(super) fn replace_block_links(
    tx: &Transaction<'_>,
    block_id: i64,
    content: &str,
    now_ms: i64,
) -> rusqlite::Result<Vec<i64>> {
    let prev_page_ids = fetch_linked_page_ids(tx, block_id)?;

    tx.execute(
        "DELETE FROM block_links WHERE block_id = ?1",
        params![block_id],
    )?;

    let spans = parse_inline_spans(content);
    let mut new_page_ids = HashSet::new();

    for span in spans {
        let target_page_id = resolve_or_create_page(tx, &span.target, now_ms, false)?;
        new_page_ids.insert(target_page_id);
        tx.execute(
            "INSERT OR REPLACE INTO block_links
             (block_id, target_page_id, style, display_text, byte_start, byte_end)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                block_id,
                target_page_id,
                span.style.as_str(),
                span.display_text,
                span.byte_start as i64,
                span.byte_end as i64
            ],
        )?;
    }

    let dropped: Vec<i64> = prev_page_ids
        .into_iter()
        .filter(|id| !new_page_ids.contains(id))
        .collect();
    Ok(dropped)
}

/// Resolve an existing page by canonical `name` or alias, or create a new page.
/// Automatically detects `"YYYY-MM-DD"` journal page names and populates `journal_day`.
pub(crate) fn resolve_or_create_page(
    tx: &Transaction<'_>,
    name_or_alias: &str,
    now_ms: i64,
    mark_explicit: bool,
) -> rusqlite::Result<i64> {
    if let Some(id) = tx
        .query_row(
            "SELECT id FROM pages WHERE name = ?1",
            params![name_or_alias],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        if mark_explicit {
            tx.execute(
                "UPDATE pages SET is_explicit = 1 WHERE id = ?1",
                params![id],
            )?;
        }
        return Ok(id);
    }

    if let Some(id) = tx
        .query_row(
            "SELECT page_id FROM page_aliases WHERE alias = ?1",
            params![name_or_alias],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        if mark_explicit {
            tx.execute(
                "UPDATE pages SET is_explicit = 1 WHERE id = ?1",
                params![id],
            )?;
        }
        return Ok(id);
    }

    let journal_day = infer_journal_day(name_or_alias);
    tx.execute(
        "INSERT INTO pages (name, journal_day, is_explicit, pinned, created_at)
         VALUES (?1, ?2, ?3, 0, ?4)",
        params![name_or_alias, journal_day, mark_explicit as i64, now_ms],
    )?;
    Ok(tx.last_insert_rowid())
}

/// Remove implicit pages (`is_explicit = 0`) that have zero own blocks and zero incoming backlinks.
pub(crate) fn cleanup_implicit_orphans(
    tx: &Transaction<'_>,
    candidate_ids: &[i64],
) -> rusqlite::Result<()> {
    for &page_id in candidate_ids {
        let link_count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM block_links WHERE target_page_id = ?1",
            params![page_id],
            |r| r.get(0),
        )?;
        let own_blocks: i64 = tx.query_row(
            "SELECT COUNT(*) FROM blocks WHERE page_id = ?1",
            params![page_id],
            |r| r.get(0),
        )?;
        if link_count == 0 && own_blocks == 0 {
            tx.execute(
                "DELETE FROM pages WHERE id = ?1 AND is_explicit = 0",
                params![page_id],
            )?;
        }
    }
    Ok(())
}
