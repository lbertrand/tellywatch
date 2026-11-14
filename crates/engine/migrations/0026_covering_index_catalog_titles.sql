-- Migration 0026: Covering index for delta-diffing catalog titles during TMDB daily synchronization
CREATE INDEX IF NOT EXISTS idx_shows_id_titles ON shows(id, original_title, title);
