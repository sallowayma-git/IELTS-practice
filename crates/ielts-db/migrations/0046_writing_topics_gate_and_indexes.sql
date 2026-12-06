-- Version 46: user-authored writing topics join the raw-data delete gate, and the
-- attempt_annotations FK column gets its missing index.
--
-- `writing_topics` holds official (reseedable) and user-authored prompts
-- (`is_official = 0`). The latter cannot be regenerated, yet
-- `writing_topics.asset_id` cascades from `practice_assets`, so any content
-- prune of an asset silently deleted a learner's own prompt. SQLite fires child
-- delete triggers on FK cascades, so this trigger also blocks that path.
-- Official rows stay deletable so reseeding keeps working unchanged.

CREATE TRIGGER IF NOT EXISTS trg_delete_gate_writing_topics
BEFORE DELETE ON writing_topics
WHEN OLD.is_official = 0
 AND COALESCE((SELECT open FROM delete_gate WHERE singleton = 1), 0) = 0
BEGIN
  SELECT RAISE(ABORT, 'delete_gate: writing_topics may only be deleted through an explicit user path');
END;

-- Queried by attempt_id (history detail, archive delete) and probed by the
-- ON DELETE CASCADE from attempts; only idx_annotations_asset existed.
CREATE INDEX IF NOT EXISTS idx_annotations_attempt ON attempt_annotations(attempt_id);
