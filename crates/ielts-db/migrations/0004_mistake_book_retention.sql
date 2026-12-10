-- Mistake notes use the existing backup-compatible settings store.
CREATE INDEX idx_mistake_entries_attempt
ON settings(json_extract(value_json, '$.attemptId'))
WHERE namespace = 'mistake_entries';

CREATE TRIGGER trg_mistake_entries_delete_attempt
AFTER DELETE ON attempts
BEGIN
    DELETE FROM settings
    WHERE namespace = 'mistake_entries'
      AND json_extract(value_json, '$.attemptId') = OLD.id;
END;

CREATE TRIGGER trg_mistake_entries_delete_remote_part
AFTER DELETE ON remote_reading_suite_parts
BEGIN
    DELETE FROM settings
    WHERE namespace = 'mistake_entries'
      AND json_extract(value_json, '$.attemptId') = OLD.submission_id;
END;
