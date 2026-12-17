use super::{list_metadata, read_memory, store_memory, ReviewState};
use crate::review_schedule::parse_instant;
use crate::{
    get_setting, normalize_term, upsert_setting, upsert_vocab, DbError, DbResult,
    UpsertVocabCommand,
};
use chrono::DateTime;
use ielts_domain::srs::{Grade, Memory};
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

const PREFERENCES: &str = "frontend-preferences";
const CONTENT: &str = "vocabulary-list-content";
const ORDER: &str = "vocabulary-list-order";
const LISTS: &str = "vocabulary-custom-lists";
const NOTES: &str = "vocabulary-notes";
const READING_LIST: &str = "reading-highlights";
const READING_SOURCES: &str = "reading-vocabulary-occurrences";
const STUDY_LIMITS: [(&str, &str, u64, u64, u64); 3] = [
    ("dailyNew", "newLimit", 0, 200, 20),
    ("reviewLimit", "reviewLimit", 1, 300, 100),
    ("masteryCount", "masteryCount", 1, 10, 4),
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[serde(rename = "type")]
    kind: String,
    version: String,
    list_id: String,
    name: Option<String>,
    config: Map<String, Value>,
    words: Vec<Word>,
    #[serde(default)]
    cleared: bool,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Word {
    word: String,
    meaning: String,
    phonetic: Option<String>,
    example: Option<String>,
    note: Option<String>,
    // SM-2 exports carry ease, interval and repetitions; newer ones the memory itself.
    ease_factor: Option<f64>,
    interval: Option<f64>,
    repetitions: Option<u32>,
    stability: Option<f64>,
    difficulty: Option<f64>,
    last_grade: Option<u8>,
    correct_count: Option<u32>,
    lapses: Option<u32>,
    #[serde(default)]
    last_reviewed: Value,
    #[serde(default)]
    next_review: Value,
    #[serde(flatten)]
    source_fields: Map<String, Value>,
}

fn validation(message: &str) -> DbError {
    DbError::Validation(message.into())
}

fn review_date(value: &Value) -> DbResult<Option<String>> {
    match value {
        Value::Null => Ok(None),
        Value::String(date) if date.trim().is_empty() => Ok(None),
        Value::String(date) => DateTime::parse_from_rfc3339(date)
            .map(|date| Some(date.to_rfc3339()))
            .map_err(|_| validation("invalid vocabulary review date")),
        Value::Number(ms) => ms
            .as_i64()
            .and_then(DateTime::from_timestamp_millis)
            .map(|date| Some(date.to_rfc3339()))
            .ok_or_else(|| validation("invalid vocabulary review timestamp")),
        _ => Err(validation("invalid vocabulary review date")),
    }
}

/// The memory an exported word stands for; `None` for a word never reviewed.
fn word_review(word: &Word) -> DbResult<Option<ReviewState>> {
    let last_reviewed = review_date(&word.last_reviewed)?;
    let due = review_date(&word.next_review)?;
    let Some(last_reviewed_at) = last_reviewed else {
        return Ok(None);
    };
    let interval = word.interval.filter(|interval| *interval >= 0.0);
    let memory = match (word.stability, word.difficulty) {
        (Some(stability), Some(difficulty)) => {
            Memory { stability: stability.max(0.001), difficulty: difficulty.clamp(1.0, 10.0) }
        }
        _ => Memory::from_sm2(word.ease_factor.unwrap_or(2.5).clamp(1.3, 3.0), interval.unwrap_or(1.0)),
    };
    // Like the schema upgrade: only a failed review leaves no repetitions.
    let last_grade = match word.last_grade {
        Some(grade) => Grade::try_from(grade).map_err(|error| validation(&error))?,
        None if word.repetitions.unwrap_or_default() == 0 => Grade::Forgot,
        None => Grade::Good,
    };
    Ok(Some(ReviewState {
        stability: memory.stability,
        difficulty: memory.difficulty,
        interval_days: interval.map_or_else(|| memory.interval_days(), |days| days.round().max(1.0) as u32),
        due_at: due.unwrap_or_else(|| last_reviewed_at.clone()),
        last_reviewed_at,
        last_grade,
        correct_count: word.correct_count.unwrap_or_default(),
        lapses: word.lapses.unwrap_or_default(),
    }))
}

/// A word has one memory: an import replaces it only with a later review.
fn import_memory(conn: &Connection, item_id: &str, review: &ReviewState) -> DbResult<()> {
    let later = match read_memory(conn, item_id)? {
        Some(current) => parse_instant(&review.last_reviewed_at)? > parse_instant(&current.last_reviewed_at)?,
        None => true,
    };
    if later {
        conn.execute("DELETE FROM sync_schedules WHERE item_id=?1", [item_id])?;
        store_memory(conn, item_id, review)?;
    }
    Ok(())
}

pub(super) fn list_tag(id: &str) -> Option<&'static str> {
    match id {
        "default" => Some("ielts-core"),
        "spelling-errors-p1" => Some("listening-spelling-p1"),
        "spelling-errors-p4" => Some("listening-spelling-p4"),
        "spelling-errors-master" => Some("listening-spelling"),
        "custom" => Some("custom"),
        "reading-highlights" => Some("reading"),
        "listening" => Some("listening"),
        _ => None,
    }
}

fn load_value(conn: &Connection, key: &str) -> DbResult<Value> {
    Ok(get_setting(conn, PREFERENCES, key)?.map_or(Value::Null, |entry| entry.value))
}

