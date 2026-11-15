-- Migration 0034: Drop premature image insert triggers in favor of explicit hydration enqueuing with priority inheritance
DROP TRIGGER IF EXISTS trg_shows_insert_image_job;
DROP TRIGGER IF EXISTS trg_details_insert_backdrop_job;
