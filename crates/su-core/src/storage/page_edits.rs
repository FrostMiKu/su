use rusqlite::{Connection, TransactionBehavior};

pub(super) fn migrate(conn: &mut Connection, version: i64) -> rusqlite::Result<()> {
    // Suspend cascading deletes while staging page rows. This setting must
    // change outside the transaction and applies only to this connection.
    conn.pragma_update(None, "foreign_keys", false)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if version == 3 {
        tx.execute_batch("ALTER TABLE pages RENAME COLUMN last_edited_at TO updated_at;")?;
    }
    let required: bool = tx.query_row(
        "SELECT [notnull] FROM pragma_table_info('pages') WHERE name = 'updated_at'",
        [],
        |row| row.get(0),
    )?;
    if !required {
        if version < 3 {
            // Older databases recorded edit times only on blocks.
            tx.execute_batch(
                "UPDATE pages SET updated_at = (
                     SELECT MAX(updated_at) FROM blocks WHERE page_id = pages.id
                 ) WHERE updated_at IS NULL;",
            )?;
        }
        // SQLite can add a required column without a constant default to an
        // empty table. Reusing the table preserves its indexes and ID sequence.
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS page_edited_on_insert;
             DROP TRIGGER IF EXISTS page_edited_on_change;
             DROP TRIGGER IF EXISTS page_edited_on_delete;
             DROP TRIGGER IF EXISTS page_edited_on_rename;

             CREATE TEMP TABLE saved_pages AS
             SELECT id, name, journal_day, is_explicit, pinned, created_at,
                    COALESCE(updated_at, created_at) AS updated_at
             FROM pages;
             DELETE FROM pages;
             ALTER TABLE pages DROP COLUMN updated_at;
             ALTER TABLE pages ADD COLUMN updated_at INTEGER NOT NULL;
             INSERT INTO pages (id, name, journal_day, is_explicit, pinned, created_at, updated_at)
             SELECT * FROM saved_pages;
             DROP TABLE saved_pages;",
        )?;
    }
    tx.execute_batch(include_str!("page_edits.sql"))?;
    tx.pragma_update(None, "user_version", 4)?;
    tx.commit()?;
    conn.pragma_update(None, "foreign_keys", true)
}
