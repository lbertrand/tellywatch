-- Migration 0037: UK XMLTV EPG programmes, sync metadata, and TMDB watch provider cache

-- 1. Cached UK linear EPG programme entries (e.g. Sky One, Sky Showcase, Sky Max, etc.)
CREATE TABLE IF NOT EXISTS epg_programmes (
    id TEXT PRIMARY KEY,
    channel_id TEXT NOT NULL,
    channel_name TEXT NOT NULL,
    provider_id TEXT NOT NULL,
    title TEXT NOT NULL,
    normalized_title TEXT NOT NULL,
    sub_title TEXT,
    season_number INTEGER,
    episode_number INTEGER,
    start_utc TEXT NOT NULL,
    stop_utc TEXT NOT NULL,
    uk_air_date TEXT NOT NULL,
    uk_air_time TEXT NOT NULL,
    description TEXT,
    fetched_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_epg_programmes_norm_title ON epg_programmes(normalized_title);
CREATE INDEX IF NOT EXISTS idx_epg_programmes_uk_date_time ON epg_programmes(uk_air_date, uk_air_time);
CREATE INDEX IF NOT EXISTS idx_epg_programmes_channel_name ON epg_programmes(channel_name);

-- 2. Single-row metadata tracking the last UK XMLTV EPG feed sync
CREATE TABLE IF NOT EXISTS epg_sync_metadata (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    source_url TEXT NOT NULL,
    last_synced_at TEXT NOT NULL,
    programme_count INTEGER NOT NULL DEFAULT 0
);

-- 3. 24-hour cache for TMDB /3/tv/{id}/watch/providers and /season/{s}/watch/providers
CREATE TABLE IF NOT EXISTS show_watch_provider_cache (
    show_id TEXT NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL DEFAULT -1,
    region TEXT NOT NULL DEFAULT 'GB',
    provider_ids TEXT NOT NULL DEFAULT '[]',
    raw_provider_names TEXT NOT NULL DEFAULT '[]',
    fetched_at TEXT NOT NULL,
    PRIMARY KEY (show_id, season_number, region)
);

CREATE INDEX IF NOT EXISTS idx_show_watch_provider_cache_lookup
    ON show_watch_provider_cache(show_id, region);
