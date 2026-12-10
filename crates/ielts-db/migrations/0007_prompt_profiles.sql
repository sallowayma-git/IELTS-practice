-- Learner prompt customization: whole-set profiles of per-feature guidance that
-- is appended to a built-in system prompt. Replaces the writing_prompts bank.
DROP TABLE writing_prompts;

CREATE TABLE prompt_profiles (
  id TEXT PRIMARY KEY NOT NULL,
  name TEXT,
  is_active INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0, 1)),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE UNIQUE INDEX idx_prompt_profiles_one_active
  ON prompt_profiles(is_active)
  WHERE is_active = 1;

CREATE TABLE prompt_profile_items (
  profile_id TEXT NOT NULL REFERENCES prompt_profiles(id) ON DELETE CASCADE,
  point_id TEXT NOT NULL,
  body TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (profile_id, point_id)
);
