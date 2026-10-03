-- Migration 0011: Add metadata_cached flag and external IDs to shows table, and network_name & show_id to schedule_items

ALTER TABLE shows ADD COLUMN metadata_cached INTEGER NOT NULL DEFAULT 0;
CREATE INDEX IF NOT EXISTS idx_shows_metadata_cached ON shows(metadata_cached);

UPDATE shows SET metadata_cached = 1 WHERE overview IS NOT NULL AND overview != '';

ALTER TABLE shows ADD COLUMN imdb_id TEXT;
ALTER TABLE shows ADD COLUMN tvdb_id TEXT;
CREATE INDEX IF NOT EXISTS idx_shows_imdb_id ON shows(imdb_id);

ALTER TABLE schedule_items ADD COLUMN network_name TEXT;
ALTER TABLE schedule_items ADD COLUMN show_id TEXT;