fn replace_word(
    conn: &Connection,
    word: &Word,
    old: Option<&crate::VocabularyItem>,
    tag: Option<&str>,
) -> DbResult<String> {
    let term = word.word.trim();
    if let Some(item) = old.filter(|item| {
        item.definition.is_some()
            && (item.phonetic.is_some() || word.phonetic.is_none())
            && (item.example.is_some() || word.example.is_none())
            && tag.is_none_or(|tag| item.tags.iter().any(|current| current == tag))
    }) {
        return Ok(item.id.clone());
    }
    let item = upsert_vocab(
        conn,
        &UpsertVocabCommand {
            id: old.map(|item| item.id.clone()),
            term: old
                .as_ref()
                .map_or_else(|| term.into(), |item| item.term.clone()),
            definition: old
                .as_ref()
                .and_then(|item| item.definition.clone())
                .or_else(|| Some(word.meaning.trim().into())),
            phonetic: old
                .as_ref()
                .and_then(|item| item.phonetic.clone())
                .or_else(|| word.phonetic.clone()),
            part_of_speech: None,
            example: old
                .as_ref()
                .and_then(|item| item.example.clone())
                .or_else(|| word.example.clone()),
            source_asset_id: None,
            source_attempt_id: None,
            tags: tag.into_iter().map(str::to_owned).collect(),
        },
    )?;
    Ok(item.id)
}

pub fn restore(conn: &Connection, mut data: Progress) -> DbResult<String> {
    if data.words.len() > 50_000 {
        return Err(validation("vocabulary backup has more than 50000 words"));
    }
    for (source, _, min, max, fallback) in STUDY_LIMITS {
        let value = data.config.get(source).and_then(Value::as_f64)
            .map_or(fallback, |value| value.floor().clamp(min as f64, max as f64) as u64);
        data.config.insert(source.into(), json!(value));
    }
    let notify = data.config.get("notify").and_then(Value::as_bool).unwrap_or(true);
    let theme = data.config.get("theme").and_then(Value::as_str)
        .filter(|theme| matches!(*theme, "auto" | "light" | "dark")).unwrap_or("auto");
    let theme = json!(theme);
    data.config.insert("theme".into(), theme);
    data.config.insert("notify".into(), json!(notify));
    let active_list = data.list_id.trim().to_owned();
    repair_imported_default(&mut data)?;
    let tx = conn.unchecked_transaction()?;
    restore_list(&tx, data, RestoreMode::Replace)?;
    upsert_setting(
        &tx,
        PREFERENCES,
        "vocabulary-active-list",
        &json!(active_list),
    )?;
    tx.commit()?;
    Ok(active_list)
}

pub fn restore_payload(conn: &Connection, payload: Value) -> DbResult<String> {
    let data = serde_json::from_value(payload).map_err(|error| validation(&error.to_string()))?;
    restore(conn, data)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RestoreMode {
    Replace,
    UpdateFromBackup,
}

fn is_spelling_placeholder(meaning: &str) -> bool {
    meaning.trim_start().starts_with("你曾拼写为:")
}

fn is_polluted_default(meanings: impl Iterator<Item = impl AsRef<str>>) -> bool {
    let (polluted, total) = meanings.fold((0, 0), |(polluted, total), meaning| {
        (
            polluted + usize::from(is_spelling_placeholder(meaning.as_ref())),
            total + 1,
        )
    });
    total > 0 && polluted * 5 >= total * 3
}

fn bundled_progress_words() -> DbResult<Vec<Word>> {
    let mut seen = std::collections::HashSet::new();
    Ok(super::core_lexicon::bundled_words()?
        .into_iter()
        .filter(|word| seen.insert(normalize_term(&word.word)))
        .map(|word| Word {
            word: word.word,
            meaning: word.meaning,
            phonetic: word.phonetic,
            example: word.example,
            source_fields: word.freq.map_or_else(Map::new, |freq| {
                Map::from_iter([("freq".into(), json!(freq))])
            }),
            ..Word::default()
        })
        .collect())
}

fn repair_imported_default(data: &mut Progress) -> DbResult<()> {
    let polluted = is_polluted_default(data.words.iter().map(|word| &word.meaning));
    if data.list_id.trim() == "default" && !data.cleared && polluted {
        data.words = bundled_progress_words()?;
    }
    Ok(())
}

pub(super) fn repair_stored_default(conn: &Connection) -> DbResult<()> {
    const KEY: &str = "core-lexicon-repair-v1";
    if get_setting(conn, "vocabulary", KEY)?.is_some() {
        return Ok(());
    }
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let content = get_setting(&tx, CONTENT, "default")?.map_or(Value::Null, |row| row.value);
    let rows = {
        let mut query = tx.prepare(
            "SELECT id, normalized_term, definition, EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value='reading')
             FROM vocabulary_items WHERE EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value='ielts-core')",
        )?;
        let mapped = query.query_map([], |row| {
            let id: String = row.get(0)?;
            let definition: Option<String> = row.get(2)?;
            let meaning = content
                .get(&id)
                .and_then(|entry| entry.get("definition"))
                .map_or_else(
                    || definition.unwrap_or_default(),
                    |value| value.as_str().unwrap_or_default().to_owned(),
                );
            Ok((
                id,
                row.get::<_, String>(1)?,
                meaning,
                row.get::<_, bool>(3)?,
            ))
        })?;
        mapped.collect::<Result<Vec<_>, _>>()?
    };
    let replace = is_polluted_default(
        rows.iter()
            .map(|(_, _, meaning, _)| meaning.as_str())
            .filter(|meaning| !meaning.trim().is_empty()),
    );
    // Older restores could merge the bad snapshot into an already seeded lexicon.
    // In that case its explicit list overrides identify the contaminated rows.
    let scoped = rows
        .iter()
        .filter(|(id, _, _, _)| content.get(id).is_some());
    let repair_overrides = is_polluted_default(
        scoped
            .map(|(_, _, meaning, _)| meaning.as_str())
            .filter(|meaning| !meaning.trim().is_empty()),
    );
    if replace || repair_overrides {
        let affected: Vec<_> = rows
            .iter()
            .filter(|(_, _, meaning, _)| replace || is_spelling_placeholder(meaning))
            .collect();
        let ids_by_term = affected
            .iter()
            .map(|(id, term, _, _)| (term.clone(), id.clone()))
            .collect();
        let mut owners: HashSet<_> = affected
            .iter()
            .filter(|(_, _, _, reading)| *reading)
            .map(|(id, _, _, _)| id.clone())
            .collect();
        retain_reading_owners(&tx, &ids_by_term, &mut owners)?;
        let mut words = bundled_progress_words()?;
        if !replace {
            words.retain(|word| ids_by_term.contains_key(&normalize_term(&word.word)));
            let retained: HashSet<_> = words
                .iter()
                .map(|word| normalize_term(&word.word))
                .collect();
            let removed = ids_by_term
                .iter()
                .filter(|(term, _)| !retained.contains(*term))
                .map(|(_, id)| id.as_str())
                .collect();
            detach_polluted_default_extras(&tx, &removed)?;
        }
        restore_list(
            &tx,
            Progress {
                kind: "progress".into(),
                version: "0.6.2-fix".into(),
                list_id: "default".into(),
                name: None,
                config: Map::new(),
                words,
                cleared: false,
            },
            if replace {
                RestoreMode::Replace
            } else {
                RestoreMode::UpdateFromBackup
            },
        )?;
    }
    upsert_setting(&tx, "vocabulary", KEY, &Value::Bool(true))?;
    tx.commit()?;
    Ok(())
}

