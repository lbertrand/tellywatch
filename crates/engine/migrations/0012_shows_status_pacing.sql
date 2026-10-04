-- Migration 0012: Align worker status columns and add composite pacing indexes.
-- poster_status is tri-state: 0 = remote URL fallback, 1 = locally cached, 2 = no poster available.
-- shows_au fires only on UPDATE OF title, overview (migration 0009), so status updates never touch FTS.

ALTER TABLE shows RENAME COLUMN metadata_cached TO metadata_status;
ALTER TABLE shows RENAME COLUMN poster_cached TO poster_status;

DROP INDEX IF EXISTS idx_shows_metadata_cached;
DROP INDEX IF EXISTS idx_shows_poster_cached;

CREATE INDEX IF NOT EXISTS idx_shows_metadata_status ON shows(metadata_status, popularity DESC);
CREATE INDEX IF NOT EXISTS idx_shows_poster_status ON shows(poster_status, popularity DESC);
