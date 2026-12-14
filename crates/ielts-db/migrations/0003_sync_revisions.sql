-- Part of schema 11. Credentials never enter SQLite.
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
