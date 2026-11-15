-- Migration 0036: Optimize tmdb_jobs queue indexing for sub-millisecond priority claims and expired lease recovery

-- Drop legacy queue index which put scheduled_at before priority (forcing full table scan + temp B-tree sort)
DROP INDEX IF EXISTS idx_tmdb_jobs_queue;

-- Partial covering index for pending jobs claiming: sorted by priority DESC, popularity DESC, id ASC, scheduled_at
-- This allows SQLite to fulfill ORDER BY priority DESC, popularity DESC, id ASC LIMIT N directly from the index without temp B-tree sorting.
CREATE INDEX IF NOT EXISTS idx_tmdb_jobs_pending_claim
ON tmdb_jobs(priority DESC, popularity DESC, id ASC, scheduled_at)
WHERE status = 0;

-- Partial index for expired lease recovery
CREATE INDEX IF NOT EXISTS idx_tmdb_jobs_expired_leases
ON tmdb_jobs(locked_until)
WHERE status = 1;
