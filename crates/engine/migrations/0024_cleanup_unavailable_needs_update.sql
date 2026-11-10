-- Migration 0024: Clean up needs_update for unavailable shows
-- Shows marked as unavailable (metadata_status = 2) cannot be hydrated from TMDB.
UPDATE shows SET needs_update = 0 WHERE metadata_status = 2 AND needs_update = 1;
