use super::{
    SuStorage, cleanup_implicit_orphans, delete_block_tx, fts_insert, links::replace_block_links,
    resolve_or_create_page, write_block_content,
};
use crate::model::now_millis;
use crate::parser::{BLOCK_BREAK, MarkdownDocument};
use crate::refactor::RefactorError;
use rusqlite::{Transaction, TransactionBehavior, params};
use std::collections::{HashMap, VecDeque};
use std::ops::Range;

impl SuStorage {
    /// Save one revision atomically. A backlink owns the records created by its edits.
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
        let page = StoredPage::load(&tx, page_name, now)?;
        let range = if let Some(id) = excerpt {
            match self.excerpts.get(&id) {
                Some(span) => span.locate(&page)?,
                None => page.single(id)?,
            }
        } else {
            0..page.rows.len()
        };
        page.verify(range.clone(), expected)?;
        let updated = page.write(&tx, range, source, now)?;
        tx.commit()?;
        if let Some(id) = excerpt {
            self.excerpts.insert(id, updated);
        }
        Ok(())
    }

    pub fn finish_excerpt(&mut self, block_id: i64) -> Vec<i64> {
        self.excerpts
            .remove(&block_id)
            .map(|span| span.ids)
            .unwrap_or_default()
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
        let mut a = StoredPage::load(&tx, from, now)?;
        let mut b = StoredPage::load(&tx, to, now)?;
        a.verify(0..a.rows.len(), source)?;
        b.verify(0..b.rows.len(), target)?;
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
        b.write(&tx, 0..b.rows.len(), &combined, now)?;
        a.write(&tx, 0..a.rows.len(), &remaining, now)?;
        tx.commit()?;
        Ok(())
    }
}

/// An editing session can grow from one record to several, or temporarily
/// shrink to the gap between two neighbours when the user clears the text.
pub(super) struct Excerpt {
    page_id: i64,
    ids: Vec<i64>,
    before: Option<i64>,
    after: Option<i64>,
}

impl Excerpt {
    fn locate(&self, page: &StoredPage) -> Result<Range<usize>, RefactorError> {
        if self.page_id != page.id {
            return Err(RefactorError::DocumentChanged);
        }
        if let Some(&first) = self.ids.first() {
            let start = page.single(first)?.start;
            let range = start..start + self.ids.len();
            if page
                .rows
                .get(range.clone())
                .is_some_and(|rows| rows.iter().map(|r| r.0).eq(self.ids.iter().copied()))
            {
                return Ok(range);
            }
        } else {
            let at = match self.before {
                Some(id) => page.single(id)?.end,
                None => 0,
            };
            if page.rows.get(at).map(|r| r.0) == self.after {
                return Ok(at..at);
            }
        }
        Err(RefactorError::DocumentChanged)
    }
}

struct StoredPage {
    id: i64,
    rows: Vec<(i64, String, f64)>,
}

impl StoredPage {
    fn load(tx: &Transaction<'_>, page_name: &str, now: i64) -> Result<Self, RefactorError> {
        let id = resolve_or_create_page(tx, page_name, now, true)?;
        Self::read(tx, id)
    }

    fn read(tx: &Transaction<'_>, id: i64) -> Result<Self, RefactorError> {
        let rows = tx
            .prepare(
                "SELECT id, content, sort_order FROM blocks WHERE page_id=?1
             ORDER BY sort_order, created_at, id",
            )?
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { id, rows })
    }

    fn single(&self, id: i64) -> Result<Range<usize>, RefactorError> {
        let i = self
            .rows
            .iter()
            .position(|r| r.0 == id)
            .ok_or(RefactorError::DocumentChanged)?;
        Ok(i..i + 1)
    }

    fn verify(&self, range: Range<usize>, expected: &str) -> Result<(), RefactorError> {
        let current = self.rows[range]
            .iter()
            .map(|r| r.1.as_str())
            .collect::<Vec<_>>()
            .join(BLOCK_BREAK);
        if current != expected {
            return Err(RefactorError::DocumentChanged);
        }
        Ok(())
    }

    fn write(
        &self,
        tx: &Transaction<'_>,
        range: Range<usize>,
        source: &str,
        now: i64,
    ) -> Result<Excerpt, RefactorError> {
        let records = MarkdownDocument::parse(source).records(source);
        self.write_records(tx, range, &records, now)
    }

    fn write_records(
        &self,
        tx: &Transaction<'_>,
        range: Range<usize>,
        records: &[&str],
        now: i64,
    ) -> Result<Excerpt, RefactorError> {
        let page_id = self.id;
        let old = &self.rows[range.clone()];
        let mut removed_links = vec![];
        let mut ids = Vec::with_capacity(records.len());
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
        // Only match IDs inside the edited range. Neighbours keep their identity
        // even when their text is identical to a paragraph in the excerpt.
        let set_order = |id: i64, old: f64, index: usize| -> rusqlite::Result<()> {
            let order = sort_order(index);
            if order != old {
                tx.execute(
                    "UPDATE blocks SET sort_order=?1 WHERE id=?2",
                    params![order, id],
                )?;
            }
            Ok(())
        };
        for (idx, &(id, _, order)) in self.rows[..range.start].iter().enumerate() {
            set_order(id, order, idx)?;
        }
        for (idx, &(id, _, order)) in self.rows[range.end..].iter().enumerate() {
            set_order(id, order, range.start + records.len() + idx)?;
        }
        // Create new links before removing their previous sources.
        for (idx, (&text, slot)) in records.iter().zip(&matched).enumerate() {
            let position = range.start + idx;
            if let Some(i) = slot {
                let (id, _, previous) = old[*i];
                set_order(id, previous, position)?;
                ids.push(id);
            } else {
                let order = sort_order(position);
                tx.execute("INSERT INTO blocks(page_id,sort_order,created_at,updated_at,content) VALUES (?1,?2,?3,?3,?4)", params![page_id,order,now,text])?;
                let id = tx.last_insert_rowid();
                ids.push(id);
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
        Ok(Excerpt {
            page_id,
            ids,
            before: self.rows[..range.start].last().map(|r| r.0),
            after: self.rows.get(range.end).map(|r| r.0),
        })
    }
}

fn sort_order(index: usize) -> f64 {
    (index + 1) as f64 * 1024.0
}

/// Split previously combined backlinks using the same lossless Markdown
/// boundaries as a normal edit. Keep the source page and its timestamps intact.
pub(super) fn split_linked_records(tx: &Transaction<'_>) -> Result<(), RefactorError> {
    let candidates = tx
        .prepare(
            "SELECT id, page_id, content, created_at, updated_at FROM blocks
             WHERE instr(content, ?1) > 0
               AND EXISTS (SELECT 1 FROM block_links WHERE block_id = blocks.id)",
        )?
        .query_map([BLOCK_BREAK], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (id, page_id, source, created, updated) in candidates {
        let records = MarkdownDocument::parse(&source).records(&source);
        if records.len() > 1 {
            let page = StoredPage::read(tx, page_id)?;
            let span = page.write_records(tx, page.single(id)?, &records, updated)?;
            for new_id in span.ids.into_iter().skip(1) {
                tx.execute(
                    "UPDATE blocks SET created_at=?1 WHERE id=?2",
                    params![created, new_id],
                )?;
            }
        }
    }
    Ok(())
}
