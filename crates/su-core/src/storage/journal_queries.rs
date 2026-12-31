use rusqlite::params;

use crate::model::{Block, JournalPageBundle, Page, format_journal_day, today_journal_day};
use crate::refactor::RefactorError;
use crate::storage::{SuStorage, row_to_block};

impl SuStorage {
    /// Load the infinite-scroll Journal stream:
    /// Always guarantees today's date page at the top (even if empty), followed by active past
    /// journal pages (`journal_day <= today`) that have content or incoming backlinks.
    pub fn load_journal_stream(
        &mut self,
        limit_days: usize,
    ) -> Result<(Vec<JournalPageBundle>, bool), RefactorError> {
        let today = today_journal_day();
        let today_name = format_journal_day(today);
        let _ = self.ensure_page(&today_name, true)?;

        self.journal_window(today, true, limit_days)
    }

    /// Load older journal pages strictly before `before_day`.
    pub fn load_more_older_days(
        &self,
        before_day: i32,
        limit_days: usize,
    ) -> Result<(Vec<JournalPageBundle>, bool), RefactorError> {
        self.journal_window(before_day, false, limit_days)
    }

    fn journal_window(
        &self,
        boundary: i32,
        include_boundary: bool,
        limit_days: usize,
    ) -> Result<(Vec<JournalPageBundle>, bool), RefactorError> {
        // Only the initial window includes its boundary (today), even when empty.
        let fetch_limit = (limit_days + 1) as i64;
        let mut stmt = self.conn.prepare(
            "SELECT p.journal_day
             FROM page_documents p
             WHERE p.journal_day <= ?1
               AND (?2 OR p.journal_day < ?1)
               AND (p.journal_day = ?1 OR p.has_content
                    OR EXISTS (SELECT 1 FROM block_links l WHERE l.target_page_id = p.id))
             ORDER BY p.journal_day DESC
             LIMIT ?3",
        )?;
        let mut days: Vec<i32> = stmt
            .query_map(params![boundary, include_boundary, fetch_limit], |r| {
                r.get::<_, i32>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let has_more = days.len() > limit_days;
        if has_more {
            days.truncate(limit_days);
        }

        let mut bundles = Vec::with_capacity(days.len());
        for day in days {
            bundles.push(self.load_journal_day_bundle(day)?);
        }
        Ok((bundles, has_more))
    }

    /// Build a single `JournalPageBundle` (page metadata + own blocks + incoming backlinks).
    pub fn load_journal_day_bundle(
        &self,
        journal_day: i32,
    ) -> Result<JournalPageBundle, RefactorError> {
        let name = format_journal_day(journal_day);
        let backlinks = self.load_backlinks_for_page_name(&name)?;
        let page = self
            .find_page_by_name(&name)?
            .unwrap_or_else(|| Page::virtual_page(&name, backlinks.len()));

        let blocks = if page.id > 0 {
            self.load_blocks_for_page_id(page.id)?
        } else {
            Vec::new()
        };

        Ok(JournalPageBundle {
            page,
            blocks,
            backlinks,
        })
    }

    /// "On This Day" (往年今日): blocks written on earlier years' journal pages with the same MMDD.
    pub fn query_on_this_day(&self, focus_day: i32) -> Result<Vec<Block>, RefactorError> {
        let mmdd = focus_day % 10000;
        let mut stmt = self.conn.prepare(
            "SELECT b.id, b.page_id, p.name, p.journal_day, b.created_at, b.updated_at, b.content
             FROM blocks b
             INNER JOIN pages p ON p.id = b.page_id
             WHERE p.journal_day IS NOT NULL
               AND p.journal_day % 10000 = ?1
               AND p.journal_day < ?2
             ORDER BY p.journal_day DESC, b.created_at ASC",
        )?;
        let rows = stmt
            .query_map(params![mmdd, focus_day], row_to_block)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}