fn detach_polluted_default_extras(conn: &Connection, ids: &HashSet<&str>) -> DbResult<()> {
    for id in ids {
        conn.execute(
            "UPDATE vocabulary_items SET tags_json=(SELECT json_group_array(value) FROM json_each(tags_json) WHERE value!='ielts-core') WHERE id=?1", [id],
        )?;
        list_metadata::clear_item(conn, "default", id)?;
    }
    super::list_membership::clear_list_notes(conn, "default", ids)?;
    super::list_membership::clear_list_content(conn, "default", ids)
}

fn retain_reading_owners(
    conn: &Connection,
    ids: &HashMap<String, String>,
    owners: &mut HashSet<String>,
) -> DbResult<()> {
    let eligible: HashSet<_> = ids.values().map(String::as_str).collect();
    let sources = load_value(conn, READING_SOURCES)?;
    for (key, source) in sources.as_object().into_iter().flatten() {
        let is_reading = serde_json::from_str::<(String, String)>(key)
            .is_ok_and(|(kind, _)| kind == "reading");
        if !is_reading {
            continue;
        }
        for field in ["manual", "occurrences"] {
            for row in source[field].as_array().into_iter().flatten() {
                let id = row
                    .as_str()
                    .or_else(|| row.get("itemId").and_then(Value::as_str));
                if let Some(id) = id.filter(|id| {
                    eligible.contains(id)
                        && !source["excluded"]
                            .as_array()
                            .is_some_and(|rows| rows.iter().any(|row| row.as_str() == Some(id)))
                }) {
                    owners.insert(id.to_owned());
                }
            }
        }
    }
    if owners.is_empty() {
        return Ok(());
    }
    let mut notes = load_value(conn, NOTES)?
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(default) = notes.get("default").and_then(Value::as_object).cloned() {
        let mut reading = notes
            .remove(READING_LIST)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        copy_owner_entries(&default, &mut reading, owners);
        notes.insert(READING_LIST.into(), Value::Object(reading));
        upsert_setting(conn, PREFERENCES, NOTES, &Value::Object(notes))?;
    }
    let default = get_setting(conn, CONTENT, "default")?
        .and_then(|row| row.value.as_object().cloned())
        .unwrap_or_default();
    let mut reading = get_setting(conn, CONTENT, READING_LIST)?
        .and_then(|row| row.value.as_object().cloned())
        .unwrap_or_default();
    copy_owner_entries(&default, &mut reading, owners);
    upsert_setting(conn, CONTENT, READING_LIST, &Value::Object(reading))?;
    for id in owners.iter() {
        conn.execute(
            "UPDATE vocabulary_items SET tags_json=json_insert(tags_json, '$[#]', 'reading')
             WHERE id=?1 AND NOT EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value='reading')",
            [id],
        )?;
        list_metadata::copy_missing(conn, "default", READING_LIST, id)?;
    }
    Ok(())
}

fn copy_owner_entries(
    source: &Map<String, Value>,
    target: &mut Map<String, Value>,
    owners: &HashSet<String>,
) {
    for id in owners {
        if let Some(value) = source.get(id) {
            target.entry(id.clone()).or_insert_with(|| value.clone());
        }
    }
}

