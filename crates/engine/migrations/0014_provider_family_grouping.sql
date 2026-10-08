-- 0014_provider_family_grouping.sql
-- Schema migration for dual-layer provider storage preserving raw provider variants and canonical groups.

-- 1. Extend provider_external_ids with raw_name and display_priority
ALTER TABLE provider_external_ids ADD COLUMN raw_name TEXT;
ALTER TABLE provider_external_ids ADD COLUMN display_priority INTEGER;

-- 2. Extend all_providers with aggregated display_priority
ALTER TABLE all_providers ADD COLUMN display_priority INTEGER DEFAULT 100;

-- 3. Populate pre-seeded UK broadcasters and streaming services with display priority (< 50)
UPDATE all_providers SET display_priority = 1 WHERE id = 'bbc_iplayer';
UPDATE all_providers SET display_priority = 2 WHERE id = 'itvx';
UPDATE all_providers SET display_priority = 3 WHERE id = 'channel4';
UPDATE all_providers SET display_priority = 4 WHERE id = 'sky_tv';
UPDATE all_providers SET display_priority = 5 WHERE id = 'netflix_uk';
UPDATE all_providers SET display_priority = 6 WHERE id = 'disney_plus_uk';
UPDATE all_providers SET display_priority = 7 WHERE id = 'apple_tv_plus';
UPDATE all_providers SET display_priority = 8 WHERE id = 'prime_video_uk';
UPDATE all_providers SET display_priority = 9 WHERE id = 'now_tv';
UPDATE all_providers SET display_priority = 10 WHERE id = 'paramount_plus';

-- 4. Backfill raw names and priorities for existing pre-seeded external IDs
UPDATE provider_external_ids SET raw_name = 'BBC iPlayer', display_priority = 1 WHERE provider_id = 'bbc_iplayer' AND source = 'tmdb' AND external_id = '38';
UPDATE provider_external_ids SET raw_name = 'ITVX', display_priority = 2 WHERE provider_id = 'itvx' AND source = 'tmdb' AND external_id = '41';
UPDATE provider_external_ids SET raw_name = 'Channel 4', display_priority = 3 WHERE provider_id = 'channel4' AND source = 'tmdb' AND external_id = '103';
UPDATE provider_external_ids SET raw_name = 'BBC One', display_priority = 1 WHERE provider_id = 'bbc_iplayer' AND source = 'tvmaze' AND external_id = '12';
