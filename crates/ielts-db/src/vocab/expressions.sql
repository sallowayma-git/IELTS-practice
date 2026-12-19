-- A term lookup returns both directions and senses. A training catalog
-- requests either definitions or alternatives. Never conflate the two.
WITH members AS (
  SELECT s.key AS book, v.term, v.normalized_term, v.definition,
         lower(trim(m.value->>'synonymGroup')) AS group_name
  FROM settings s, json_each(s.value_json) m JOIN vocabulary_items v ON v.id=m.key
  WHERE (?1 IS NOT NULL OR NOT ?2) AND s.namespace='vocabulary-list-content' AND m.type='object'
    AND trim(m.value->>'synonymGroup')<>''
), grouped AS (
  SELECT *, first_value(term) OVER (
    PARTITION BY book,group_name ORDER BY normalized_term
  ) AS anchor FROM members
), entries(source,origin,title,question,term,alternative,gloss,core,category,frequency,difficulty,detail) AS (
  SELECT n.source, n.asset, coalesce(a.title,n.title), n.question, n.term, n.alternative,
         n.gloss, n.core, coalesce(a.category,n.category), coalesce(a.frequency,n.frequency),
         coalesce(a.difficulty,n.difficulty), n.detail
  FROM expression_notes n LEFT JOIN practice_assets a
    ON n.hash IS NOT NULL AND a.id=n.asset AND a.activity='reading'
   AND a.metadata_json->>'sha256'=n.hash
  WHERE n.hash IS NULL OR a.id IS NOT NULL
  UNION ALL
  SELECT 'writing', e.attempt_id, coalesce(a.title_snapshot,'写作复盘'), '',
         s.value->>'term', alt.value, coalesce(s.value->>'gloss',''), 0, '', '', '', NULL
  FROM writing_evaluations e JOIN attempts a ON a.id=e.attempt_id,
       json_each(CASE WHEN json_valid(e.result_json) THEN e.result_json END,'$.lexical.synonyms') s,
       json_each(CASE WHEN s.type='object' THEN s.value END,'$.alternatives') alt
  WHERE (?1 IS NOT NULL OR NOT ?2)
    AND alt.type='text' AND trim(alt.value)<>'' AND s.value->>'term' IS NOT NULL
  UNION ALL
  SELECT 'vocabulary', book, group_name, '', anchor, term, coalesce(definition,''), 0, '', '', '', NULL
  FROM grouped WHERE term<>anchor
  UNION ALL
  SELECT CASE WHEN a.activity='listening' OR EXISTS (
           SELECT 1 FROM settings WHERE namespace='vocabulary-spelling' AND key=v.id
         ) THEN 'listening' ELSE 'vocabulary' END,
         v.id, coalesce(a.title_snapshot,'词汇书'), '', v.term, '', v.definition, 0, '', '', '', NULL
  FROM vocabulary_items v LEFT JOIN attempts a ON a.id=v.source_attempt_id
  WHERE (?1 IS NOT NULL OR ?2) AND trim(v.definition)<>''
)
SELECT DISTINCT * FROM entries
WHERE (?1 IS NULL AND (alternative='')=?2)
   OR term=?1 COLLATE NOCASE OR alternative=?1 COLLATE NOCASE
ORDER BY source, origin, question, term, alternative
