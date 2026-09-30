-- Optimize shows_fts update trigger to fire ONLY when title or overview change.
-- Updating poster_cached, poster_url, or updated_at must NOT trigger expensive FTS5 delete/insert cycles.

DROP TRIGGER IF EXISTS shows_au;

CREATE TRIGGER IF NOT EXISTS shows_au AFTER UPDATE OF title, overview ON shows BEGIN
    DELETE FROM shows_fts WHERE id = old.id;
    INSERT INTO shows_fts(id, title, overview)
    VALUES (new.id, new.title, COALESCE(new.overview, ''));
END;
