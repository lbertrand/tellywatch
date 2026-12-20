-- Migration 0040: Purge previously ingested TVMaze schedule items that mapped
-- specials (number = null) onto episode 1 (e.g. S5E1). DailySyncService
-- immediately repopulates clean 14-day TVMaze rows on startup.
DELETE FROM schedule_items WHERE id LIKE 'tvmaze_%';
