#[derive(serde::Deserialize)]
pub(super) struct CoreWord {
    pub word: String,
    pub meaning: String,
    pub phonetic: Option<String>,
    pub example: Option<String>,
    pub freq: Option<f64>,
}

pub(super) fn bundled_words() -> crate::DbResult<Vec<CoreWord>> {
    serde_json::from_str(include_str!("../../../../assets/wordlists/ielts_core.json"))
        .map_err(|error| crate::DbError::Validation(error.to_string()))
}

pub(super) fn bundled_word_positions() -> crate::DbResult<std::collections::HashMap<String, usize>>
{
    let mut positions = std::collections::HashMap::new();
    for (position, word) in bundled_words()?.into_iter().enumerate() {
        positions
            .entry(crate::normalize_term(&word.word))
            .or_insert(position);
    }
    Ok(positions)
}

pub fn initialize_core_words(conn: &rusqlite::Connection) -> crate::DbResult<()> {
    const KEY: &str = "core-lexicon-v1";
    const DETAILS_KEY: &str = "core-lexicon-details-v1";
    super::progress::repair_stored_default(conn)?;
    if crate::get_setting(conn, "vocabulary", DETAILS_KEY)?.is_some() {
        return Ok(());
    }
    let seeded = crate::get_setting(conn, "vocabulary", KEY)?.is_some();
    let core = bundled_words()?;
    let tx = conn.unchecked_transaction()?;
    let now = chrono::Utc::now().to_rfc3339();
    let mut seen = std::collections::HashSet::new();
    {
        let mut insert = tx.prepare(
            "INSERT INTO vocabulary_items
                (id, term, normalized_term, definition, phonetic, example, tags_json, created_at, updated_at)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, '[\"ielts-core\"]', ?7, ?7
             WHERE NOT EXISTS (
                SELECT 1 FROM vocabulary_items WHERE normalized_term = ?3
             )",
        )?;
        let mut tag_existing = tx.prepare(
            "UPDATE vocabulary_items
             SET tags_json = json_insert(COALESCE(tags_json, '[]'), '$[#]', 'ielts-core')
             WHERE normalized_term = ?1 AND NOT EXISTS (
                 SELECT 1 FROM json_each(vocabulary_items.tags_json) WHERE value = 'ielts-core'
             )",
        )?;
        let mut fill_details = tx.prepare(
            "UPDATE vocabulary_items SET phonetic = COALESCE(phonetic, ?2), example = COALESCE(example, ?3)
             WHERE normalized_term = ?1 AND EXISTS (
                 SELECT 1 FROM json_each(vocabulary_items.tags_json) WHERE value = 'ielts-core'
             )",
        )?;
        for (index, word) in core.iter().enumerate() {
            let term = word.word.trim();
            let normalized = crate::normalize_term(term);
            if normalized.is_empty() || !seen.insert(normalized.clone()) {
                continue;
            }
            let phonetic = word
                .phonetic
                .as_deref()
                .filter(|value| !value.trim().is_empty());
            let example = word
                .example
                .as_deref()
                .filter(|value| !value.trim().is_empty());
            if seeded {
                fill_details.execute(rusqlite::params![normalized, phonetic, example])?;
                continue;
            }
            let inserted = insert.execute(rusqlite::params![
                format!("vocab-core-{index:05}"),
                term,
                normalized,
                word.meaning.trim(),
                phonetic,
                example,
                now
            ])?;
            if inserted == 0 {
                tag_existing.execute([&normalized])?;
                fill_details.execute(rusqlite::params![normalized, phonetic, example])?;
            }
        }
    }
    tx.execute(
        "INSERT OR IGNORE INTO vocabulary_review_state (item_id)
         SELECT id FROM vocabulary_items WHERE id LIKE 'vocab-core-%'",
        [],
    )?;
    crate::upsert_setting(&tx, "vocabulary", KEY, &serde_json::Value::Bool(true))?;
    crate::upsert_setting(
        &tx,
        "vocabulary",
        DETAILS_KEY,
        &serde_json::Value::Bool(true),
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_one_complete_lexicon_once_without_duplicating_personal_words() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let word = crate::upsert_vocab(
            &conn,
            &crate::UpsertVocabCommand {
                id: None,
                term: "Emperor".into(),
                definition: Some("my definition".into()),
                phonetic: None,
                part_of_speech: None,
                example: None,
                source_asset_id: None,
                source_attempt_id: None,
                tags: vec!["reading".into()],
            },
        )
        .unwrap();
        initialize_core_words(&conn).unwrap();
        initialize_core_words(&conn).unwrap();
        let saved = crate::get_vocab(&conn, &word.id).unwrap();
        assert_eq!(saved.definition.as_deref(), Some("my definition"));
        assert_eq!(saved.phonetic.as_deref(), Some("'empәrә"));
        assert!(saved
            .example
            .as_deref()
            .unwrap()
            .starts_with("The emperor's"));
        assert!(
            saved.tags.contains(&"reading".into()) && saved.tags.contains(&"ielts-core".into())
        );
        let (items, distinct, review_rows): (i64, i64, i64) = conn
            .query_row(
                "SELECT count(*), count(DISTINCT normalized_term),
                (SELECT count(*) FROM vocabulary_review_state) FROM vocabulary_items",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert!(items > 3000);
        assert_eq!(items, distinct);
        assert_eq!(items, review_rows);
    }
}
