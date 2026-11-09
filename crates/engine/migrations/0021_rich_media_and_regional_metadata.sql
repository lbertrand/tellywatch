-- Migration 0021: Rich media and regional origin metadata
-- Additive columns for dual-title search, origin metadata, and rich episode/season media

-- 1. Extend shows with original title and origin metadata
ALTER TABLE shows ADD COLUMN original_title TEXT;
ALTER TABLE shows ADD COLUMN origin_country TEXT;
ALTER TABLE shows ADD COLUMN original_network TEXT;

-- 2. Extend show_details with origin metadata
ALTER TABLE show_details ADD COLUMN original_title TEXT;
ALTER TABLE show_details ADD COLUMN origin_country TEXT;
ALTER TABLE show_details ADD COLUMN original_network TEXT;

-- 3. Extend seasons with poster URL and overview
ALTER TABLE seasons ADD COLUMN poster_url TEXT;
ALTER TABLE seasons ADD COLUMN overview TEXT;

-- 4. Extend episodes with still path and runtime
ALTER TABLE episodes ADD COLUMN still_path TEXT;
ALTER TABLE episodes ADD COLUMN runtime INTEGER;

-- 5. Rebuild shows_fts to index both localized title and original_title
DROP TRIGGER IF EXISTS shows_au;
DROP TRIGGER IF EXISTS shows_ai;
DROP TRIGGER IF EXISTS shows_ad;
DROP TABLE IF EXISTS shows_fts;

CREATE VIRTUAL TABLE IF NOT EXISTS shows_fts USING fts5(
    id UNINDEXED,
    title,
    original_title,
    overview,
    tokenize = 'porter unicode61'
);

INSERT INTO shows_fts(rowid, id, title, original_title, overview)
SELECT rowid, id, title, COALESCE(original_title, ''), COALESCE(overview, '') FROM shows;

CREATE TRIGGER IF NOT EXISTS shows_ai AFTER INSERT ON shows BEGIN
    INSERT INTO shows_fts(rowid, id, title, original_title, overview)
    VALUES (new.rowid, new.id, new.title, COALESCE(new.original_title, ''), COALESCE(new.overview, ''));
END;

CREATE TRIGGER IF NOT EXISTS shows_ad AFTER DELETE ON shows BEGIN
    DELETE FROM shows_fts WHERE rowid = old.rowid;
END;

CREATE TRIGGER IF NOT EXISTS shows_au AFTER UPDATE OF title, original_title, overview ON shows BEGIN
    DELETE FROM shows_fts WHERE rowid = old.rowid;
    INSERT INTO shows_fts(rowid, id, title, original_title, overview)
    VALUES (new.rowid, new.id, new.title, COALESCE(new.original_title, ''), COALESCE(new.overview, ''));
END;

-- 6. Flag existing catalog shows for background hydration refresh
UPDATE shows SET metadata_status = 0, needs_update = 1;
