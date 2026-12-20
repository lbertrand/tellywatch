-- 0039_group_uk_providers_and_dedupe_niche.sql
-- Group Quest/TLC -> discovery_plus, U -> uktv_play, and merge duplicate niche
-- provider families (JustWatch TV, FilmBox Now, ARROW, Crime+ Investigation).
-- Also standardize display names for MGM+, HBO Max, Discovery+, and UKTV Play.

CREATE TEMP TABLE _provider_rehome_map (
    old_id TEXT PRIMARY KEY,
    new_id TEXT NOT NULL,
    new_name TEXT NOT NULL,
    new_is_fta INTEGER NOT NULL
);

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'discovery_plus', 'Discovery+', 0
FROM all_providers
WHERE id != 'discovery_plus'
  AND lower(trim(name)) IN ('quest', 'tlc');

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'uktv_play', 'UKTV Play', 1
FROM all_providers
WHERE id != 'uktv_play'
  AND lower(trim(name)) = 'u';

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'disney_plus_uk', 'Disney+ UK', 0
FROM all_providers
WHERE id != 'disney_plus_uk'
  AND lower(trim(name)) IN ('national geographic', 'nat geo', 'nat geo wild');

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'justwatch_tv', 'JustWatch TV', 0
FROM all_providers
WHERE id != 'justwatch_tv'
  AND (
      id IN ('justwatch_tv_free', 'justwatch_tv_plus')
      OR lower(trim(name)) IN ('justwatch tv', 'justwatch tv free', 'justwatch tv plus')
  );

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'filmbox_now', 'FilmBox Now', 0
FROM all_providers
WHERE id != 'filmbox_now'
  AND (
      id = 'filmbox_plus_now'
      OR lower(trim(name)) IN ('filmbox now', 'filmbox+ now')
  );

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'arrow', 'ARROW', 0
FROM all_providers
WHERE id != 'arrow'
  AND (
      id IN ('arrow_video', 'arrow_tv')
      OR lower(trim(name)) IN ('arrow', 'arrow video', 'arrow tv')
  );

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'sky_tv', 'Sky TV', 0
FROM all_providers
WHERE id != 'sky_tv'
  AND lower(trim(name)) IN ('comedy central', 'crime & investigation');

INSERT OR IGNORE INTO _provider_rehome_map (old_id, new_id, new_name, new_is_fta)
SELECT id, 'true_crime', 'True Crime', 1
FROM all_providers
WHERE id != 'true_crime'
  AND lower(trim(name)) = 'true crime';

INSERT OR IGNORE INTO all_providers (id, name, provider_type, icon_slug)
SELECT DISTINCT
    new_id,
    new_name,
    CASE WHEN new_id IN ('bbc_iplayer', 'itvx', 'channel4', 'channel5', 'uktv_play') THEN 'seeded' ELSE 'dynamic' END,
    new_id
FROM _provider_rehome_map;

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

UPDATE all_providers SET name = 'MGM+', icon_slug = 'mgm_plus' WHERE id = 'mgm_plus';
UPDATE all_providers SET name = 'HBO Max', icon_slug = 'hbo_max' WHERE id = 'hbo_max';
UPDATE all_providers SET name = 'Discovery+', icon_slug = 'discovery_plus' WHERE id = 'discovery_plus';
UPDATE all_providers SET name = 'UKTV Play', icon_slug = 'uktv_play' WHERE id = 'uktv_play';

DELETE FROM all_providers
WHERE length(id) = 36
  AND provider_type = 'dynamic'
  AND id NOT IN (SELECT DISTINCT provider_id FROM provider_external_ids)
  AND id NOT IN (SELECT DISTINCT provider_id FROM schedule_items)
  AND id NOT IN (SELECT DISTINCT provider_id FROM season_providers)
  AND id NOT IN (SELECT DISTINCT provider_id FROM show_providers);

DROP TABLE _provider_rehome_map;
