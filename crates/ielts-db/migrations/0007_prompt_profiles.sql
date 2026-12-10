-- Learner prompt customization: whole-set profiles of per-feature guidance that
-- is appended to a built-in system prompt. Replaces the writing_prompts bank.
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

-- The old bank could activate one prompt per task. Keep both selections
-- together in the single active profile and each inactive prompt separately.
-- An inactive-only bank needs an empty active profile so the first save
-- does not reuse an archived prompt.
INSERT INTO prompt_profiles (id, name, is_active, created_at, updated_at)
SELECT 'legacy-writing:active',
       CASE WHEN MAX(is_active) = 1 THEN 'Legacy writing prompts' END,
       1,
       COALESCE(MIN(created_at) FILTER (WHERE is_active = 1), MIN(created_at)),
       COALESCE(MAX(updated_at) FILTER (WHERE is_active = 1), MAX(updated_at))
FROM writing_prompts
HAVING COUNT(*) > 0;

INSERT INTO prompt_profiles (id, name, is_active, created_at, updated_at)
SELECT 'legacy-writing:prompt:' || id,
       substr((CASE task_type WHEN 'task1' THEN 'Task 1: ' ELSE 'Task 2: ' END) || version, 1, 40),
       0, created_at, updated_at
FROM writing_prompts
WHERE is_active = 0;

INSERT INTO prompt_profile_items (profile_id, point_id, body, updated_at)
SELECT CASE is_active WHEN 1 THEN 'legacy-writing:active' ELSE 'legacy-writing:prompt:' || id END,
       CASE task_type WHEN 'task1' THEN 'writing.task1_scoring' ELSE 'writing.task2_scoring' END,
       body, updated_at
FROM writing_prompts;

DROP TABLE writing_prompts;
