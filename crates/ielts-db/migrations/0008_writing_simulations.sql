-- A writing simulation owns one clock and two ordinary writing attempts.
-- Keep original topic ids and categories even when the catalog is changed.
CREATE TABLE writing_simulations (
  id TEXT PRIMARY KEY NOT NULL,
  start_request_id TEXT NOT NULL UNIQUE,
  task1_attempt_id TEXT UNIQUE REFERENCES attempts(id) ON DELETE SET NULL,
  task2_attempt_id TEXT UNIQUE REFERENCES attempts(id) ON DELETE SET NULL,
  task1_topic_id TEXT NOT NULL,
  task2_topic_id TEXT NOT NULL,
  task1_topic_category TEXT NOT NULL,
  task2_topic_category TEXT NOT NULL,
  task1_revision INTEGER NOT NULL DEFAULT 0 CHECK (task1_revision >= 0),
  task2_revision INTEGER NOT NULL DEFAULT 0 CHECK (task2_revision >= 0),
  started_at TEXT NOT NULL,
  deadline_at TEXT NOT NULL CHECK (deadline_at > started_at),
  submitted_at TEXT,
  submitted_by TEXT,
  CHECK (task1_attempt_id IS NULL OR task2_attempt_id IS NULL OR task1_attempt_id <> task2_attempt_id),
  CHECK ((submitted_at IS NULL AND submitted_by IS NULL) OR (
    submitted_at IS NOT NULL AND submitted_by IS NOT NULL AND (
      (submitted_by = 'manual' AND submitted_at >= started_at AND submitted_at < deadline_at)
      OR (submitted_by = 'timeout' AND submitted_at = deadline_at)
    )
  ))
);

CREATE INDEX idx_writing_simulations_open_deadline
  ON writing_simulations(deadline_at, id) WHERE submitted_at IS NULL;

CREATE TRIGGER trg_writing_simulation_protect_open_attempt
BEFORE DELETE ON attempts
WHEN EXISTS (
  SELECT 1 FROM writing_simulations
  WHERE submitted_at IS NULL AND (task1_attempt_id = OLD.id OR task2_attempt_id = OLD.id)
)
BEGIN
  SELECT RAISE(ABORT, 'active writing simulation attempts cannot be deleted');
END;

CREATE TRIGGER trg_writing_simulation_remove_empty
AFTER UPDATE OF task1_attempt_id, task2_attempt_id ON writing_simulations
WHEN NEW.task1_attempt_id IS NULL AND NEW.task2_attempt_id IS NULL
BEGIN
  DELETE FROM writing_simulations WHERE id = NEW.id;
END;
