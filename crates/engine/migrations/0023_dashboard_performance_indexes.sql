-- Migration 0023: Dashboard and regional air date performance indexes
-- Accelerate candidate episode sweeps, schedule lookups, and title resolution

-- 1. Accelerate candidate episode lookup across 6.7M+ rows by air date
CREATE INDEX IF NOT EXISTS idx_episodes_air_date ON episodes(air_date);

-- 2. Accelerate upcoming S1E1 premieres lookup
CREATE INDEX IF NOT EXISTS idx_episodes_premieres ON episodes(season_number, episode_number, air_date);

-- 3. Accelerate schedule_items range queries by air date
CREATE INDEX IF NOT EXISTS idx_schedule_items_air_date ON schedule_items(air_date);

-- 4. Accelerate schedule_items episode matching for UK verification
CREATE INDEX IF NOT EXISTS idx_schedule_items_season_episode ON schedule_items(season_number, episode_number);
CREATE INDEX IF NOT EXISTS idx_schedule_items_show_id ON schedule_items(show_id);

-- 5. Accelerate title resolution on shows table
CREATE INDEX IF NOT EXISTS idx_shows_lower_trimmed_title ON shows(LOWER(TRIM(title)));
