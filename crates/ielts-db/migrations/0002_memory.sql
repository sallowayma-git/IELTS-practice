-- Schema version 10: one memory per word, and the learner's own passage
-- ratings. Adds tables only. `migrate::carry_vocabulary_memory` fills
-- vocabulary_memory from vocabulary_review_state, which stays as it is.

-- No row = a word that was never reviewed. The lists a word belongs to do not
-- matter: it is remembered once.
CREATE TABLE vocabulary_memory (
  item_id TEXT PRIMARY KEY NOT NULL REFERENCES vocabulary_items(id) ON DELETE CASCADE,
  -- Days until recall falls to 90% (FSRS).
  stability REAL NOT NULL CHECK (stability > 0),
  difficulty REAL NOT NULL CHECK (difficulty BETWEEN 1 AND 10),
  interval_days INTEGER NOT NULL CHECK (interval_days >= 1),
  due_at TEXT NOT NULL,
  last_reviewed_at TEXT NOT NULL,
  -- 0 forgot, 1 vague, 2 good, 3 easy.
  last_grade INTEGER NOT NULL CHECK (last_grade BETWEEN 0 AND 3),
  -- Good or easy reviews in a row.
  correct_count INTEGER NOT NULL DEFAULT 0 CHECK (correct_count >= 0),
  lapses INTEGER NOT NULL DEFAULT 0 CHECK (lapses >= 0)
);

CREATE INDEX idx_vocabulary_memory_due ON vocabulary_memory(due_at);

CREATE TRIGGER trg_delete_gate_vocabulary_memory
BEFORE DELETE ON vocabulary_memory
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: vocabulary_memory may only be deleted through an explicit user path');
END;

-- Only what the learner pressed. The queue itself is computed from attempts and
-- these rows, so a deleted attempt or rating needs no repair.
CREATE TABLE practice_review_ratings (
  asset_id TEXT NOT NULL REFERENCES practice_assets(id) ON DELETE CASCADE,
  -- Local calendar day; the last rating of a day replaces the earlier one.
  rated_day TEXT NOT NULL CHECK (rated_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
  grade INTEGER NOT NULL CHECK (grade BETWEEN 0 AND 3),
  rated_at TEXT NOT NULL,
  PRIMARY KEY (asset_id, rated_day)
);

CREATE TRIGGER trg_delete_gate_practice_review_ratings
BEFORE DELETE ON practice_review_ratings
WHEN COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: practice_review_ratings may only be deleted through an explicit user path');
END;
