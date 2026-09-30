-- Migration 0007: Add index for poster_cached and popularity

CREATE INDEX IF NOT EXISTS idx_shows_poster_cached ON shows(poster_cached, popularity DESC);
