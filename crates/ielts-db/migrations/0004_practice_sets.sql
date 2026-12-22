-- Schema 12: papers the learner writes, and sets that mix subjects.

-- One paper being edited. The draft is the only thing the editor changes.
CREATE TABLE authored_exams (
  id TEXT PRIMARY KEY NOT NULL,
  activity TEXT NOT NULL CHECK (activity IN ('reading','listening')),
  title TEXT NOT NULL,
  draft_json TEXT NOT NULL CHECK (json_valid(draft_json)),
  -- Counts saves; a save names the revision it was based on.
  revision INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
  -- The revision the newest version was published from. NULL: never published.
  published_revision INTEGER,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  deleted_at TEXT
);

-- What was published. Immutable: attempts point at these assets for good.
CREATE TABLE authored_versions (
  asset_id TEXT PRIMARY KEY NOT NULL REFERENCES practice_assets(id),
  exam_id TEXT NOT NULL REFERENCES authored_exams(id),
  version INTEGER NOT NULL CHECK (version >= 1),
  -- The exam page's payload. The file behind practice_assets.content_ref is a
  -- copy of it and can always be written again.
  payload_json TEXT NOT NULL CHECK (json_valid(payload_json)),
  created_at TEXT NOT NULL,
  UNIQUE (exam_id, version)
);

CREATE TABLE practice_sets (
  id TEXT PRIMARY KEY NOT NULL,
  title TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  deleted_at TEXT
);

CREATE TABLE practice_set_items (
  set_id TEXT NOT NULL REFERENCES practice_sets(id) ON DELETE CASCADE,
  position INTEGER NOT NULL CHECK (position >= 0),
  -- For an authored paper any of its versions; starting the set takes the newest.
  asset_id TEXT NOT NULL REFERENCES practice_assets(id),
  PRIMARY KEY (set_id, position)
);

-- One run through a set.
CREATE TABLE practice_set_sessions (
  id TEXT PRIMARY KEY NOT NULL,
  set_id TEXT NOT NULL REFERENCES practice_sets(id),
  title TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('active','completed','cancelled')),
  started_at TEXT NOT NULL,
  -- When it was finished or cancelled. NULL while active.
  ended_at TEXT
);

-- Frozen members of that run. An ordinary attempt on asset_id goes to the member
-- opened most recently before it was submitted; it is linked once and then kept.
CREATE TABLE practice_set_session_items (
  session_id TEXT NOT NULL REFERENCES practice_set_sessions(id) ON DELETE CASCADE,
  position INTEGER NOT NULL CHECK (position >= 0),
  activity TEXT NOT NULL CHECK (activity IN ('reading','listening','writing')),
  asset_id TEXT NOT NULL REFERENCES practice_assets(id),
  title TEXT NOT NULL,
  opened_at TEXT,
  attempt_id TEXT REFERENCES attempts(id) ON DELETE SET NULL,
  submitted_at TEXT,
  PRIMARY KEY (session_id, position)
);
CREATE INDEX idx_practice_set_sessions_status ON practice_set_sessions(status, started_at);
CREATE UNIQUE INDEX idx_practice_set_session_items_attempt
  ON practice_set_session_items(attempt_id) WHERE attempt_id IS NOT NULL;
