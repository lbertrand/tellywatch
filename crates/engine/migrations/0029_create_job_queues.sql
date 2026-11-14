-- 0029_create_job_queues.sql
-- Persistent job queues and season-level watch providers for TMDB hydration and image caching

-- 1. TMDB API Job Queue
CREATE TABLE IF NOT EXISTS tmdb_jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    priority INTEGER NOT NULL DEFAULT 1,
    popularity REAL NOT NULL DEFAULT 0.0,
    job_type TEXT NOT NULL,
    show_id TEXT NOT NULL,
    season_number INTEGER NOT NULL DEFAULT -1,
    status INTEGER NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    locked_until DATETIME,
    scheduled_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(job_type, show_id, season_number)
);

CREATE INDEX IF NOT EXISTS idx_tmdb_jobs_queue 
ON tmdb_jobs(status, scheduled_at, priority DESC, popularity DESC, id ASC);

CREATE INDEX IF NOT EXISTS idx_tmdb_jobs_lookup 
ON tmdb_jobs(show_id, status);

CREATE INDEX IF NOT EXISTS idx_tmdb_jobs_pending
ON tmdb_jobs(status, job_type);

-- 2. Image Cache Job Queue
CREATE TABLE IF NOT EXISTS image_jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    priority INTEGER NOT NULL DEFAULT 1,
    show_id TEXT NOT NULL,
    image_type TEXT NOT NULL,
    image_url TEXT NOT NULL,
    status INTEGER NOT NULL DEFAULT 0,
    attempts INTEGER NOT NULL DEFAULT 0,
    locked_until DATETIME,
    scheduled_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(show_id, image_type, image_url)
);

CREATE INDEX IF NOT EXISTS idx_image_jobs_queue 
ON image_jobs(status, scheduled_at, priority DESC, id ASC);

CREATE INDEX IF NOT EXISTS idx_image_jobs_lookup 
ON image_jobs(show_id, status);

-- 3. Season-Level Watch Providers
CREATE TABLE IF NOT EXISTS season_providers (
    show_id TEXT NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
    season_number INTEGER NOT NULL,
    provider_id TEXT NOT NULL REFERENCES all_providers(id) ON DELETE CASCADE,
    provider_name TEXT NOT NULL,
    url TEXT NOT NULL,
    region TEXT NOT NULL DEFAULT 'GB',
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (show_id, season_number, provider_id, region)
);

CREATE INDEX IF NOT EXISTS idx_season_providers_show_season 
ON season_providers(show_id, season_number);
