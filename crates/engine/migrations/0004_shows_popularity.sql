-- Migration 0004: Add popularity column and descending index to shows table

ALTER TABLE shows ADD COLUMN popularity REAL;

CREATE INDEX IF NOT EXISTS idx_shows_popularity_desc ON shows(popularity DESC);
