-- One row per vocabulary answer, including retest answers that do not schedule
-- the word. `id` is the client request UUID, so a replayed request is idempotent.
-- list_id '' is the global scope, as in vocabulary_review_state.
CREATE TABLE vocabulary_answer_log (
  id TEXT PRIMARY KEY NOT NULL,
  item_id TEXT NOT NULL,
  list_id TEXT NOT NULL DEFAULT '' CHECK (length(list_id) <= 512),
  session_id TEXT,
  answered_at TEXT NOT NULL,
  recognition INTEGER NOT NULL CHECK (recognition BETWEEN 0 AND 3),
  grade INTEGER NOT NULL CHECK (grade BETWEEN 0 AND 3),
  spelling_answer TEXT,
  spelling_misses INTEGER NOT NULL DEFAULT 0,
  skipped INTEGER NOT NULL DEFAULT 0 CHECK (skipped IN (0, 1)),
  cycle_type TEXT CHECK (cycle_type IS NULL OR cycle_type IN ('normal', 'easy_verification')),
  intra_cycles INTEGER NOT NULL DEFAULT 0,
  final INTEGER NOT NULL DEFAULT 0 CHECK (final IN (0, 1)),
  FOREIGN KEY (item_id) REFERENCES vocabulary_items(id) ON DELETE CASCADE
);

CREATE INDEX idx_vocabulary_answer_log_item
  ON vocabulary_answer_log(item_id, list_id, answered_at);
