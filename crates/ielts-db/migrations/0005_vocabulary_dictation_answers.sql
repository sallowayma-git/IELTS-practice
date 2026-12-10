ALTER TABLE vocabulary_answer_log ADD COLUMN answer_mode TEXT NOT NULL DEFAULT 'review'
  CHECK (answer_mode IN ('review', 'dictation'));

CREATE INDEX idx_vocabulary_dictation_mistakes
  ON vocabulary_answer_log(item_id)
  WHERE answer_mode = 'dictation' AND skipped = 0 AND spelling_misses = 1;
