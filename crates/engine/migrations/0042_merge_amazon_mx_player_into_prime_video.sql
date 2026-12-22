-- Migration 0042:
-- Merge amazon_mx_player, amazon_freevee, and freevee into prime_video_uk
-- across all provider tables and cached JSON provider_ids arrays.

INSERT OR IGNORE INTO all_providers (id, name, provider_type, icon_slug)
SELECT 'prime_video_uk', 'Prime Video UK', 'seeded', 'prime_video_uk'
WHERE EXISTS (
    SELECT 1 FROM all_providers WHERE id IN ('amazon_mx_player', 'amazon_freevee', 'freevee')
);

UPDATE provider_external_ids
SET provider_id = 'prime_video_uk'
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');

INSERT OR IGNORE INTO provider_regions (provider_id, region)
SELECT 'prime_video_uk', region
FROM provider_regions
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');
DELETE FROM provider_regions
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');

INSERT INTO user_subscriptions (provider_id, is_enabled)
SELECT 'prime_video_uk', MAX(is_enabled)
FROM user_subscriptions
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee')
GROUP BY 1
ON CONFLICT(provider_id) DO UPDATE SET
    is_enabled = MAX(user_subscriptions.is_enabled, excluded.is_enabled);
DELETE FROM user_subscriptions
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');

UPDATE schedule_items
SET provider_id = 'prime_video_uk'
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');

INSERT OR IGNORE INTO show_providers (show_id, provider_id, provider_name, icon_slug, url, region)
SELECT show_id, 'prime_video_uk', 'Prime Video UK', 'prime_video_uk', url, region
FROM show_providers
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');
DELETE FROM show_providers
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');

INSERT OR IGNORE INTO season_providers (show_id, season_number, provider_id, provider_name, url, region)
SELECT show_id, season_number, 'prime_video_uk', 'Prime Video UK', url, region
FROM season_providers
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');
DELETE FROM season_providers
WHERE provider_id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');

DELETE FROM all_providers
WHERE id IN ('amazon_mx_player', 'amazon_freevee', 'freevee');

UPDATE shows
SET provider_ids = COALESCE(
    (SELECT json_group_array(val) FROM (
        SELECT DISTINCT CASE
            WHEN value IN ('amazon_mx_player', 'amazon_freevee', 'freevee') THEN 'prime_video_uk'
            ELSE value
        END AS val
        FROM json_each(shows.provider_ids)
    )),
    '[]'
)
WHERE provider_ids LIKE '%amazon_mx_player%' OR provider_ids LIKE '%freevee%';

UPDATE trending_shows
SET provider_ids = COALESCE(
    (SELECT json_group_array(val) FROM (
        SELECT DISTINCT CASE
            WHEN value IN ('amazon_mx_player', 'amazon_freevee', 'freevee') THEN 'prime_video_uk'
            ELSE value
        END AS val
        FROM json_each(trending_shows.provider_ids)
    )),
    '[]'
)
WHERE provider_ids LIKE '%amazon_mx_player%' OR provider_ids LIKE '%freevee%';

UPDATE show_watch_provider_cache
SET provider_ids = COALESCE(
    (SELECT json_group_array(val) FROM (
        SELECT DISTINCT CASE
            WHEN value IN ('amazon_mx_player', 'amazon_freevee', 'freevee') THEN 'prime_video_uk'
            ELSE value
        END AS val
        FROM json_each(show_watch_provider_cache.provider_ids)
    )),
    '[]'
)
WHERE provider_ids LIKE '%amazon_mx_player%' OR provider_ids LIKE '%freevee%';
