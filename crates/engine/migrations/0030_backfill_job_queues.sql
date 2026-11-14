-- 0030_backfill_job_queues.sql
-- Backfill existing catalog shows into persistent tmdb_jobs and image_jobs, and establish automated triggers

-- 1. Backfill all unhydrated, missing episodes, or delta-stale shows into tmdb_jobs
INSERT OR IGNORE INTO tmdb_jobs (
    priority,
    popularity,
    job_type,
    show_id,
    season_number,
    status,
    scheduled_at
)
SELECT 
    CASE 
        WHEN s.needs_update = 1 THEN 10 
        ELSE 1 
    END AS priority,
    COALESCE(s.popularity, 0.0) AS popularity,
    'show' AS job_type,
    s.id AS show_id,
    -1 AS season_number,
    0 AS status,
    CURRENT_TIMESTAMP AS scheduled_at
FROM shows s
WHERE (s.metadata_status = 0 OR s.episodes_status = 0 OR s.needs_update = 1)
  AND s.metadata_status != 2;

-- 2. Backfill uncached posters into image_jobs
INSERT OR IGNORE INTO image_jobs (
    priority,
    show_id,
    image_type,
    image_url,
    status,
    scheduled_at
)
SELECT 
    1 AS priority,
    s.id AS show_id,
    'poster' AS image_type,
    s.poster_url AS image_url,
    0 AS status,
    CURRENT_TIMESTAMP AS scheduled_at
FROM shows s
WHERE s.poster_url IS NOT NULL 
  AND s.poster_url != ''
  AND s.poster_status = 0;

-- 3. Backfill uncached backdrops into image_jobs
INSERT OR IGNORE INTO image_jobs (
    priority,
    show_id,
    image_type,
    image_url,
    status,
    scheduled_at
)
SELECT 
    1 AS priority,
    d.show_id AS show_id,
    'backdrop' AS image_type,
    d.backdrop_url AS image_url,
    0 AS status,
    CURRENT_TIMESTAMP AS scheduled_at
FROM show_details d
WHERE d.backdrop_url IS NOT NULL 
  AND d.backdrop_url != ''
  AND d.backdrop_status = 0;

-- 4. Triggers to ensure newly inserted unhydrated shows are queued immediately
CREATE TRIGGER IF NOT EXISTS trg_shows_insert_tmdb_job
AFTER INSERT ON shows
WHEN new.metadata_status = 0
BEGIN
    INSERT OR IGNORE INTO tmdb_jobs (priority, popularity, job_type, show_id, season_number, status, scheduled_at)
    VALUES (1, COALESCE(new.popularity, 0.0), 'show', new.id, -1, 0, CURRENT_TIMESTAMP);
END;

-- 5. Trigger to ensure shows marked with needs_update = 1 are queued / prioritized
CREATE TRIGGER IF NOT EXISTS trg_shows_update_needs_update
AFTER UPDATE OF needs_update ON shows
WHEN new.needs_update = 1
BEGIN
    INSERT INTO tmdb_jobs (priority, popularity, job_type, show_id, season_number, status, scheduled_at)
    VALUES (10, COALESCE(new.popularity, 0.0), 'show', new.id, -1, 0, CURRENT_TIMESTAMP)
    ON CONFLICT(job_type, show_id, season_number) DO UPDATE SET
        priority = MAX(tmdb_jobs.priority, 10),
        status = CASE WHEN tmdb_jobs.status = 2 THEN 0 ELSE tmdb_jobs.status END,
        scheduled_at = CURRENT_TIMESTAMP;
END;

-- 6. Trigger for newly inserted uncached posters
CREATE TRIGGER IF NOT EXISTS trg_shows_insert_image_job
AFTER INSERT ON shows
WHEN new.poster_url IS NOT NULL AND new.poster_url != '' AND new.poster_status = 0
BEGIN
    INSERT OR IGNORE INTO image_jobs (priority, show_id, image_type, image_url, status, scheduled_at)
    VALUES (1, new.id, 'poster', new.poster_url, 0, CURRENT_TIMESTAMP);
END;

-- 7. Trigger for newly inserted uncached backdrops
CREATE TRIGGER IF NOT EXISTS trg_details_insert_backdrop_job
AFTER INSERT ON show_details
WHEN new.backdrop_url IS NOT NULL AND new.backdrop_url != '' AND new.backdrop_status = 0
BEGIN
    INSERT OR IGNORE INTO image_jobs (priority, show_id, image_type, image_url, status, scheduled_at)
    VALUES (1, new.show_id, 'backdrop', new.backdrop_url, 0, CURRENT_TIMESTAMP);
END;
