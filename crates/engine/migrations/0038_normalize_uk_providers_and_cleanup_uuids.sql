-- 0038_normalize_uk_providers_and_cleanup_uuids.sql
-- Re-home fragmented UK providers & legacy TVMaze UUIDs onto canonical slugs,
-- remove Amazon Video TVOD storefront entries, and purge orphaned dynamic UUID rows.

-- 1. Build re-homing map from existing all_providers rows
CREATE TEMP TABLE _provider_rehome_map (
    old_id TEXT PRIMARY KEY,
    new_id TEXT NOT NULL,
    new_name TEXT NOT NULL,
    new_is_fta INTEGER NOT NULL
);

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'channel5', 'Channel 5', 1
FROM all_providers
WHERE id != 'channel5'
  AND (
      id = '5'
      OR lower(trim(name)) IN (
          '5', 'channel 5', 'channel5', 'my5', 'my 5',
          '5star', '5 star', '5usa', '5 usa', '5action', '5 action',
          '5drama', '5 drama', '5select', '5 select'
      )
  );

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'bbc_iplayer', 'BBC iPlayer', 1
FROM all_providers
WHERE id != 'bbc_iplayer'
  AND (
      lower(trim(name)) = 'bbc'
      OR lower(trim(name)) LIKE 'bbc %'
      OR lower(trim(name)) IN ('cbbc', 'cbeebies')
  )
  AND lower(trim(name)) NOT LIKE '%america%'
  AND lower(trim(name)) NOT LIKE '%canada%'
  AND lower(trim(name)) NOT LIKE '%australia%'
  AND lower(trim(name)) NOT LIKE '%world%'
  AND lower(trim(name)) NOT LIKE '%first%'
  AND lower(trim(name)) NOT LIKE '%earth%'
  AND lower(trim(name)) NOT LIKE '%lifestyle%'
  AND lower(trim(name)) NOT LIKE '%brit%'
  AND lower(trim(name)) NOT LIKE '%select%'
  AND lower(trim(name)) NOT LIKE '%player%'
  AND lower(trim(name)) NOT LIKE '%studios%';

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'itvx', 'ITVX', 1
FROM all_providers
WHERE id != 'itvx'
  AND (
      id = 'stv_player'
      OR lower(trim(name)) IN (
          'itv', 'itv1', 'itv2', 'itv3', 'itv4', 'itvbe',
          'itvx', 'itv hub', 'citv', 'stv', 'stv player'
      )
  );

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'channel4', 'Channel 4', 1
FROM all_providers
WHERE id != 'channel4'
  AND lower(trim(name)) IN (
      'channel 4', 'channel4', 'all 4', 'all4',
      'e4', 'e4 extra', 'more4', 'film4', '4seven'
  );

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'sky_tv', 'Sky TV', 0
FROM all_providers
WHERE id != 'sky_tv'
  AND (
      (lower(trim(name)) LIKE 'sky %' AND lower(trim(name)) != 'sky store')
      OR lower(trim(name)) IN ('sky', 'u&alibi', 'alibi', 'u&gold')
  );

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'netflix_uk', 'Netflix UK', 0
FROM all_providers
WHERE id != 'netflix_uk'
  AND (
      id = 'netflix_kids'
      OR lower(trim(name)) IN ('netflix', 'netflix uk', 'netflix kids')
  );

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'uktv_play', 'UKTV Play', 1
FROM all_providers
WHERE id != 'uktv_play'
  AND lower(trim(name)) IN (
      'uktv play', 'u&w', 'u&yesterday', 'u&drama', 'u&dave', 'u&eden'
  );

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'acorn_tv', 'Acorn TV', 0
FROM all_providers
WHERE id = 'acorntv';

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'curiosity_stream', 'Curiosity Stream', 0
FROM all_providers
WHERE id = 'curiositystream';

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'discovery_plus', 'Discovery+', 0
FROM all_providers
WHERE id != 'discovery_plus'
  AND lower(trim(name)) IN ('discovery', 'discovery+', 'discovery plus');

