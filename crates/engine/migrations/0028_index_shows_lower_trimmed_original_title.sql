-- Migration 0028: Index on lower trimmed original_title for fast dual-title and slug lookups
CREATE INDEX IF NOT EXISTS idx_shows_lower_trimmed_orig_title ON shows(LOWER(TRIM(original_title)));
