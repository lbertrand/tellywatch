-- UK providers and subscriptions schema migration

CREATE TABLE IF NOT EXISTS all_providers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    provider_type TEXT NOT NULL, -- 'free_to_air' | 'subscription'
    icon_slug TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS user_subscriptions (
    provider_id TEXT PRIMARY KEY REFERENCES all_providers(id) ON DELETE CASCADE,
    is_enabled INTEGER NOT NULL DEFAULT 1,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS schedule_items (
    id TEXT PRIMARY KEY,
    show_title TEXT NOT NULL,
    episode_title TEXT NOT NULL,
    season_number INTEGER NOT NULL,
    episode_number INTEGER NOT NULL,
    air_date TEXT NOT NULL,
    air_time TEXT NOT NULL,
    provider_id TEXT NOT NULL REFERENCES all_providers(id) ON DELETE CASCADE,
    is_free_to_air INTEGER NOT NULL DEFAULT 0,
    deep_link TEXT,
    poster_url TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

-- Pre-seed the 9 UK providers
INSERT OR IGNORE INTO all_providers (id, name, provider_type, icon_slug) VALUES
    ('bbc_iplayer', 'BBC iPlayer', 'free_to_air', 'bbc_iplayer'),
    ('itvx', 'ITVX', 'free_to_air', 'itvx'),
    ('channel4', 'Channel 4', 'free_to_air', 'channel4'),
    ('sky_tv', 'Sky TV', 'subscription', 'sky_tv'),
    ('netflix_uk', 'Netflix UK', 'subscription', 'netflix_uk'),
    ('disney_plus_uk', 'Disney+ UK', 'subscription', 'disney_plus_uk'),
    ('apple_tv_plus', 'Apple TV+', 'subscription', 'apple_tv_plus'),
    ('prime_video_uk', 'Prime Video UK', 'subscription', 'prime_video_uk'),
    ('now_tv', 'NOW', 'subscription', 'now_tv');

-- Pre-seed user subscriptions as enabled by default
INSERT OR IGNORE INTO user_subscriptions (provider_id, is_enabled) VALUES
    ('bbc_iplayer', 1),
    ('itvx', 1),
    ('channel4', 1),
    ('sky_tv', 1),
    ('netflix_uk', 1),
    ('disney_plus_uk', 1),
    ('apple_tv_plus', 1),
    ('prime_video_uk', 1),
    ('now_tv', 1);
