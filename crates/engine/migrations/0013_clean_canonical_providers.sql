-- 0013_clean_canonical_providers.sql
-- Purge legacy dynamic UUID providers and re-establish clean canonical UK provider slugs

-- 1. Purge dynamic UUID providers and associated records
DELETE FROM provider_external_ids WHERE provider_id IN (SELECT id FROM all_providers WHERE provider_type = 'dynamic' OR length(id) = 36);
DELETE FROM provider_regions WHERE provider_id IN (SELECT id FROM all_providers WHERE provider_type = 'dynamic' OR length(id) = 36);
DELETE FROM user_subscriptions WHERE provider_id IN (SELECT id FROM all_providers WHERE provider_type = 'dynamic' OR length(id) = 36);
DELETE FROM schedule_items WHERE provider_id IN (SELECT id FROM all_providers WHERE provider_type = 'dynamic' OR length(id) = 36);
DELETE FROM all_providers WHERE provider_type = 'dynamic' OR length(id) = 36;

-- 2. Re-establish clean canonical UK provider slugs in all_providers
INSERT OR IGNORE INTO all_providers (id, name, provider_type, icon_slug) VALUES
    ('bbc_iplayer', 'BBC iPlayer', 'seeded', 'bbc_iplayer'),
    ('itvx', 'ITVX', 'seeded', 'itvx'),
    ('channel4', 'Channel 4', 'seeded', 'channel4'),
    ('sky_tv', 'Sky TV', 'subscription', 'sky_tv'),
    ('netflix_uk', 'Netflix UK', 'subscription', 'netflix_uk'),
    ('disney_plus_uk', 'Disney+ UK', 'subscription', 'disney_plus_uk'),
    ('apple_tv_plus', 'Apple TV+', 'subscription', 'apple_tv_plus'),
    ('prime_video_uk', 'Prime Video UK', 'subscription', 'prime_video_uk'),
    ('now_tv', 'NOW', 'subscription', 'now_tv'),
    ('paramount_plus', 'Paramount+', 'subscription', 'paramount_plus');