fn merge_text(target: &mut String, extra: &str) {
    let extra = extra.trim();
    if extra.is_empty() || target.trim() == extra || target.lines().any(|line| line.trim() == extra) {
        return;
    }
    if !target.trim().is_empty() {
        target.push('\n');
    }
    target.push_str(extra);
}

fn merge_details(first: &mut Word, other: Word) {
    merge_text(&mut first.meaning, &other.meaning);
    if let Some(note) = other.note {
        merge_text(first.note.get_or_insert_with(String::new), &note);
    }
    if first.example.as_deref().is_none_or(|s| s.trim().is_empty()) {
        first.example = other.example;
    }
    if first.phonetic.as_deref().is_none_or(|s| s.trim().is_empty()) {
        first.phonetic = other.phonetic;
    }
    for (key, value) in other.source_fields {
        let field = first.source_fields.entry(&key).or_insert(Value::Null);
        if field.is_null() {
            *field = value;
        } else if key == "reviewHistory" && *field != value {
            if let (Some(history), Value::Array(extra)) = (field.as_array_mut(), value) {
                let mut seen: HashSet<_> = history.iter().cloned().collect();
                history.extend(extra.into_iter().filter(|event| seen.insert(event.clone())));
            }
        }
    }
}

// Atlas exported repeated terms as separate cards. Preserve first position and
// combine text, but keep the winning review's schedule and counters together.
fn prepare_words(words: Vec<Word>) -> DbResult<Vec<(Word, Option<ReviewState>)>> {
    let mut positions = HashMap::new();
    let mut result: Vec<(Word, Option<ReviewState>)> = Vec::with_capacity(words.len());
    for (index, word) in words.into_iter().enumerate() {
        let key = normalize_term(&word.word);
        let invalid = |reason: &str| validation(&format!(
            "vocabulary word #{} ({:.80}): {reason}", index + 1, word.word
        ));
        if key.is_empty() {
            return Err(invalid("empty after normalization"));
        }
        if word.word.chars().count() > 200 {
            return Err(invalid("exceeds 200 characters"));
        }
        if word.meaning.trim().is_empty() {
            return Err(invalid("missing meaning"));
        }
        let review = word_review(&word).map_err(|err| invalid(&err.to_string()))?;
        let position = *positions.entry(key).or_insert(result.len());
        if position == result.len() {
            result.push((word, review));
            continue;
        }
        let (first, current) = &mut result[position];
        merge_details(first, word);
        if let Some(candidate) = review {
            let rank = |r: &ReviewState| -> DbResult<_> {
                Ok((parse_instant(&r.last_reviewed_at)?, r.correct_count, r.lapses))
            };
            if Some(rank(&candidate)?) > current.as_ref().map(rank).transpose()? {
                *current = Some(candidate);
            }
        }
    }
    Ok(result)
}

