-- Migration 0041:
-- 1. Re-home national_geographic_wild -> disney_plus_uk across all provider-referencing tables.
-- 2. Purge mislinked TVMaze schedule_items whose show_id points to a homonym whose
--    providers don't match schedule_items.provider_id so DailySyncService re-links
--    them cleanly on startup (e.g. "The Day" 2018 BE -> 2026 US Paramount+).

UPDATE provider_external_ids
SET provider_id = 'disney_plus_uk'
WHERE provider_id = 'national_geographic_wild';

INSERT OR IGNORE INTO provider_regions (provider_id, region)
SELECT 'disney_plus_uk', region
FROM provider_regions
WHERE provider_id = 'national_geographic_wild';
DELETE FROM provider_regions WHERE provider_id = 'national_geographic_wild';

INSERT INTO user_subscriptions (provider_id, is_enabled)
SELECT 'disney_plus_uk', is_enabled
FROM user_subscriptions
WHERE provider_id = 'national_geographic_wild'
ON CONFLICT(provider_id) DO UPDATE SET
    is_enabled = MAX(user_subscriptions.is_enabled, excluded.is_enabled);
DELETE FROM user_subscriptions WHERE provider_id = 'national_geographic_wild';

UPDATE schedule_items
SET provider_id = 'disney_plus_uk'
WHERE provider_id = 'national_geographic_wild';

INSERT OR IGNORE INTO show_providers (show_id, provider_id, provider_name, icon_slug, url, region)
SELECT show_id, 'disney_plus_uk', 'Disney+ UK', 'disney_plus_uk', url, region
FROM show_providers
WHERE provider_id = 'national_geographic_wild';
DELETE FROM show_providers WHERE provider_id = 'national_geographic_wild';

INSERT OR IGNORE INTO season_providers (show_id, season_number, provider_id, provider_name, url, region)
SELECT show_id, season_number, 'disney_plus_uk', 'Disney+ UK', url, region
FROM season_providers
WHERE provider_id = 'national_geographic_wild';
DELETE FROM season_providers WHERE provider_id = 'national_geographic_wild';

DELETE FROM all_providers WHERE id = 'national_geographic_wild';

DELETE FROM schedule_items
WHERE id LIKE 'tvmaze_%'
  AND show_id IS NOT NULL
  AND NOT EXISTS (
      SELECT 1 FROM shows cur
      WHERE cur.id = schedule_items.show_id
        AND cur.provider_ids LIKE '%' || schedule_items.provider_id || '%'
  );
