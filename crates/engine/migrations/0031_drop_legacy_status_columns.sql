-- Migration 0031: Drop legacy in-table status columns and pacing indexes, migrating to job queues
-- 1. Drop triggers that reference the columns to be dropped
DROP TRIGGER IF EXISTS trg_shows_insert_tmdb_job;
DROP TRIGGER IF EXISTS trg_shows_update_needs_update;
DROP TRIGGER IF EXISTS trg_shows_insert_image_job;
DROP TRIGGER IF EXISTS trg_details_insert_backdrop_job;

-- 2. Drop obsolete pacing indexes
DROP INDEX IF EXISTS idx_shows_metadata_status;
DROP INDEX IF EXISTS idx_shows_poster_status;
DROP INDEX IF EXISTS idx_shows_episodes_pacing;
DROP INDEX IF EXISTS idx_shows_needs_update;
DROP INDEX IF EXISTS idx_shows_priority_pacing;
DROP INDEX IF EXISTS idx_show_details_backdrop_pacing;

-- 3. Drop legacy status columns from shows
ALTER TABLE shows DROP COLUMN metadata_status;
ALTER TABLE shows DROP COLUMN episodes_status;
ALTER TABLE shows DROP COLUMN poster_status;
ALTER TABLE shows DROP COLUMN needs_update;
ALTER TABLE shows DROP COLUMN priority;
ALTER TABLE shows DROP COLUMN last_attempted_at;

-- 4. Drop legacy status columns from show_details
ALTER TABLE show_details DROP COLUMN backdrop_status;

-- 5. Recreate queue triggers without legacy status conditions
CREATE TRIGGER IF NOT EXISTS trg_shows_insert_tmdb_job
AFTER INSERT ON shows
BEGIN
    INSERT OR IGNORE INTO tmdb_jobs (priority, popularity, job_type, show_id, season_number, status, scheduled_at)
    VALUES (1, COALESCE(new.popularity, 0.0), 'show', new.id, -1, 0, CURRENT_TIMESTAMP);
END;

CREATE TRIGGER IF NOT EXISTS trg_shows_insert_image_job
AFTER INSERT ON shows
WHEN new.poster_url IS NOT NULL AND new.poster_url != '' AND new.poster_url != 'none'
BEGIN
    INSERT OR IGNORE INTO image_jobs (priority, show_id, image_type, image_url, status, scheduled_at)
    VALUES (1, new.id, 'poster', new.poster_url, 0, CURRENT_TIMESTAMP);
END;

CREATE TRIGGER IF NOT EXISTS trg_details_insert_backdrop_job
AFTER INSERT ON show_details
WHEN new.backdrop_url IS NOT NULL AND new.backdrop_url != '' AND new.backdrop_url != 'none'
BEGIN
    INSERT OR IGNORE INTO image_jobs (priority, show_id, image_type, image_url, status, scheduled_at)
    VALUES (1, new.show_id, 'backdrop', new.backdrop_url, 0, CURRENT_TIMESTAMP);
END;
