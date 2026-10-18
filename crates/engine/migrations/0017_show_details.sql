-- Migration 0017: Rich show details, videos, UK streaming provider deep links, and priority pacing columns

-- 1. Rich show details table
CREATE TABLE IF NOT EXISTS show_details (
    show_id TEXT PRIMARY KEY REFERENCES shows(id) ON DELETE CASCADE,
    backdrop_url TEXT,
    tagline TEXT,
    status TEXT,
    bbfc_rating TEXT,
    genres TEXT NOT NULL DEFAULT '[]',
    episode_run_time INTEGER,
    vote_average REAL,
    next_episode_to_air TEXT,
    next_episode_season INTEGER,
    next_episode_number INTEGER,
    next_episode_name TEXT,
    next_episode_air_date TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- 2. Show trailer/video metadata table
CREATE TABLE IF NOT EXISTS show_videos (
    show_id TEXT NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    site TEXT NOT NULL DEFAULT 'YouTube',
    name TEXT NOT NULL DEFAULT '',
    video_type TEXT NOT NULL DEFAULT 'Trailer',
    official INTEGER NOT NULL DEFAULT 0,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (show_id, key)
);

-- 3. Show streaming provider deep links table
CREATE TABLE IF NOT EXISTS show_providers (
    show_id TEXT NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    provider_id TEXT NOT NULL,
    provider_name TEXT NOT NULL DEFAULT '',
    icon_slug TEXT,
    url TEXT NOT NULL DEFAULT '',
    region TEXT NOT NULL DEFAULT 'GB',
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (show_id, provider_id)
);

-- 4. Add priority, needs_update, and last_attempted_at columns to shows
ALTER TABLE shows ADD COLUMN priority INTEGER NOT NULL DEFAULT 0;
ALTER TABLE shows ADD COLUMN needs_update INTEGER NOT NULL DEFAULT 0;
ALTER TABLE shows ADD COLUMN last_attempted_at DATETIME;

-- 5. Composite pacing index on shows(priority DESC, popularity DESC)
CREATE INDEX IF NOT EXISTS idx_shows_priority_pacing ON shows(priority DESC, popularity DESC);
