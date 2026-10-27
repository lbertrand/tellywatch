-- Align episodes_status (0 = Pending, 1 = Completed, 2 = Unavailable)
-- Migration from old values: 0 = Pending, 1 = InProgress, 2 = Completed, 3 = Unavailable

UPDATE shows SET episodes_status = 0 WHERE episodes_status = 1;
UPDATE shows SET episodes_status = 1 WHERE episodes_status = 2;
UPDATE shows SET episodes_status = 2 WHERE episodes_status = 3;
