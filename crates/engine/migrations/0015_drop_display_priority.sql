-- 0015_drop_display_priority.sql
-- Schema migration dropping display_priority column from all_providers table.

ALTER TABLE all_providers DROP COLUMN display_priority;
