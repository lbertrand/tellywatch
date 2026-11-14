-- Migration 0025: Dual title support and catalog localized titles fix
-- Fixes shows where localized English title was previously overwritten or missing

-- 1. Correct well-known international hits to localized English title with preserved original title
UPDATE shows SET title = 'Money Heist', original_title = 'La casa de papel' WHERE id = '71446';
UPDATE shows SET title = 'Squid Game', original_title = '오징어 게임' WHERE id = '93405';

-- 2. Preserve original_title from show_details for any show that was missing original_title
UPDATE shows
SET original_title = (SELECT d.original_title FROM show_details d WHERE d.show_id = shows.id)
WHERE EXISTS (
    SELECT 1 FROM show_details d
    WHERE d.show_id = shows.id
      AND d.original_title IS NOT NULL
      AND d.original_title != ''
      AND (shows.original_title IS NULL OR shows.original_title = '')
);

-- 3. Ensure original_title is filled up for all shows where it was missing (including English shows)
UPDATE shows
SET original_title = title
WHERE original_title IS NULL OR original_title = '';

-- 4. Flag shows where title and original_title are identical for non-English origins for background re-hydration
UPDATE shows
SET needs_update = 1
WHERE origin_country IS NOT NULL
  AND origin_country NOT IN ('GB', 'US', 'AU', 'CA', 'NZ', 'IE')
  AND (original_title IS NULL OR title = original_title);
