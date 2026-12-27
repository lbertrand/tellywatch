CREATE TABLE IF NOT EXISTS ignored_shows (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    show_id TEXT,
    normalized_title TEXT NOT NULL,
    title TEXT NOT NULL,
    poster_url TEXT,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_ignored_shows_normalized_title
    ON ignored_shows(normalized_title);
CREATE INDEX IF NOT EXISTS idx_ignored_shows_show_id
    ON ignored_shows(show_id);
