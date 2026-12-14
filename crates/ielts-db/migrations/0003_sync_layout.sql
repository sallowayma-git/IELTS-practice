-- Schema 11.
-- Which layout of the sync tables this database has. Layout 3 is the final
-- structure; an older value, or no such table, marks a development build that
-- is brought up to it when it is opened.
CREATE TABLE sync_layout (
    singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
    layout INTEGER NOT NULL
);
INSERT INTO sync_layout VALUES (1, 3);

-- One row per revision and role: the same revision can be both a conflict
-- copy and an ancestor.
CREATE TABLE sync_revisions (
    object_key TEXT NOT NULL,
    revision TEXT NOT NULL,
    payload TEXT NOT NULL CHECK(json_valid(payload)),
    state TEXT NOT NULL CHECK(state IN ('head','prior','pending','kept','archive','forget','request','seen')),
    saved_at TEXT NOT NULL,
    PRIMARY KEY (object_key,revision,state)
);
CREATE UNIQUE INDEX sync_one_head ON sync_revisions(object_key) WHERE state='head';
CREATE INDEX sync_review_queue ON sync_revisions(state,saved_at);

