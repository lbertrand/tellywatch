-- Migration 0016: Watchlist, seasons, episodes, and watch history schema

-- 1. Watchlist table
CREATE TABLE IF NOT EXISTS watchlist (
    show_id TEXT PRIMARY KEY REFERENCES shows(id) ON DELETE CASCADE,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- 2. Seasons table
CREATE TABLE IF NOT EXISTS seasons (
    show_id TEXT NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    episode_count INTEGER NOT NULL DEFAULT 0,
    name TEXT NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (show_id, season_number)
);

-- 3. Episodes table
CREATE TABLE IF NOT EXISTS episodes (
    show_id TEXT NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    episode_number INTEGER NOT NULL,
    name TEXT NOT NULL,
    air_date TEXT,
    overview TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (show_id, season_number, episode_number),
    FOREIGN KEY (show_id, season_number) REFERENCES seasons(show_id, season_number) ON DELETE CASCADE
);

-- 4. User watch history table
CREATE TABLE IF NOT EXISTS user_watch_history (
    show_id TEXT NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    episode_number INTEGER NOT NULL,
    watched_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (show_id, season_number, episode_number),
    FOREIGN KEY (show_id, season_number, episode_number) REFERENCES episodes(show_id, season_number, episode_number) ON DELETE CASCADE
);

-- 5. Add episodes_status column to shows (0 = Pending, 1 = InProgress, 2 = Completed, 3 = Unavailable)
ALTER TABLE shows ADD COLUMN episodes_status INTEGER NOT NULL DEFAULT 0;

-- 6. Composite pacing index for episodes worker queries
CREATE INDEX IF NOT EXISTS idx_shows_episodes_pacing ON shows(episodes_status, popularity DESC);
