-- Migration 0018: Partial index and query optimizations for delta updates and catalog status polling

-- 1. Partial index on shows needing update for sub-millisecond priority pacing
CREATE INDEX IF NOT EXISTS idx_shows_needs_update ON shows(priority DESC, popularity DESC) WHERE needs_update = 1;
