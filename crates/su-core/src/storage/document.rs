use super::{
    SuStorage, cleanup_implicit_orphans, delete_block_tx, fts_insert, links::replace_block_links,
    resolve_or_create_page, write_block_content,
};
use crate::model::now_millis;
use crate::parser::{BLOCK_BREAK, MarkdownDocument};
use crate::refactor::RefactorError;
use rusqlite::{Transaction, TransactionBehavior, params};
use std::collections::{HashMap, VecDeque};

impl SuStorage {
    /// Save one revision atomically. A backlink edits just its source record.
    /// Exact matches get first choice of their IDs, including duplicate paragraphs.
    pub fn save_document(
        &mut self,
        page_name: &str,
        excerpt: Option<i64>,
        expected: &str,
        source: &str,
    ) -> Result<(), RefactorError> {
        let now = now_millis();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let page = StoredPage::load(&tx, page_name, excerpt, expected, now)?;
        page.write(&tx, source, now)?;
        tx.commit()?;
        Ok(())
    }

    /// A transfer can span several records, or move one of several blocks in a record.
    /// Check both revisions under the same write lock before updating either page.
    pub fn transfer_block(
        &mut self,
        from: &str,
        source: &str,
        index: usize,
        to: &str,
        target: &str,
        slot: usize,
    ) -> Result<(), RefactorError> {
        let origin = MarkdownDocument::parse(source);
        let dest = MarkdownDocument::parse(target);
        let range = origin
            .blocks
            .get(index)
            .ok_or(RefactorError::BlocksNotAdjacent)?;
        if slot > dest.blocks.len() {
            return Err(RefactorError::BlocksNotAdjacent);
        }
        let moved = &source[range.clone()];
        let mut remaining = source.to_owned();
        remaining.replace_range(origin.removal(index, source.len()).unwrap(), "");
        let mut combined = target.to_owned();
        if let Some(next) = dest.blocks.get(slot) {
            combined.insert_str(next.start, &format!("{moved}{BLOCK_BREAK}"));
        } else {
            if !combined.is_empty() && !combined.ends_with(BLOCK_BREAK) {
                combined.push_str(BLOCK_BREAK);
            }
            combined.push_str(moved);
        }
        let now = now_millis();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut a = StoredPage::load(&tx, from, None, source, now)?;
        let mut b = StoredPage::load(&tx, to, None, target, now)?;
        if a.id == b.id {
            return Err(RefactorError::BlocksNotAdjacent);
        }
        let mut offset = 0;
        let matching = a.rows.iter().position(|(_, text, _)| {
            let same = offset == range.start && text == moved;
            offset += text.len() + BLOCK_BREAK.len();
            same
        });
        if let Some(i) = matching {
            let row = a.rows.remove(i);
            tx.execute(
                "UPDATE blocks SET page_id=?1 WHERE id=?2",
                params![b.id, row.0],
            )?;
            b.rows.push(row);
        }
        b.write(&tx, &combined, now)?;
        a.write(&tx, &remaining, now)?;
        tx.commit()?;
        Ok(())
    }
}

struct StoredPage {
    id: i64,
    excerpt: Option<i64>,
    rows: Vec<(i64, String, f64)>,
}

impl StoredPage {
    fn load(
        tx: &Transaction<'_>,
        page_name: &str,
        excerpt: Option<i64>,
        expected: &str,
        now: i64,
    ) -> Result<Self, RefactorError> {
        let page_id = resolve_or_create_page(tx, page_name, now, true)?;
        let old: Vec<(i64,String,f64)> = tx.prepare(
            "SELECT id, content, sort_order FROM blocks WHERE page_id=?1 AND (?2 IS NULL OR id=?2)
             ORDER BY sort_order, created_at, id"
        )?.query_map(params![page_id,excerpt],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?
            .collect::<Result<_,_>>()?;
        let current = old
            .iter()
            .map(|(_, s, _)| s.as_str())
            .collect::<Vec<_>>()
            .join(BLOCK_BREAK);
        if (excerpt.is_some() && old.is_empty()) || current != expected {
            return Err(RefactorError::DocumentChanged);
        }
        Ok(Self {
            id: page_id,
            excerpt,
            rows: old,
        })
    }

    fn write(self, tx: &Transaction<'_>, source: &str, now: i64) -> Result<(), RefactorError> {
        let Self {
            id: page_id,
            excerpt,
            rows: old,
        } = self;
        let mut removed_links = vec![];
        let records = if excerpt.is_some() {
            if source.is_empty() {
                vec![]
            } else {
                vec![source]
            }
        } else {
            MarkdownDocument::parse(source).records(source)
        };
        let mut by_text: HashMap<&str, VecDeque<usize>> = HashMap::new();
        for (idx, (_, content, _)) in old.iter().enumerate() {
            by_text.entry(content).or_default().push_back(idx);
        }
        let mut used = vec![false; old.len()];
        let mut matched: Vec<_> = records
            .iter()
            .map(|text| {
                let index = by_text.get_mut(text)?.pop_front()?;
                used[index] = true;
                Some(index)
            })
            .collect();
        let mut spare = used
            .iter()
            .enumerate()
            .filter_map(|(i, taken)| (!taken).then_some(i));
        for slot in &mut matched {
            if slot.is_none() {
                *slot = spare.next();
            }
        }
        // Create new links before removing their previous sources.
        for (idx, (&text, slot)) in records.iter().zip(&matched).enumerate() {
            let order = (idx + 1) as f64 * 1024.0;
            if let Some(i) = slot {
                let (id, _, previous) = old[*i];
                if excerpt.is_none() && order != previous {
                    tx.execute(
                        "UPDATE blocks SET sort_order=?1 WHERE id=?2",
                        params![order, id],
                    )?;
                }
            } else {
                tx.execute("INSERT INTO blocks(page_id,sort_order,created_at,updated_at,content) VALUES (?1,?2,?3,?3,?4)", params![page_id,order,now,text])?;
                let id = tx.last_insert_rowid();
                fts_insert(tx, id, text)?;
                removed_links.extend(replace_block_links(tx, id, text, now)?);
            }
        }
        for (&text, slot) in records.iter().zip(matched) {
            if let Some(i) = slot
                && old[i].1 != text
            {
                write_block_content(tx, old[i].0, text, now)?;
                removed_links.extend(replace_block_links(tx, old[i].0, text, now)?);
            }
        }
        for i in spare {
            delete_block_tx(tx, old[i].0)?;
        }
        cleanup_implicit_orphans(tx, &removed_links)?;
        Ok(())
    }
}