fn restore_list(tx: &Connection, data: Progress, mode: RestoreMode) -> DbResult<()> {
    if !matches!(data.kind.as_str(), "progress" | "progress-backup")
        || data.version.trim().is_empty()
    {
        return Err(validation("expected a vocabulary progress export"));
    }
    let id = data.list_id.trim();
    let preserve_membership =
        !data.cleared && mode == RestoreMode::UpdateFromBackup && id == "default";
    let tag = list_tag(id);
    let named = id.starts_with("list:")
        && id.len() > 5
        && id.len() <= 160
        && id[5..]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    if tag.is_none() && !named {
        return Err(validation("unsupported vocabulary progress list"));
    }
    if data.words.len() > 20_000 {
        return Err(validation(
            "too many words in the vocabulary progress export",
        ));
    }
    let words = prepare_words(data.words)?;

    if !preserve_membership {
        list_metadata::clear_list(tx, id)?;
        if let Some(tag) = tag {
            super::listening_spelling::clear_list_evidence(tx, id, tag)?;
            tx.execute(
            "UPDATE vocabulary_items
             SET tags_json=(SELECT json_group_array(value) FROM json_each(vocabulary_items.tags_json) WHERE value != ?1)
             WHERE EXISTS (SELECT 1 FROM json_each(vocabulary_items.tags_json) WHERE value = ?1)",
            [tag],
        )?;
        }
    }

    let mut all_notes = load_value(tx, NOTES)?
        .as_object()
        .cloned()
        .unwrap_or_default();
    let mut lists = load_value(tx, LISTS)?
        .as_array()
        .cloned()
        .unwrap_or_default();
    let existing_list = lists
        .iter()
        .find(|list| list.get("id").and_then(Value::as_str) == Some(id));
    let existing_map = |namespace| -> DbResult<Map<String, Value>> {
        Ok(get_setting(tx, namespace, id)?
            .and_then(|entry| entry.value.as_object().cloned())
            .unwrap_or_default())
    };
    let mut notes = if preserve_membership {
        all_notes
            .get(id)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    } else {
        Map::new()
    };
    let previous_content = existing_map(CONTENT)?;
    let mut content = if preserve_membership {
        previous_content.clone()
    } else {
        Map::new()
    };
    let mut member_ids: Vec<String> = if preserve_membership {
        existing_list
            .and_then(|list| list.get("members"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    } else {
        Vec::new()
    };
    if preserve_membership && !named {
        let persisted = get_setting(tx, ORDER, id)?;
        let mut query = tx.prepare("SELECT id,normalized_term FROM vocabulary_items WHERE EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value=?1) ORDER BY id")?;
        let mut current = query
            .query_map([tag], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        if id == "default" && !current.is_empty() {
            let positions = super::core_lexicon::bundled_word_positions()?;
            current.sort_by_key(|(_, term)| positions.get(term).copied().unwrap_or(usize::MAX));
        }
        if let Some(order) = persisted.and_then(|row| row.value.as_array().cloned()) {
            member_ids.extend(
                order
                    .into_iter()
                    .filter_map(|item| item.as_str().map(str::to_owned)),
            );
        }
        let mut seen: std::collections::HashSet<_> = member_ids.iter().cloned().collect();
        member_ids.extend(
            current
                .into_iter()
                .map(|(id, _)| id)
                .filter(|item| seen.insert(item.clone())),
        );
    }
    let mut known: std::collections::HashSet<_> = member_ids.iter().cloned().collect();
    for (word, review) in &words {
        let old = super::find_vocab_id_by_normalized(tx, &normalize_term(&word.word))?
            .map(|id| crate::get_vocab(tx, &id))
            .transpose()?;
        let item_id = replace_word(tx, word, old.as_ref(), tag)?;
        let new_member = known.insert(item_id.clone());
        let mut text = Map::from_iter([(
            "definition".into(),
            Value::String(word.meaning.trim().into()),
        )]);
        for (key, value) in [("example", &word.example), ("phonetic", &word.phonetic)] {
            if let Some(value) = value {
                text.insert(key.into(), Value::String(value.trim().into()));
            }
        }
        if !text.contains_key("phonetic") {
            if let Some(phonetic) = previous_content
                .get(&item_id)
                .and_then(|patch| patch.get("phonetic"))
            {
                text.insert("phonetic".into(), phonetic.clone());
            }
        }
        if let Some(freq) = word.source_fields.get("freq").and_then(Value::as_f64) {
            text.insert("freq".into(), json!(freq.clamp(0.0, 1.0)));
        }
        if let Some(level) = word.source_fields.get("importance").and_then(Value::as_u64).filter(|&level| level <= 3) {
            text.insert("importance".into(), json!(level));
        }
        for flag in ["pronunciationRisk", "spellingRisk"] {
            if let Some(value) = word.source_fields.get(flag).and_then(Value::as_bool) {
                text.insert(flag.into(), json!(value));
            }
        }
        for field in ["topic", "synonymGroup"] {
            if let Some(value) = word.source_fields.get(field).and_then(Value::as_str)
                .map(str::trim).filter(|value| !value.is_empty() && value.chars().count() <= 80)
            {
                text.insert(field.into(), json!(value));
            }
        }
        content.insert(item_id.clone(), Value::Object(text));
        if let Some(review) = review {
            import_memory(tx, &item_id, review)?;
        }
        let metadata: Map<String, Value> = [
            "freq",
            "source",
            "sourceAssetId",
            "sourceAttemptId",
            "createdAt",
            "examId",
            "questionId",
            "userInput",
            "errorCount",
            "spellingNote",
            "reviewHistory",
        ]
        .into_iter()
        .filter_map(|key| {
            word.source_fields
                .get(key)
                .map(|value| (key.into(), value.clone()))
        })
        .collect();
        if !metadata.is_empty() {
            list_metadata::save(tx, id, &item_id, &Value::Object(metadata))?;
        } else if mode == RestoreMode::UpdateFromBackup {
            list_metadata::clear_item(tx, id, &item_id)?;
        }
        if mode == RestoreMode::UpdateFromBackup {
            notes.remove(&item_id);
        }
        if let Some(note) = word
            .note
            .as_deref()
            .map(str::trim)
            .filter(|note| !note.is_empty())
        {
            notes.insert(item_id.clone(), Value::String(note.into()));
        }
        if new_member {
            member_ids.push(item_id);
        }
    }
    upsert_setting(&tx, CONTENT, id, &Value::Object(content))?;
    upsert_setting(&tx, ORDER, id, &json!(member_ids))?;

    all_notes.insert(id.into(), Value::Object(notes));
    upsert_setting(&tx, PREFERENCES, NOTES, &Value::Object(all_notes))?;
    if named {
        let title = data
            .name
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .unwrap_or("已恢复的词表");
        let replacement = json!({ "id": id, "title": title, "members": member_ids });
        match lists
            .iter_mut()
            .find(|list| list.get("id").and_then(Value::as_str) == Some(id))
        {
            Some(list) => *list = replacement,
            None => lists.push(replacement),
        }
        upsert_setting(&tx, PREFERENCES, LISTS, &Value::Array(lists))?;
    }
    if id == "default" {
        upsert_setting(&tx, "vocabulary", "core-lexicon-v1", &Value::Bool(true))?;
    }
    let mut plan = load_value(&tx, "vocabulary-study-plan")?
        .as_object()
        .cloned()
        .unwrap_or_default();
    for (source, target, min, max, _) in STUDY_LIMITS {
        if let Some(value) = data.config.get(source).and_then(Value::as_u64) {
            plan.insert(target.into(), json!(value.clamp(min, max)));
        }
    }
    if let Some(notify) = data.config.get("notify").and_then(Value::as_bool) {
        plan.insert("notify".into(), json!(notify));
    }
    if let Some(theme @ ("auto" | "light" | "dark")) =
        data.config.get("theme").and_then(Value::as_str)
    {
        plan.insert("theme".into(), json!(theme));
    }
    if let Some(shortcuts) = data
        .config
        .get("shortcuts")
        .filter(|value| value.is_object())
    {
        plan.insert("shortcuts".into(), shortcuts.clone());
    }
    if mode == RestoreMode::Replace && data.config.contains_key("dailyNew") {
        let mut keys = vec!["newLimit", "reviewLimit", "masteryCount", "theme", "notify"];
        if data.config.get("shortcuts").is_some_and(Value::is_object) {
            keys.push("shortcuts");
        }
        let restored: Vec<_> = keys.into_iter().filter_map(|key| plan.get(key).map(|value| (key, value.clone()))).collect();
        if let Some(overrides) = plan.get_mut("lists").and_then(|lists| lists.get_mut(id)).and_then(Value::as_object_mut) {
            for (key, value) in restored {
                if let Some(existing) = overrides.get_mut(key) {
                    *existing = value;
                }
            }
        }
    }
    upsert_setting(
        &tx,
        PREFERENCES,
        "vocabulary-study-plan",
        &Value::Object(plan),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        conn
    }

    fn restore_as_old_default(conn: &Connection, words: Value, mode: RestoreMode) {
        let input = serde_json::from_value(json!({
            "type": "progress", "version": "0.6.2-fix", "listId": "default", "config": {}, "words": words
        })).unwrap();
        restore_list(conn, input, mode).unwrap();
    }

    #[test]
    fn startup_repair_rolls_back_and_retries_without_losing_reading_owners() {
        let conn = database();
        restore_as_old_default(
            &conn,
            json!([
                {"word": "storedreader", "meaning": "你曾拼写为: stordreader", "correctCount": 6, "lastReviewed": "2026-01-05T10:00:00.000Z", "note": "original note"}
            ]),
            RestoreMode::Replace,
        );
        let id = super::super::find_vocab_id_by_normalized(&conn, "storedreader")
            .unwrap()
            .unwrap();
        let source_key = json!(["reading", "asset-1"]).to_string();
        let snapshots = json!({ (source_key.clone()): {"manual":[id]} });
        upsert_setting(&conn, PREFERENCES, READING_SOURCES, &snapshots).unwrap();
        conn.execute_batch(
            "CREATE TRIGGER repair_failure BEFORE UPDATE ON settings
            WHEN NEW.namespace='vocabulary-list-order' AND NEW.key='default'
            BEGIN SELECT RAISE(ABORT, 'repair test failure'); END;",
        )
        .unwrap();
        assert!(super::super::core_lexicon::initialize_core_words(&conn).is_err());
        assert_eq!(load_value(&conn, READING_SOURCES).unwrap(), snapshots);
        conn.execute_batch("DROP TRIGGER repair_failure;").unwrap();

        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        let default = get_setting(&conn, ORDER, "default").unwrap().unwrap().value;
        assert_eq!(
            default.as_array().unwrap().len(),
            super::super::core_lexicon::bundled_word_positions()
                .unwrap()
                .len()
        );
        assert!(!default.as_array().unwrap().contains(&json!(id)));
        assert!(crate::get_vocab(&conn, &id)
            .unwrap()
            .tags
            .contains(&"reading".into()));
        // The repair moves the word between lists; its memory stays.
        assert_eq!(read_memory(&conn, &id).unwrap().unwrap().correct_count, 6);
        assert_eq!(
            load_value(&conn, NOTES).unwrap()[READING_LIST][&id],
            "original note"
        );
        let sources = load_value(&conn, READING_SOURCES).unwrap();
        assert_eq!(sources[&source_key], snapshots[&source_key]);
    }

    #[test]
    fn startup_repairs_old_overrides_without_resetting_healthy_learning() {
        let conn = database();
        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        crate::delete_setting(&conn, "vocabulary", "core-lexicon-repair-v1").unwrap();
        restore_as_old_default(
            &conn,
            json!([
                {"word":"emperor", "meaning":"你曾拼写为: empror", "correctCount":5},
                {"word":"straypollution", "meaning":"你曾拼写为: straypolution"},
                {"word":"exact", "meaning":"my exact definition", "correctCount":8, "lastReviewed":"2026-01-05T10:00:00.000Z"}
            ]),
            RestoreMode::UpdateFromBackup,
        );
        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        let id_of = |term| {
            super::super::find_vocab_id_by_normalized(&conn, term)
                .unwrap()
                .unwrap()
        };
        let content = get_setting(&conn, CONTENT, "default")
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(content[id_of("emperor")]["definition"], "n. 皇帝；君主");
        let exact = id_of("exact");
        assert_eq!(content[&exact]["definition"], "my exact definition");
        assert_eq!(read_memory(&conn, &exact).unwrap().unwrap().correct_count, 8);
        assert!(!crate::get_vocab(&conn, &id_of("straypollution"))
            .unwrap()
            .tags
            .contains(&"ielts-core".into()));
    }

    #[test]
    fn polluted_default_is_replaced_by_the_bundled_core_list() {
        let conn = database();
        let payload = json!({"type": "progress", "version": "0.6.2-fix", "listId": "default", "config": {}, "words": [
            {"word": "readeronlyword", "meaning": "你曾拼写为: readerword"},
            {"word": "pollutedentry", "meaning": "你曾拼写为: pollutentry"},
            {"word": "emperor", "meaning": "你曾拼写为: empror"},
            {"word": "orphanone", "meaning": "first normal row"},
            {"word": "orphantwo", "meaning": "second normal row"}
        ]});
        restore_payload(&conn, payload.clone()).unwrap();
        restore_payload(&conn, payload).unwrap();
        let default = get_setting(&conn, ORDER, "default").unwrap().unwrap().value;
        assert_eq!(default.as_array().unwrap().len(), super::super::core_lexicon::bundled_word_positions().unwrap().len());
        let emperor = super::super::find_vocab_id_by_normalized(&conn, "emperor").unwrap().unwrap();
        let definition = get_setting(&conn, CONTENT, "default").unwrap().unwrap().value;
        assert_eq!(definition[emperor]["definition"], "n. 皇帝；君主");
        assert!(super::super::find_vocab_id_by_normalized(&conn, "pollutedentry").unwrap().is_none());
    }

    #[test]
    fn explicitly_empty_legacy_default_stays_empty_after_core_initialization() {
        let conn = database();
        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        restore_payload(&conn, json!({
            "type": "progress", "version": "0.6.2-fix", "listId": "default", "config": {}, "words": [], "cleared": true
        })).unwrap();
        crate::delete_setting(&conn, "vocabulary", "core-lexicon-repair-v1").unwrap();
        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        assert_eq!(get_setting(&conn, ORDER, "default").unwrap().unwrap().value, json!([]));
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM vocabulary_items WHERE EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value='ielts-core')", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn atlas_core_progress_accepts_legacy_duplicate_and_keeps_later_review() {
        let conn = database();
        let mut words: Vec<Value> = serde_json::from_str(include_str!(
            "../../../../assets/wordlists/ielts_core.json"
        )).unwrap();
        let unique: HashSet<_> = words.iter()
            .map(|word| normalize_term(word["word"].as_str().unwrap())).collect();
        assert_eq!(unique.len(), words.len(), "bundled vocabulary contains duplicates");
        let mut repeated = words.iter().find(|w| w["word"] == "contaminate").unwrap().clone();
        repeated["freq"] = json!(0.1377);
        repeated["lastReviewed"] = json!("2026-12-16T10:00:00Z");
        repeated["correctCount"] = json!(20);
        words.insert(3113, repeated);
        let backup = json!({"type":"progress","version":"0.6.2-fix","listId":"default",
            "config":{},"words":words});
        restore_payload(&conn, backup).unwrap();
        let order = get_setting(&conn, ORDER, "default").unwrap().unwrap().value;
        assert_eq!(order.as_array().unwrap().len(), unique.len());
        let id = order[3080].as_str().unwrap();
        assert_eq!(crate::get_vocab(&conn, id).unwrap().term, "contaminate");
        assert_eq!(read_memory(&conn, id).unwrap().unwrap().correct_count, 20);
    }

    #[test]
    fn duplicate_reviews_are_atomic_and_invalid_rows_do_not_change_the_list() {
        let conn = database();
        let mut backup = json!({"type":"progress","version":"0.6.2-fix","listId":"list:test",
            "config":{},"words":[
                {"word":"Apple","meaning":"fruit","note":"one","reviewHistory":[1],
                 "lastReviewed":"2026-12-16T10:00:00+02:00","correctCount":9,"interval":99},
                {"word":"apple.","meaning":"tree","note":"two","reviewHistory":[1,2],
                 "lastReviewed":"2026-12-16T09:00:00Z","correctCount":3,"interval":4,
                 "stability":3.2,"difficulty":6.5,"lapses":2,"phonetic":"a"},
                {"word":"APPLE","meaning":"fruit","note":"one"}
            ]});
        restore_payload(&conn, backup.clone()).unwrap();
        let items = crate::list_vocab(&conn, 10, 0).unwrap();
        assert_eq!(items.len(), 1);
        let id = &items[0].id;
        let memory = read_memory(&conn, id).unwrap().unwrap();
        assert_eq!((memory.correct_count, memory.interval_days, memory.lapses), (3, 4, 2));
        assert_eq!((memory.stability, memory.difficulty), (3.2, 6.5));
        assert_eq!(load_value(&conn, NOTES).unwrap()["list:test"][id], "one\ntwo");
        let content = get_setting(&conn, CONTENT, "list:test").unwrap().unwrap().value;
        assert_eq!(content[id]["definition"], "fruit\ntree");
        assert_eq!(content[id]["phonetic"], "a");
        assert_eq!(list_metadata::load(&conn, "list:test", id).unwrap().unwrap()["reviewHistory"], json!([1,2]));
        backup["words"][1]["lastReviewed"] = json!("2025-01-01T00:00:00Z");
        restore_payload(&conn, backup.clone()).unwrap();
        assert_eq!(read_memory(&conn, id).unwrap(), Some(memory.clone()));
        let before = conn.total_changes();
        for (field, value) in [("meaning", ""), ("word", "..."), ("nextReview", "bad")] {
            let mut invalid = backup.clone();
            invalid["words"][2][field] = json!(value);
            assert!(restore_payload(&conn, invalid).unwrap_err().to_string().contains("#3"));
        }
        assert_eq!(conn.total_changes(), before);
        assert_eq!(read_memory(&conn, id).unwrap(), Some(memory));
    }

    #[test]
    fn restoring_a_spelling_list_replaces_only_its_live_counts() {
        let conn = database();
        let backup = |count| {
            json!({ "type":"progress", "version":"0.6.2-fix", "listId":"spelling-errors-p1", "config":{},
            "words":[ { "word":"transport", "meaning":"交通", "errorCount":count } ] })
        };
        restore(&conn, serde_json::from_value(backup(2)).unwrap()).unwrap();
        let word = &crate::list_vocab(&conn, 1, 0).unwrap()[0];
        upsert_setting(
            &conn,
            "vocabulary-spelling",
            &word.id,
            &json!({ "count":5, "p1":3, "p4":2, "lastP1":{"entry":{"userInput":"transprt"}} }),
        )
        .unwrap();
        restore(&conn, serde_json::from_value(backup(6)).unwrap()).unwrap();
        let evidence = get_setting(&conn, "vocabulary-spelling", &word.id)
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(evidence, json!({ "count":5, "p4":2 }));
        let metadata = list_metadata::load(&conn, "spelling-errors-p1", &word.id)
            .unwrap()
            .unwrap();
        assert_eq!(metadata["errorCount"], 6);
    }

    #[test]
    fn restores_only_the_named_list_and_its_study_plan() {
        let conn = database();
        upsert_setting(&conn, PREFERENCES, "vocabulary-study-plan", &json!({
            "reviewLimit":44, "notify":false, "other":{"keep":true},
            "lists":{"list:first":{"masteryCount":2,"extension":"keep"},"list:second":{"masteryCount":9}}
        })).unwrap();
        let first = json!({
            "type":"progress","version":"0.6.2-fix","listId":"list:first","name":"First",
            "config":{"dailyNew":17,"masteryCount":6,"theme":"dark","shortcuts":{"easy":"Q"}},
            "words":[{"word":"receive","meaning":"收到","box":4,"easeFactor":2.6,"correctCount":3,"freq":0.23,"source":"P1 听力练习",
                "lastReviewed":"2026-01-05T10:00:00.000Z","nextReview":"2026-01-06T10:00:00.000Z","note":"first"}]
        });
        let second = json!({
            "type":"progress","version":"0.6.2-fix","listId":"list:second","name":"Second","config":{},
            "words":[{"word":"receive","meaning":"收到","box":2,"correctCount":1}]
        });
        restore_payload(&conn, first.clone()).unwrap();
        let plan = load_value(&conn, "vocabulary-study-plan").unwrap();
        assert_eq!(plan["newLimit"], 17);
        assert_eq!(plan["reviewLimit"], 100);
        assert_eq!(plan["theme"], "dark");
        assert_eq!(plan["lists"]["list:first"]["masteryCount"], 6);
        assert_eq!(plan["lists"]["list:second"]["masteryCount"], 9);
        restore_payload(&conn, second).unwrap();
        let items = crate::list_vocab(&conn, 10, 0).unwrap();
        assert_eq!(items.len(), 1);
        let item_id = &items[0].id;
        // One memory per word: the second list's export has no review and leaves it alone.
        let memory = read_memory(&conn, item_id).unwrap().unwrap();
        assert_eq!(memory.correct_count, 3);
        let metadata = list_metadata::load(&conn, "list:first", item_id).unwrap().unwrap();
        assert_eq!(metadata["freq"], 0.23);
        assert_eq!(metadata["source"], "P1 听力练习");
        assert!(list_metadata::load(&conn, "list:second", item_id).unwrap().is_none());
        let plan = load_value(&conn, "vocabulary-study-plan").unwrap();
        assert_eq!(plan["theme"], "auto");
        assert_eq!(plan["notify"], true);
        assert_eq!(plan["shortcuts"]["easy"], "Q");
        assert_eq!(plan["newLimit"], 20);
        assert_eq!(plan["masteryCount"], 4);
        assert_eq!(plan["lists"]["list:first"], json!({"masteryCount":6,"extension":"keep"}));
        assert_eq!(plan["lists"]["list:second"]["masteryCount"], 4);
        assert_eq!(plan["other"], json!({"keep":true}));
        assert_eq!(
            load_value(&conn, NOTES).unwrap()["list:first"][&items[0].id],
            "first"
        );

        let older_or_newer = |last: &str, correct: u32| {
            restore_payload(&conn, json!({
                "type":"progress","version":"0.6.2-fix","listId":"list:second","name":"Second","config":{},
                "words":[{"word":"receive","meaning":"收到","correctCount":correct,"lastReviewed":last}]
            })).unwrap();
            read_memory(&conn, item_id).unwrap().unwrap().correct_count
        };
        assert_eq!(older_or_newer("2025-12-01T10:00:00.000Z", 9), 3);
        assert_eq!(older_or_newer("2026-02-01T10:00:00.000Z", 7), 7);
        let memory = read_memory(&conn, item_id).unwrap().unwrap();

        let mut invalid = first;
        invalid["words"][0]["nextReview"] = json!("invalid");
        assert!(restore(&conn, serde_json::from_value(invalid).unwrap()).is_err());
        assert_eq!(read_memory(&conn, item_id).unwrap(), Some(memory.clone()));
        restore_payload(&conn, json!({
            "type": "progress", "version": "0.6.2-fix", "listId": "list:first",
            "config": {}, "words": [], "cleared": true
        })).unwrap();
        assert_eq!(read_memory(&conn, item_id).unwrap(), Some(memory));
    }
}
