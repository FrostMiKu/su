use rusqlite::params;

use crate::model::{
    Block, DaySummary, JournalPageBundle, Page, format_journal_day, today_journal_day,
};
use crate::refactor::RefactorError;
use crate::storage::{SuStorage, row_to_block};

impl SuStorage {
    /// Load the infinite-scroll Journal stream:
    /// Always guarantees today's date page at the top (even if empty), followed by active past
    /// journal pages (`journal_day <= today`) that have either own blocks or incoming backlinks.
    pub fn load_journal_stream(
        &mut self,
        limit_days: usize,
    ) -> Result<(Vec<JournalPageBundle>, bool), RefactorError> {
        let today = today_journal_day();
        let today_name = format_journal_day(today);
        let _ = self.ensure_page(&today_name, true)?;

        let fetch_limit = (limit_days + 1) as i64;
        let mut stmt = self.conn.prepare(
            "SELECT p.journal_day
             FROM pages p
             WHERE p.journal_day IS NOT NULL
               AND p.journal_day <= ?1
               AND (
                   p.journal_day = ?1
                   OR EXISTS (SELECT 1 FROM blocks b WHERE b.page_id = p.id)
                   OR EXISTS (SELECT 1 FROM block_links l WHERE l.target_page_id = p.id)
               )
             ORDER BY p.journal_day DESC
             LIMIT ?2",
        )?;
        let mut days: Vec<i32> = stmt
            .query_map(params![today, fetch_limit], |r| r.get::<_, i32>(0))?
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

    /// Load older journal pages strictly before `before_day`.
    pub fn load_more_older_days(
        &self,
        before_day: i32,
        limit_days: usize,
    ) -> Result<(Vec<JournalPageBundle>, bool), RefactorError> {
        let fetch_limit = (limit_days + 1) as i64;
        let mut stmt = self.conn.prepare(
            "SELECT p.journal_day
             FROM pages p
             WHERE p.journal_day IS NOT NULL
               AND p.journal_day < ?1
               AND (
                   EXISTS (SELECT 1 FROM blocks b WHERE b.page_id = p.id)
                   OR EXISTS (SELECT 1 FROM block_links l WHERE l.target_page_id = p.id)
               )
             ORDER BY p.journal_day DESC
             LIMIT ?2",
        )?;
        let mut days: Vec<i32> = stmt
            .query_map(params![before_day, fetch_limit], |r| r.get::<_, i32>(0))?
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
        let page = self.find_page_by_name(&name)?.unwrap_or(Page {
            id: 0,
            name: name.clone(),
            journal_day: Some(journal_day),
            is_explicit: false,
            pinned: false,
            created_at: 0,
            aliases: Vec::new(),
            block_count: 0,
            backlink_count: 0,
            has_wikilink: false,
            has_hashtag: false,
        });

        let blocks = if page.id > 0 {
            self.load_blocks_for_page_id(page.id)?
        } else {
            Vec::new()
        };

        let backlinks = self.load_backlinks_for_page_name(&name)?;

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

    /// Active journal days (including future scheduled dates referenced via `[[YYYY-MM-DD]]`).
    pub fn list_active_days(&self, limit: usize) -> Result<Vec<DaySummary>, RefactorError> {
        let mut stmt = self.conn.prepare(
            "SELECT p.journal_day, p.name,
                    (SELECT COUNT(*) FROM blocks b WHERE b.page_id = p.id) as blk_cnt,
                    (SELECT COUNT(DISTINCT l.block_id) FROM block_links l WHERE l.target_page_id = p.id) as bl_cnt
             FROM pages p
             WHERE p.journal_day IS NOT NULL
               AND (
                   EXISTS (SELECT 1 FROM blocks b WHERE b.page_id = p.id)
                   OR EXISTS (SELECT 1 FROM block_links l WHERE l.target_page_id = p.id)
               )
             ORDER BY p.journal_day DESC
             LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(DaySummary {
                    journal_day: row.get(0)?,
                    page_name: row.get(1)?,
                    block_count: row.get::<_, i64>(2)? as usize,
                    backlink_count: row.get::<_, i64>(3)? as usize,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}