-- 2. Ensure target providers exist in all_providers for any mapped rows
INSERT OR IGNORE INTO all_providers (id, name, provider_type, icon_slug)
SELECT DISTINCT
    new_id,
    new_name,
    CASE WHEN new_id IN ('bbc_iplayer', 'itvx', 'channel4', 'channel5') THEN 'seeded' ELSE 'dynamic' END,
    new_id
FROM _provider_rehome_map;

-- 4. Migrate all referencing tables onto canonical target IDs
INSERT OR IGNORE INTO provider_regions (provider_id, region)
SELECT m.new_id, r.region
FROM provider_regions r
JOIN _provider_rehome_map m ON r.provider_id = m.old_id;

INSERT INTO user_subscriptions (provider_id, is_enabled)
SELECT m.new_id, MAX(u.is_enabled)
FROM user_subscriptions u
JOIN _provider_rehome_map m ON u.provider_id = m.old_id
GROUP BY m.new_id
ON CONFLICT(provider_id) DO UPDATE SET
    is_enabled = MAX(user_subscriptions.is_enabled, excluded.is_enabled);

UPDATE provider_external_ids
SET provider_id = (
    SELECT m.new_id FROM _provider_rehome_map m WHERE m.old_id = provider_external_ids.provider_id
)
WHERE provider_id IN (SELECT old_id FROM _provider_rehome_map);

UPDATE schedule_items
SET
    provider_id = (
        SELECT m.new_id FROM _provider_rehome_map m WHERE m.old_id = schedule_items.provider_id
    ),
    is_free_to_air = (
        SELECT m.new_is_fta FROM _provider_rehome_map m WHERE m.old_id = schedule_items.provider_id
    )
WHERE provider_id IN (SELECT old_id FROM _provider_rehome_map);

INSERT OR IGNORE INTO show_providers (show_id, provider_id, provider_name, icon_slug, url, region, created_at)
SELECT sp.show_id, m.new_id, m.new_name, m.new_id, sp.url, sp.region, sp.created_at
FROM show_providers sp
JOIN _provider_rehome_map m ON sp.provider_id = m.old_id;

DELETE FROM show_providers
WHERE provider_id IN (SELECT old_id FROM _provider_rehome_map);

INSERT OR IGNORE INTO season_providers (show_id, season_number, provider_id, provider_name, url, region, created_at)
SELECT sp.show_id, sp.season_number, m.new_id, m.new_name, sp.url, sp.region, sp.created_at
FROM season_providers sp
JOIN _provider_rehome_map m ON sp.provider_id = m.old_id;

DELETE FROM season_providers
WHERE provider_id IN (SELECT old_id FROM _provider_rehome_map);

DELETE FROM all_providers
WHERE id IN (SELECT old_id FROM _provider_rehome_map);

-- 5. Remove Amazon Video TVOD storefront rows
DELETE FROM show_providers
WHERE provider_id = 'amazon_video' OR lower(trim(provider_name)) = 'amazon video';

DELETE FROM season_providers
WHERE provider_id = 'amazon_video' OR lower(trim(provider_name)) = 'amazon video';

DELETE FROM all_providers
WHERE id = 'amazon_video' OR lower(trim(name)) = 'amazon video';

-- 6. Purge orphaned dynamic UUID rows left behind by prior grouping migrations
DELETE FROM all_providers
WHERE length(id) = 36
  AND provider_type = 'dynamic'
  AND id NOT IN (SELECT DISTINCT provider_id FROM provider_external_ids)
  AND id NOT IN (SELECT DISTINCT provider_id FROM schedule_items)
  AND id NOT IN (SELECT DISTINCT provider_id FROM season_providers)
  AND id NOT IN (SELECT DISTINCT provider_id FROM show_providers);

DROP TABLE _provider_rehome_map;
