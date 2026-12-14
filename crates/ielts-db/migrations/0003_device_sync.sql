-- Local only. No payload, credentials or network state in logical backups.
CREATE TABLE sync_binding (
    singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
    generation TEXT NOT NULL,
    paired INTEGER NOT NULL DEFAULT 0 CHECK(paired IN (0,1))
);
-- Compact per-object journal. A gap means a later revision superseded it.
CREATE TABLE sync_changes (
    serial INTEGER PRIMARY KEY AUTOINCREMENT,
    object_key TEXT NOT NULL UNIQUE,
    removed INTEGER NOT NULL CHECK(removed IN (0,1))
);

CREATE TRIGGER sync_attempts_insert AFTER INSERT ON attempts
WHEN EXISTS (SELECT 1 FROM sync_binding) AND NEW.status='completed'
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || NEW.id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_attempts_update AFTER UPDATE ON attempts
WHEN EXISTS (SELECT 1 FROM sync_binding) AND (NEW.status='completed' OR OLD.status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || NEW.id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_attempts_delete AFTER DELETE ON attempts
WHEN EXISTS (SELECT 1 FROM sync_binding) AND (
    OLD.status='completed' OR EXISTS (SELECT 1 FROM sync_changes WHERE object_key='a:' || OLD.id)
)
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || OLD.id,1)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_attempt_answers_insert AFTER INSERT ON attempt_answers
WHEN EXISTS (SELECT 1 FROM sync_binding) AND NEW.attempt_id IS NOT NULL AND EXISTS (SELECT 1 FROM attempts WHERE id=NEW.attempt_id AND status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || NEW.attempt_id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_attempt_answers_update AFTER UPDATE ON attempt_answers
WHEN EXISTS (SELECT 1 FROM sync_binding) AND NEW.attempt_id IS NOT NULL AND EXISTS (SELECT 1 FROM attempts WHERE id=NEW.attempt_id AND status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || NEW.attempt_id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_attempt_answers_delete AFTER DELETE ON attempt_answers
WHEN EXISTS (SELECT 1 FROM sync_binding) AND OLD.attempt_id IS NOT NULL AND EXISTS (SELECT 1 FROM attempts WHERE id=OLD.attempt_id AND status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || OLD.attempt_id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_writing_evaluations_insert AFTER INSERT ON writing_evaluations
WHEN EXISTS (SELECT 1 FROM sync_binding) AND NEW.attempt_id IS NOT NULL AND EXISTS (SELECT 1 FROM attempts WHERE id=NEW.attempt_id AND status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || NEW.attempt_id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_writing_evaluations_update AFTER UPDATE ON writing_evaluations
WHEN EXISTS (SELECT 1 FROM sync_binding) AND NEW.attempt_id IS NOT NULL AND EXISTS (SELECT 1 FROM attempts WHERE id=NEW.attempt_id AND status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || NEW.attempt_id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_writing_evaluations_delete AFTER DELETE ON writing_evaluations
WHEN EXISTS (SELECT 1 FROM sync_binding) AND OLD.attempt_id IS NOT NULL AND EXISTS (SELECT 1 FROM attempts WHERE id=OLD.attempt_id AND status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || OLD.attempt_id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_learning_events_insert AFTER INSERT ON learning_events
WHEN EXISTS (SELECT 1 FROM sync_binding) AND NEW.attempt_id IS NOT NULL AND EXISTS (SELECT 1 FROM attempts WHERE id=NEW.attempt_id AND status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || NEW.attempt_id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_learning_events_update AFTER UPDATE ON learning_events
WHEN EXISTS (SELECT 1 FROM sync_binding) AND NEW.attempt_id IS NOT NULL AND EXISTS (SELECT 1 FROM attempts WHERE id=NEW.attempt_id AND status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || NEW.attempt_id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_learning_events_delete AFTER DELETE ON learning_events
WHEN EXISTS (SELECT 1 FROM sync_binding) AND OLD.attempt_id IS NOT NULL AND EXISTS (SELECT 1 FROM attempts WHERE id=OLD.attempt_id AND status='completed')
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('a:' || OLD.attempt_id,0)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_settings_insert AFTER INSERT ON settings
WHEN EXISTS (SELECT 1 FROM sync_binding) AND NEW.namespace='practice_library_flags' AND NEW.key GLOB '*:*'
  AND json_extract(NEW.value_json,'$.isFavorite')=1
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('f:' || NEW.key,CASE WHEN json_extract(NEW.value_json,'$.isFavorite')=1 THEN 0 ELSE 1 END)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_settings_update AFTER UPDATE ON settings
WHEN EXISTS (SELECT 1 FROM sync_binding) AND NEW.namespace='practice_library_flags' AND NEW.key GLOB '*:*'
  AND COALESCE(json_extract(OLD.value_json,'$.isFavorite'),0) <> COALESCE(json_extract(NEW.value_json,'$.isFavorite'),0)
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('f:' || NEW.key,CASE WHEN json_extract(NEW.value_json,'$.isFavorite')=1 THEN 0 ELSE 1 END)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;

CREATE TRIGGER sync_settings_delete AFTER DELETE ON settings
WHEN EXISTS (SELECT 1 FROM sync_binding) AND OLD.namespace='practice_library_flags' AND OLD.key GLOB '*:*'
  AND json_extract(OLD.value_json,'$.isFavorite')=1
BEGIN
    INSERT INTO sync_changes(object_key,removed) VALUES('f:' || OLD.key,1)
    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial, removed=excluded.removed;
END;
