-- Both course notes and standalone examples feed the same term index.
-- A non-null hash binds a note to a specific installed passage revision.
CREATE TEMP TABLE expression_notes AS
WITH notes AS (
  SELECT key AS asset, value AS note FROM json_each(?1) WHERE value->>'sha256' IS NOT NULL
)
SELECT 'reading' AS source, asset, note->>'sha256' AS hash, '' AS title,
       pair.value->>'id' AS question, pair.value->>'from' AS term,
       pair.value->>'to' AS alternative, pair.value->>'why' AS gloss,
       EXISTS(SELECT 1 FROM json_each(note,'$.points') p
              WHERE p.value->>'id'=pair.value->>'id') AS core,
       '' AS category, '' AS frequency, '' AS difficulty, NULL AS detail
FROM notes, json_each(note,'$.pairs') pair
UNION ALL
SELECT 'reading', asset, note->>'sha256', '', '', word.value->>'term', '',
       word.value->>'meaning', 0, '', '', '', NULL
FROM notes, json_each(note,'$.words') word
UNION ALL
SELECT 'reading', 'context:' || (value->>'title'), NULL, value->>'title', '',
       value->>'term', value->>'alternative',
       (value->>'meaning') || ' → ' || (value->>'translation'),
       value->>'core', 'P' || (value->>'part'),
       CASE WHEN json_type(value,'$.other')='object' THEN 'high' ELSE '' END,
       value->>'difficulty', value
FROM json_each(?2,'$.pairs')
UNION ALL
SELECT 'vocabulary', 'unit:' || (u.value->>'id'), NULL, u.value->>'title', '',
       w.value->>'term', '', w.value->>'meaning', coalesce(w.value->>'core',0),
       'P' || (u.value->>'part'),
       CASE WHEN w.value->>'articleCount' >= 2 THEN 'high' ELSE '' END,
       '', w.value
FROM json_each(?2,'$.units') u, json_each(u.value,'$.words') w
