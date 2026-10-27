-- Migration 0020: Add backdrop_status column to show_details (0 = Remote, 1 = Cached, 2 = Unavailable)

ALTER TABLE show_details ADD COLUMN backdrop_status INTEGER NOT NULL DEFAULT 0;

-- Existing rows without a valid backdrop_url are Unavailable (2)
UPDATE show_details SET backdrop_status = 2 WHERE backdrop_url IS NULL OR backdrop_url = '' OR backdrop_url = 'none';

CREATE INDEX IF NOT EXISTS idx_show_details_backdrop_pacing ON show_details(backdrop_status);
