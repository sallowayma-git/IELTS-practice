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
