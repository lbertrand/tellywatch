-- Shows and FTS5 catalog schema migration

CREATE TABLE IF NOT EXISTS shows (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    release_year INTEGER,
    overview TEXT,
    poster_url TEXT,
    provider_ids TEXT NOT NULL DEFAULT '[]', -- JSON array of provider ID strings
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE VIRTUAL TABLE IF NOT EXISTS shows_fts USING fts5(
    id UNINDEXED,
    title,
    overview,
    tokenize = 'porter unicode61'
);

-- Triggers to keep shows_fts in sync with shows table
CREATE TRIGGER IF NOT EXISTS shows_ai AFTER INSERT ON shows BEGIN
    INSERT INTO shows_fts(id, title, overview)
    VALUES (new.id, new.title, COALESCE(new.overview, ''));
END;

CREATE TRIGGER IF NOT EXISTS shows_ad AFTER DELETE ON shows BEGIN
    DELETE FROM shows_fts WHERE id = old.id;
END;

CREATE TRIGGER IF NOT EXISTS shows_au AFTER UPDATE ON shows BEGIN
    DELETE FROM shows_fts WHERE id = old.id;
    INSERT INTO shows_fts(id, title, overview)
    VALUES (new.id, new.title, COALESCE(new.overview, ''));
END;

-- Catalog synchronization metadata table
CREATE TABLE IF NOT EXISTS catalog_sync_metadata (
    id INTEGER PRIMARY KEY CHECK (id = 1), -- Single-row singleton table
    last_synced_at TEXT NOT NULL,
    outcome TEXT NOT NULL, -- JSON or string serialized outcome
    total_synced INTEGER NOT NULL DEFAULT 0,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
