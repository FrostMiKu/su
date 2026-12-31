-- Existing pages can recover the latest edit still present in their content.
UPDATE pages SET last_edited_at = (
    SELECT MAX(updated_at) FROM blocks WHERE page_id = pages.id
) WHERE last_edited_at IS NULL;

-- Imported blocks carry their original timestamp. A reference alone does
-- not count as an edit to the page it points to.
CREATE TRIGGER IF NOT EXISTS page_edited_on_insert
AFTER INSERT ON blocks
BEGIN
    UPDATE pages SET last_edited_at = NEW.updated_at
    WHERE id = NEW.page_id AND (last_edited_at IS NULL OR last_edited_at < NEW.updated_at);
END;

-- Structural edits also count, including a move between two pages.
CREATE TRIGGER IF NOT EXISTS page_edited_on_change
AFTER UPDATE OF content, sort_order, page_id ON blocks
WHEN NEW.content <> OLD.content OR NEW.sort_order <> OLD.sort_order OR NEW.page_id <> OLD.page_id
BEGIN
    UPDATE pages SET last_edited_at = CAST(unixepoch('subsec') * 1000 AS INTEGER)
    WHERE id IN (OLD.page_id, NEW.page_id);
END;

CREATE TRIGGER IF NOT EXISTS page_edited_on_delete
AFTER DELETE ON blocks
BEGIN
    UPDATE pages SET last_edited_at = CAST(unixepoch('subsec') * 1000 AS INTEGER)
    WHERE id = OLD.page_id;
END;

CREATE TRIGGER IF NOT EXISTS page_edited_on_rename
AFTER UPDATE OF name ON pages WHEN NEW.name <> OLD.name
BEGIN
    UPDATE pages SET last_edited_at = CAST(unixepoch('subsec') * 1000 AS INTEGER)
    WHERE id = NEW.id;
END;
