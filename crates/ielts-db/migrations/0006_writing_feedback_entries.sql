CREATE TABLE writing_feedback_entries (
  id TEXT PRIMARY KEY NOT NULL,
  attempt_id TEXT NOT NULL REFERENCES attempts(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('note', 'revision')),
  body TEXT NOT NULL CHECK (length(CAST(body AS BLOB)) BETWEEN 1 AND 65536),
  anchor_start INTEGER,
  anchor_end INTEGER,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1 CHECK (typeof(revision) = 'integer' AND revision BETWEEN 1 AND 4294967295),
  CHECK (
    (anchor_start IS NULL AND anchor_end IS NULL) OR
    (anchor_start IS NOT NULL AND anchor_end IS NOT NULL AND
     kind = 'note' AND anchor_start >= 0 AND anchor_start < anchor_end AND anchor_end <= 4294967295)
  )
);

CREATE INDEX idx_writing_feedback_entries_attempt
ON writing_feedback_entries(attempt_id, updated_at DESC, id);
