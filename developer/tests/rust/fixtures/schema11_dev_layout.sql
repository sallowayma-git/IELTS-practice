-- Schema 11 as the development build d9d83943 created it: words keyed by local id, no layout marker.
-- Tables are the two frozen-in-dev files of that commit; triggers are what install_watchers generated.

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

-- Part of schema 11. Credentials never enter SQLite.
CREATE TABLE sync_revisions (
    object_key TEXT NOT NULL,
    revision TEXT NOT NULL,
    payload TEXT NOT NULL CHECK(json_valid(payload)),
    state TEXT NOT NULL CHECK(state IN ('head','prior','pending','kept','archive','forget','request')),
    saved_at TEXT NOT NULL,
    PRIMARY KEY (object_key,revision)
);
CREATE UNIQUE INDEX sync_one_head ON sync_revisions(object_key) WHERE state='head';
CREATE INDEX sync_review_queue ON sync_revisions(state,saved_at);

CREATE TABLE sync_schedules (
    item_id TEXT PRIMARY KEY NOT NULL REFERENCES vocabulary_items(id) ON DELETE CASCADE,
    schedule TEXT NOT NULL CHECK(json_valid(schedule))
);
CREATE TABLE sync_focus (
    task_id TEXT NOT NULL REFERENCES checklist_tasks(id) ON DELETE CASCADE,
    segment TEXT NOT NULL,
    seconds INTEGER NOT NULL CHECK(seconds BETWEEN 1 AND 3600),
    PRIMARY KEY (task_id,segment)
);
CREATE TABLE sync_grants (
    signer TEXT PRIMARY KEY NOT NULL,
    recipients TEXT NOT NULL CHECK(json_valid(recipients))
);
CREATE TABLE sync_origins (
    object_key TEXT PRIMARY KEY NOT NULL,
    revision TEXT NOT NULL,
    signer TEXT NOT NULL,
    signature TEXT NOT NULL
);

-- Forgetting removes copies as well as the active source. Never archive the old content.
CREATE TRIGGER sync_forget_memory AFTER UPDATE OF status ON memory_items
WHEN NEW.status='deleted'
BEGIN
    DELETE FROM sync_revisions WHERE object_key='v:aiMemory:'||NEW.id;
    INSERT INTO sync_revisions VALUES ('v:aiMemory:'||NEW.id,'forget','null','forget',datetime('now'))
    ON CONFLICT DO NOTHING;
END;
CREATE TRIGGER sync_clear_attempt_copies AFTER DELETE ON attempts
BEGIN
    DELETE FROM sync_revisions WHERE object_key IN ('v:draft:'||OLD.id,'a:'||OLD.id);
END;
CREATE TRIGGER sync_reset_schedule AFTER DELETE ON vocabulary_memory
BEGIN
    DELETE FROM sync_schedules WHERE item_id=OLD.item_id;
END;

