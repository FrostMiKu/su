use super::SuStorage;
use crate::model::{GraphLink, GraphPage, PageGraph};
use crate::refactor::RefactorError;

impl SuStorage {
    pub fn load_graph(&mut self) -> Result<PageGraph, RefactorError> {
        let tx = self.conn.transaction()?;
        let pages = tx
            .prepare(
                "SELECT id, name, journal_day IS NOT NULL, is_explicit FROM pages ORDER BY id",
            )?
            .query_map([], |row| {
                Ok(GraphPage {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    is_journal: row.get(2)?,
                    is_explicit: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        // Use the same resolved page IDs as backlinks, including aliases and tags.
        let links = tx
            .prepare(
                "SELECT MIN(b.page_id, l.target_page_id), MAX(b.page_id, l.target_page_id),
                        COUNT(*) FILTER (WHERE b.page_id < l.target_page_id),
                        COUNT(*) FILTER (WHERE b.page_id > l.target_page_id)
                 FROM block_links l JOIN blocks b ON b.id = l.block_id
                 WHERE b.page_id != l.target_page_id
                 GROUP BY 1, 2 ORDER BY 1, 2",
            )?
            .query_map([], |row| {
                Ok(GraphLink {
                    a: row.get(0)?,
                    b: row.get(1)?,
                    a_to_b: row.get(2)?,
                    b_to_a: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        tx.commit()?;
        Ok(PageGraph { pages, links })
    }
}
