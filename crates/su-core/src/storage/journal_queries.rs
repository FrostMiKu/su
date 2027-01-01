use rusqlite::params;

use crate::model::{Block, JournalPageBundle, Page, format_journal_day, today_journal_day};
use crate::refactor::RefactorError;
use crate::storage::{SuStorage, row_to_block};

impl SuStorage {
    /// Today's slot is editable even while its page is virtual.
    pub fn load_journal_stream(
        &self,
        limit_days: usize,
    ) -> Result<(Vec<JournalPageBundle>, bool), RefactorError> {
        let Some(older_limit) = limit_days.checked_sub(1) else {
            return Ok((Vec::new(), true));
        };
        let today = today_journal_day();
        let (mut days, has_more) = self.load_more_older_days(today, older_limit)?;
        days.insert(0, self.load_journal_day_bundle(today)?);
        Ok((days, has_more))
    }

    /// Every stored date before the pagination boundary belongs in the journal.
    pub fn load_more_older_days(
        &self,
        before_day: i32,
        limit_days: usize,
    ) -> Result<(Vec<JournalPageBundle>, bool), RefactorError> {
        let mut stmt = self.conn.prepare(
            "SELECT journal_day FROM pages
             WHERE journal_day < ?1
             ORDER BY journal_day DESC",
        )?;
        let mut dates = stmt.query_map([before_day], |r| r.get::<_, i32>(0))?;
        let days = dates
            .by_ref()
            .take(limit_days)
            .map(|day| self.load_journal_day_bundle(day?))
            .collect::<Result<_, RefactorError>>()?;
        let has_more = dates.next().transpose()?.is_some();
        Ok((days, has_more))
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