CREATE TRIGGER IF NOT EXISTS sync_list_INSERT AFTER INSERT ON checklist_lists
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:list:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_list_UPDATE AFTER UPDATE ON checklist_lists
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:list:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_list_DELETE AFTER DELETE ON checklist_lists
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:list:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_task_INSERT AFTER INSERT ON checklist_tasks
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:task:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_task_UPDATE AFTER UPDATE ON checklist_tasks
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:task:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_task_DELETE AFTER DELETE ON checklist_tasks
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:task:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_mark_INSERT AFTER INSERT ON attempt_annotations
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:mark:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_mark_UPDATE AFTER UPDATE ON attempt_annotations
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:mark:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_mark_DELETE AFTER DELETE ON attempt_annotations
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:mark:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_word_INSERT AFTER INSERT ON vocabulary_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:word:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_word_UPDATE AFTER UPDATE ON vocabulary_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:word:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_word_DELETE AFTER DELETE ON vocabulary_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:word:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordLog_INSERT AFTER INSERT ON vocabulary_answer_log
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordLog:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordLog_UPDATE AFTER UPDATE ON vocabulary_answer_log
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordLog:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordLog_DELETE AFTER DELETE ON vocabulary_answer_log
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordLog:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordList_INSERT AFTER INSERT ON vocabulary_list_metadata
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordList:'||json_array(NEW.list_id,NEW.item_id),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordList_UPDATE AFTER UPDATE ON vocabulary_list_metadata
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordList:'||json_array(NEW.list_id,NEW.item_id),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordList_DELETE AFTER DELETE ON vocabulary_list_metadata
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordList:'||json_array(OLD.list_id,OLD.item_id),1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordKnown_INSERT AFTER INSERT ON vocabulary_dictation_known
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordKnown:'||NEW.item_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordKnown_UPDATE AFTER UPDATE ON vocabulary_dictation_known
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordKnown:'||NEW.item_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordKnown_DELETE AFTER DELETE ON vocabulary_dictation_known
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordKnown:'||OLD.item_id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordDismiss_INSERT AFTER INSERT ON vocabulary_dictation_dismissals
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordDismiss:'||NEW.item_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordDismiss_UPDATE AFTER UPDATE ON vocabulary_dictation_dismissals
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordDismiss:'||NEW.item_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_wordDismiss_DELETE AFTER DELETE ON vocabulary_dictation_dismissals
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:wordDismiss:'||OLD.item_id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_rating_INSERT AFTER INSERT ON practice_review_ratings
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:rating:'||json_array(NEW.asset_id,NEW.rated_day),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_rating_UPDATE AFTER UPDATE ON practice_review_ratings
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:rating:'||json_array(NEW.asset_id,NEW.rated_day),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_rating_DELETE AFTER DELETE ON practice_review_ratings
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:rating:'||json_array(OLD.asset_id,OLD.rated_day),1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_note_INSERT AFTER INSERT ON settings
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (NEW.namespace IN ('mistake_reasons','mistake_entries','day-mood') OR (NEW.namespace='frontend-preferences' AND NEW.key IN ('vocabulary-notes','vocabulary-custom-lists','reading-vocabulary-occurrences')))
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:note:'||json_array(NEW.namespace,NEW.key),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_note_UPDATE AFTER UPDATE ON settings
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (NEW.namespace IN ('mistake_reasons','mistake_entries','day-mood') OR (NEW.namespace='frontend-preferences' AND NEW.key IN ('vocabulary-notes','vocabulary-custom-lists','reading-vocabulary-occurrences')))
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:note:'||json_array(NEW.namespace,NEW.key),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_note_DELETE AFTER DELETE ON settings
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (OLD.namespace IN ('mistake_reasons','mistake_entries','day-mood') OR (OLD.namespace='frontend-preferences' AND OLD.key IN ('vocabulary-notes','vocabulary-custom-lists','reading-vocabulary-occurrences')))
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:note:'||json_array(OLD.namespace,OLD.key),1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_plan_INSERT AFTER INSERT ON study_plans
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:plan:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_plan_UPDATE AFTER UPDATE ON study_plans
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:plan:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_plan_DELETE AFTER DELETE ON study_plans
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:plan:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_planItem_INSERT AFTER INSERT ON study_plan_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:planItem:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_planItem_UPDATE AFTER UPDATE ON study_plan_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:planItem:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_planItem_DELETE AFTER DELETE ON study_plan_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:planItem:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_feedback_INSERT AFTER INSERT ON writing_feedback_entries
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:feedback:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_feedback_UPDATE AFTER UPDATE ON writing_feedback_entries
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:feedback:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_feedback_DELETE AFTER DELETE ON writing_feedback_entries
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:feedback:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_essay_INSERT AFTER INSERT ON writing_topics
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (NEW.is_official=0)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:essay:'||NEW.asset_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_essay_UPDATE AFTER UPDATE ON writing_topics
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (NEW.is_official=0)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:essay:'||NEW.asset_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_essay_DELETE AFTER DELETE ON writing_topics
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (OLD.is_official=0)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:essay:'||OLD.asset_id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_schedule_INSERT AFTER INSERT ON vocabulary_memory
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:schedule:'||NEW.item_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_schedule_UPDATE AFTER UPDATE ON vocabulary_memory
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:schedule:'||NEW.item_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_schedule_DELETE AFTER DELETE ON vocabulary_memory
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:schedule:'||OLD.item_id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_draft_INSERT AFTER INSERT ON attempts
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (NEW.status IN ('active','draft'))
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:draft:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_draft_UPDATE AFTER UPDATE ON attempts
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ((NEW.status IN ('active','draft') OR OLD.status IN ('active','draft')))
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:draft:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_draft_DELETE AFTER DELETE ON attempts
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (OLD.status IN ('active','draft'))
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:draft:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_suite_INSERT AFTER INSERT ON reading_suites
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:suite:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_suite_UPDATE AFTER UPDATE ON reading_suites
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:suite:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_suite_DELETE AFTER DELETE ON reading_suites
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:suite:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_endless_INSERT AFTER INSERT ON endless_sessions
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:endless:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_endless_UPDATE AFTER UPDATE ON endless_sessions
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:endless:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_endless_DELETE AFTER DELETE ON endless_sessions
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:endless:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiDaily
 AFTER DELETE ON daily_journals
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiDaily:'||OLD.id)
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiDaily:'||OLD.id;
 INSERT INTO sync_revisions VALUES('v:aiDaily:'||OLD.id,'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiDaily_INSERT AFTER INSERT ON daily_journals
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiDaily:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiDaily_UPDATE AFTER UPDATE ON daily_journals
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiDaily:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiDaily_DELETE AFTER DELETE ON daily_journals
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiDaily:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiWeekly
 AFTER DELETE ON weekly_digests
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiWeekly:'||OLD.run_id)
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiWeekly:'||OLD.run_id;
 INSERT INTO sync_revisions VALUES('v:aiWeekly:'||OLD.run_id,'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiWeekly_INSERT AFTER INSERT ON weekly_digests
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiWeekly:'||NEW.run_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiWeekly_UPDATE AFTER UPDATE ON weekly_digests
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiWeekly:'||NEW.run_id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiWeekly_DELETE AFTER DELETE ON weekly_digests
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiWeekly:'||OLD.run_id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiCoach
 AFTER DELETE ON coach_messages
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiCoach:'||OLD.id)
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiCoach:'||OLD.id;
 INSERT INTO sync_revisions VALUES('v:aiCoach:'||OLD.id,'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiCoach_INSERT AFTER INSERT ON coach_messages
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiCoach:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiCoach_UPDATE AFTER UPDATE ON coach_messages
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiCoach:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiCoach_DELETE AFTER DELETE ON coach_messages
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiCoach:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiFeedback
 AFTER DELETE ON coach_feedback
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiFeedback:'||OLD.id)
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiFeedback:'||OLD.id;
 INSERT INTO sync_revisions VALUES('v:aiFeedback:'||OLD.id,'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiFeedback_INSERT AFTER INSERT ON coach_feedback
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiFeedback:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiFeedback_UPDATE AFTER UPDATE ON coach_feedback
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiFeedback:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiFeedback_DELETE AFTER DELETE ON coach_feedback
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiFeedback:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiAgent
 AFTER DELETE ON agent_messages
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiAgent:'||OLD.id)
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiAgent:'||OLD.id;
 INSERT INTO sync_revisions VALUES('v:aiAgent:'||OLD.id,'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiAgent_INSERT AFTER INSERT ON agent_messages
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiAgent:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiAgent_UPDATE AFTER UPDATE ON agent_messages
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiAgent:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiAgent_DELETE AFTER DELETE ON agent_messages
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiAgent:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiMemory
 AFTER DELETE ON memory_items
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiMemory:'||OLD.id)
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiMemory:'||OLD.id;
 INSERT INTO sync_revisions VALUES('v:aiMemory:'||OLD.id,'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiMemory_INSERT AFTER INSERT ON memory_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiMemory:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiMemory_UPDATE AFTER UPDATE ON memory_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiMemory:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiMemory_DELETE AFTER DELETE ON memory_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiMemory:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiPreference
 AFTER DELETE ON explicit_user_preferences
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiPreference:'||json_array(OLD.user_id,OLD.preference_key,OLD.scope))
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiPreference:'||json_array(OLD.user_id,OLD.preference_key,OLD.scope);
 INSERT INTO sync_revisions VALUES('v:aiPreference:'||json_array(OLD.user_id,OLD.preference_key,OLD.scope),'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiPreference_INSERT AFTER INSERT ON explicit_user_preferences
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiPreference:'||json_array(NEW.user_id,NEW.preference_key,NEW.scope),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiPreference_UPDATE AFTER UPDATE ON explicit_user_preferences
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiPreference:'||json_array(NEW.user_id,NEW.preference_key,NEW.scope),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiPreference_DELETE AFTER DELETE ON explicit_user_preferences
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiPreference:'||json_array(OLD.user_id,OLD.preference_key,OLD.scope),1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiMemoryFeedback
 AFTER DELETE ON memory_feedback
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiMemoryFeedback:'||OLD.id)
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiMemoryFeedback:'||OLD.id;
 INSERT INTO sync_revisions VALUES('v:aiMemoryFeedback:'||OLD.id,'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiMemoryFeedback_INSERT AFTER INSERT ON memory_feedback
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiMemoryFeedback:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiMemoryFeedback_UPDATE AFTER UPDATE ON memory_feedback
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiMemoryFeedback:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiMemoryFeedback_DELETE AFTER DELETE ON memory_feedback
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiMemoryFeedback:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiThread
 AFTER DELETE ON coach_threads
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiThread:'||OLD.id)
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiThread:'||OLD.id;
 INSERT INTO sync_revisions VALUES('v:aiThread:'||OLD.id,'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiThread_INSERT AFTER INSERT ON coach_threads
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiThread:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiThread_UPDATE AFTER UPDATE ON coach_threads
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiThread:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiThread_DELETE AFTER DELETE ON coach_threads
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiThread:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiAgentThread
 AFTER DELETE ON agent_threads
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiAgentThread:'||OLD.id)
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiAgentThread:'||OLD.id;
 INSERT INTO sync_revisions VALUES('v:aiAgentThread:'||OLD.id,'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiAgentThread_INSERT AFTER INSERT ON agent_threads
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiAgentThread:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiAgentThread_UPDATE AFTER UPDATE ON agent_threads
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiAgentThread:'||NEW.id,0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiAgentThread_DELETE AFTER DELETE ON agent_threads
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiAgentThread:'||OLD.id,1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_purge_aiLink
 AFTER DELETE ON coach_reask_links
 WHEN EXISTS(SELECT 1 FROM sync_binding)
   OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:aiLink:'||json_array(OLD.parent_assistant_message_id,OLD.new_user_message_id))
 BEGIN
 DELETE FROM sync_revisions WHERE object_key='v:aiLink:'||json_array(OLD.parent_assistant_message_id,OLD.new_user_message_id);
 INSERT INTO sync_revisions VALUES('v:aiLink:'||json_array(OLD.parent_assistant_message_id,OLD.new_user_message_id),'forget','null','forget',datetime('now'));
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiLink_INSERT AFTER INSERT ON coach_reask_links
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiLink:'||json_array(NEW.parent_assistant_message_id,NEW.new_user_message_id),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiLink_UPDATE AFTER UPDATE ON coach_reask_links
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiLink:'||json_array(NEW.parent_assistant_message_id,NEW.new_user_message_id),0)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_aiLink_DELETE AFTER DELETE ON coach_reask_links
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (1)
 BEGIN
   INSERT INTO sync_changes(object_key,removed) VALUES('v:aiLink:'||json_array(OLD.parent_assistant_message_id,OLD.new_user_message_id),1)
     ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
 END;
CREATE TRIGGER IF NOT EXISTS sync_part_writing_drafts_INSERT AFTER INSERT ON writing_drafts
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ('v:draft:'||NEW.attempt_id) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES('v:draft:'||NEW.attempt_id,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_writing_drafts_UPDATE AFTER UPDATE ON writing_drafts
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ('v:draft:'||NEW.attempt_id) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES('v:draft:'||NEW.attempt_id,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_writing_drafts_DELETE AFTER DELETE ON writing_drafts
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ('v:draft:'||OLD.attempt_id) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES('v:draft:'||OLD.attempt_id,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_attempt_answers_INSERT AFTER INSERT ON attempt_answers
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ((SELECT CASE WHEN suite_id IS NULL THEN 'v:draft:'||id ELSE 'v:suite:'||suite_id END FROM attempts WHERE id=NEW.attempt_id AND (status IN ('draft','active') OR suite_id IS NOT NULL))) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES((SELECT CASE WHEN suite_id IS NULL THEN 'v:draft:'||id ELSE 'v:suite:'||suite_id END FROM attempts WHERE id=NEW.attempt_id AND (status IN ('draft','active') OR suite_id IS NOT NULL)),0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_attempt_answers_UPDATE AFTER UPDATE ON attempt_answers
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ((SELECT CASE WHEN suite_id IS NULL THEN 'v:draft:'||id ELSE 'v:suite:'||suite_id END FROM attempts WHERE id=NEW.attempt_id AND (status IN ('draft','active') OR suite_id IS NOT NULL))) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES((SELECT CASE WHEN suite_id IS NULL THEN 'v:draft:'||id ELSE 'v:suite:'||suite_id END FROM attempts WHERE id=NEW.attempt_id AND (status IN ('draft','active') OR suite_id IS NOT NULL)),0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_attempt_answers_DELETE AFTER DELETE ON attempt_answers
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ((SELECT CASE WHEN suite_id IS NULL THEN 'v:draft:'||id ELSE 'v:suite:'||suite_id END FROM attempts WHERE id=OLD.attempt_id AND (status IN ('draft','active') OR suite_id IS NOT NULL))) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES((SELECT CASE WHEN suite_id IS NULL THEN 'v:draft:'||id ELSE 'v:suite:'||suite_id END FROM attempts WHERE id=OLD.attempt_id AND (status IN ('draft','active') OR suite_id IS NOT NULL)),0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_reading_suite_items_INSERT AFTER INSERT ON reading_suite_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ('v:suite:'||NEW.suite_id) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES('v:suite:'||NEW.suite_id,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_reading_suite_items_UPDATE AFTER UPDATE ON reading_suite_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ('v:suite:'||NEW.suite_id) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES('v:suite:'||NEW.suite_id,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_reading_suite_items_DELETE AFTER DELETE ON reading_suite_items
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ('v:suite:'||OLD.suite_id) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES('v:suite:'||OLD.suite_id,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_reading_timer_states_INSERT AFTER INSERT ON reading_timer_states
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (coalesce('v:draft:'||NEW.attempt_id,'v:suite:'||NEW.suite_id,'v:endless:'||NEW.endless_id)) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES(coalesce('v:draft:'||NEW.attempt_id,'v:suite:'||NEW.suite_id,'v:endless:'||NEW.endless_id),0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_reading_timer_states_UPDATE AFTER UPDATE ON reading_timer_states
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (coalesce('v:draft:'||NEW.attempt_id,'v:suite:'||NEW.suite_id,'v:endless:'||NEW.endless_id)) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES(coalesce('v:draft:'||NEW.attempt_id,'v:suite:'||NEW.suite_id,'v:endless:'||NEW.endless_id),0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_reading_timer_states_DELETE AFTER DELETE ON reading_timer_states
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (coalesce('v:draft:'||OLD.attempt_id,'v:suite:'||OLD.suite_id,'v:endless:'||OLD.endless_id)) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES(coalesce('v:draft:'||OLD.attempt_id,'v:suite:'||OLD.suite_id,'v:endless:'||OLD.endless_id),0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_settings_INSERT AFTER INSERT ON settings
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (CASE WHEN NEW.namespace='listening_draft' THEN 'v:draft:'||NEW.key END) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES(CASE WHEN NEW.namespace='listening_draft' THEN 'v:draft:'||NEW.key END,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_settings_UPDATE AFTER UPDATE ON settings
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (CASE WHEN NEW.namespace='listening_draft' THEN 'v:draft:'||NEW.key END) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES(CASE WHEN NEW.namespace='listening_draft' THEN 'v:draft:'||NEW.key END,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_settings_DELETE AFTER DELETE ON settings
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND (CASE WHEN OLD.namespace='listening_draft' THEN 'v:draft:'||OLD.key END) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES(CASE WHEN OLD.namespace='listening_draft' THEN 'v:draft:'||OLD.key END,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_attempts_INSERT AFTER INSERT ON attempts
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ('v:suite:'||NEW.suite_id) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES('v:suite:'||NEW.suite_id,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_attempts_UPDATE AFTER UPDATE ON attempts
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ('v:suite:'||NEW.suite_id) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES('v:suite:'||NEW.suite_id,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
CREATE TRIGGER IF NOT EXISTS sync_part_attempts_DELETE AFTER DELETE ON attempts
 WHEN EXISTS(SELECT 1 FROM sync_binding) AND ('v:suite:'||OLD.suite_id) IS NOT NULL
 BEGIN INSERT INTO sync_changes(object_key,removed) VALUES('v:suite:'||OLD.suite_id,0)
   ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;


-- What a learner's development database held: learning rows, sync state and copies.
INSERT INTO vocabulary_items(id,term,normalized_term,created_at,updated_at) VALUES('wid-1','Alpha','alpha','2026-12-01','2026-12-01'),('wid-2','Beta','beta','2026-12-01','2026-12-01');
INSERT INTO vocabulary_answer_log(id,item_id,answered_at,recognition,grade) VALUES('log-1','wid-1','2026-12-02',1,1);
INSERT INTO vocabulary_list_metadata VALUES('list-1','wid-1','{}','2026-12-02');
INSERT INTO settings(namespace,key,value_json,updated_at) VALUES('frontend-preferences','vocabulary-custom-lists','[{"id":"c1","title":"Mine","members":["wid-1","wid-2"]}]','2026-12-02');
INSERT INTO attempts(schema_version,id,activity,mode,status,started_at,content_text,created_at,updated_at) VALUES(1,'at-1','writing','freeform','completed','2026-12-01','my essay','2026-12-01','2026-12-01');
INSERT INTO sync_binding VALUES(1,'old-generation',1);
INSERT INTO sync_changes(object_key,removed) VALUES('v:word:wid-1',0),('v:wordLog:log-1',0);
INSERT INTO sync_revisions VALUES('v:word:wid-1','h1','{"Document":{"body":{"id":"wid-1"},"parents":[]}}','head','2026-12-03');
INSERT INTO sync_revisions VALUES('v:word:wid-1','k1','{"Document":{"body":{"id":"wid-1","term":"old"},"parents":[]}}','kept','2026-12-03');
INSERT INTO sync_revisions VALUES('v:note:["frontend-preferences","vocabulary-custom-lists"]','k2','{"Document":{"body":{"key":"x"},"parents":[]}}','kept','2026-12-03');
INSERT INTO sync_revisions VALUES('v:list:l1','k3','{"Document":{"body":{"id":"l1","name":"n"},"parents":[]}}','kept','2026-12-03');
INSERT INTO sync_revisions VALUES('v:draft:at-9','p1','{"Document":{"body":{"id":"at-9"},"parents":[]}}','pending','2026-12-03');
INSERT INTO sync_revisions VALUES('v:aiMemory:m1','f1','null','forget','2026-12-03');
INSERT INTO sync_revisions VALUES('x:a:gone','q1','{"Removal":{"target":"a:gone"}}','request','2026-12-03');
