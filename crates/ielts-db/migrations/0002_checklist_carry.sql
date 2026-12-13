-- Fills the version 10 tables from version 9 rows. Runs once when a database is
-- upgraded and once when a version 9 backup is restored. Source rows are only
-- read: `daily:*` plans stay in place (see developer/docs/data-durability.md).

INSERT INTO checklist_lists (id, name, color, builtin, position, created_at, updated_at)
SELECT column1, column2, column3, 1, column4,
       strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
FROM (VALUES
  ('inbox', '收集箱', 'stone', 0),
  ('reading', '阅读', 'cobalt', 1),
  ('listening', '听力', 'grass', 2),
  ('writing', '写作', 'vermilion', 3),
  ('speaking', '口语', 'pink', 4),
  ('vocabulary', '词汇', 'mustard', 5));

WITH item AS (
  SELECT i.rowid AS seq, i.*, p.updated_at AS plan_updated_at, substr(i.plan_id, 7) AS day,
         json_valid(i.skill_probe) AND substr(i.skill_probe, 1, 1) = '{' AS is_probe,
         CASE WHEN json_valid(i.skill_probe) AND substr(i.skill_probe, 1, 1) = '{'
              THEN COALESCE(json_extract(i.skill_probe, '$.skillKey'), '')
              ELSE i.skill_probe END AS skill
  FROM study_plan_items i JOIN study_plans p ON p.id = i.plan_id
  WHERE i.plan_id GLOB 'daily:[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
)
INSERT INTO checklist_tasks (id, list_id, position, title, due_date, estimated_minutes, origin, skill_probe,
                             why_text, status, closed_at, armed_at, created_at, updated_at)
SELECT id,
       CASE
         WHEN skill = 'dictation' THEN 'vocabulary'
         WHEN skill = 'reading' OR skill LIKE 'reading.%' THEN 'reading'
         WHEN skill = 'listening' OR skill LIKE 'listening.%' THEN 'listening'
         WHEN skill = 'writing' OR skill LIKE 'writing.%' THEN 'writing'
         ELSE 'inbox'
       END,
       row_number() OVER (ORDER BY seq),
       CASE WHEN is_probe THEN '' ELSE why_text END,
       day, estimated_minutes,
       CASE WHEN is_probe THEN 'rule' ELSE 'user' END,
       CASE WHEN is_probe THEN skill_probe END,
       CASE WHEN is_probe THEN why_text END,
       CASE WHEN done = 1 THEN 'done' ELSE 'open' END,
       CASE WHEN done = 1 THEN plan_updated_at END,
       CASE WHEN skill <> 'manual' THEN created_at END,
       created_at, plan_updated_at
FROM item ORDER BY seq;

-- Today's suggestions may already have been dealt with before the upgrade.
INSERT INTO settings (namespace, key, value_json, updated_at)
SELECT 'checklist', 'seeded_day', json_quote(max(substr(id, 7))), max(updated_at)
FROM study_plans WHERE id GLOB 'daily:[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
HAVING count(*) > 0
ON CONFLICT(namespace, key) DO NOTHING;
