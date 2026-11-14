-- Migration 0032: Queue unhydrated catalog shows into tmdb_jobs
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
    1 AS priority,
    COALESCE(s.popularity, 0.0) AS popularity,
    'show' AS job_type,
    s.id AS show_id,
    -1 AS season_number,
    0 AS status,
    CURRENT_TIMESTAMP AS scheduled_at
FROM shows s
WHERE s.id NOT IN (SELECT show_id FROM show_details)
  AND (s.overview IS NULL OR s.overview != 'none');
