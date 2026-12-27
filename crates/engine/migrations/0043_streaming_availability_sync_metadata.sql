-- Migration 0043: Streaming Availability (Movie of the Night) upcoming drops & sync metadata

CREATE TABLE IF NOT EXISTS streaming_upcoming_drops (
    id TEXT PRIMARY KEY,
    show_id TEXT REFERENCES shows(id) ON DELETE SET NULL,
    tmdb_id TEXT,
    imdb_id TEXT,
    show_title TEXT NOT NULL,
    episode_title TEXT NOT NULL,
    season_number INTEGER NOT NULL,
    episode_number INTEGER NOT NULL,
    air_date TEXT NOT NULL,
    provider_id TEXT NOT NULL REFERENCES all_providers(id) ON DELETE CASCADE,
    service_name TEXT NOT NULL,
    is_free_to_air INTEGER NOT NULL DEFAULT 0,
    deep_link TEXT,
    poster_url TEXT,
    fetched_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_streaming_upcoming_drops_air_date
    ON streaming_upcoming_drops(air_date);
CREATE INDEX IF NOT EXISTS idx_streaming_upcoming_drops_show_id
    ON streaming_upcoming_drops(show_id);
CREATE INDEX IF NOT EXISTS idx_streaming_upcoming_drops_provider
    ON streaming_upcoming_drops(provider_id);

CREATE TABLE IF NOT EXISTS streaming_availability_sync_metadata (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    region TEXT NOT NULL DEFAULT 'GB',
    last_synced_at TEXT NOT NULL,
    item_count INTEGER NOT NULL DEFAULT 0
);
