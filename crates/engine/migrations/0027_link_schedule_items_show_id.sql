-- Migration 0027: Link schedule items to catalog shows
-- Backfills show_id in schedule_items where show_title matches shows.title or shows.original_title

UPDATE schedule_items
SET show_id = COALESCE(
    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.title)) = LOWER(TRIM(schedule_items.show_title)) LIMIT 1),
    (SELECT sh.id FROM shows sh WHERE LOWER(TRIM(sh.original_title)) = LOWER(TRIM(schedule_items.show_title)) LIMIT 1)
)
WHERE show_id IS NULL;
