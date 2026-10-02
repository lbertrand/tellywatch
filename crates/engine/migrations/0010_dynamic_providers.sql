-- 0010_dynamic_providers.sql
-- SQLite Schema Migration for Dynamic Provider Sync Engine

-- 1. Create provider_external_ids table
CREATE TABLE IF NOT EXISTS provider_external_ids (
    provider_id TEXT NOT NULL REFERENCES all_providers(id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (source, external_id)
);
CREATE INDEX IF NOT EXISTS idx_provider_external_ids_provider ON provider_external_ids(provider_id);

-- 2. Create provider_regions junction table
CREATE TABLE IF NOT EXISTS provider_regions (
    provider_id TEXT NOT NULL REFERENCES all_providers(id) ON DELETE CASCADE,
    region TEXT NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (provider_id, region)
);
CREATE INDEX IF NOT EXISTS idx_provider_regions_region ON provider_regions(region);

-- 3. Purge legacy static subscriptions
DELETE FROM user_subscriptions WHERE provider_id IN (SELECT id FROM all_providers WHERE provider_type = 'subscription');
DELETE FROM schedule_items WHERE provider_id IN (SELECT id FROM all_providers WHERE provider_type = 'subscription');
DELETE FROM all_providers WHERE provider_type = 'subscription';

-- 4. Transition free_to_air providers to seeded provenance
UPDATE all_providers SET provider_type = 'seeded' WHERE provider_type = 'free_to_air';

-- 5. Link seeded UK providers to GB region
INSERT OR IGNORE INTO provider_regions (provider_id, region) VALUES
    ('bbc_iplayer', 'GB'),
    ('itvx', 'GB'),
    ('channel4', 'GB');

-- 6. Pre-populate TMDB external IDs for seeded providers
INSERT OR IGNORE INTO provider_external_ids (provider_id, source, external_id) VALUES
    ('bbc_iplayer', 'tmdb', '38'),
    ('itvx', 'tmdb', '41'),
    ('channel4', 'tmdb', '103');

-- 7. Pre-populate TVMaze external IDs for seeded providers
INSERT OR IGNORE INTO provider_external_ids (provider_id, source, external_id) VALUES
    ('bbc_iplayer', 'tvmaze', '12'),
    ('bbc_iplayer', 'tvmaze', '37'),
    ('bbc_iplayer', 'tvmaze', '40'),
    ('bbc_iplayer', 'tvmaze', '101'),
    ('bbc_iplayer', 'tvmaze', '26'),
    ('itvx', 'tvmaze', '35'),
    ('itvx', 'tvmaze', '54'),
    ('channel4', 'tvmaze', '45'),
    ('channel4', 'tvmaze', '41'),
    ('channel4', 'tvmaze', '46'),
    ('channel4', 'tvmaze', '52');
