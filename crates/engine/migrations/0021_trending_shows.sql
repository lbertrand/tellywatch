-- Migration 0021: Trending shows cache table

CREATE TABLE IF NOT EXISTS trending_shows (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    poster_url TEXT,
    backdrop_url TEXT,
    provider_ids TEXT NOT NULL DEFAULT '[]',
    popularity REAL,
    overview TEXT,
    rank INTEGER NOT NULL,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_trending_shows_rank ON trending_shows(rank ASC);
