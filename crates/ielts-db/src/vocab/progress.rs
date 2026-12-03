use crate::{
    get_setting, normalize_term, upsert_setting, upsert_vocab, DbError, DbResult,
    UpsertVocabCommand,
};
use chrono::DateTime;
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

const PREFERENCES: &str = "frontend-preferences";
const REVIEW: &str = "vocabulary-review";
const METADATA: &str = "vocabulary-progress-metadata";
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
pub const READING_IMPORT_INBOX: &str = "vocabulary-reading-import-inbox";
const MAX_READING_IMPORT_BYTES: usize = 32_000_000;
const READING_GRAPH_TABLES: &[&str] = &[
    "sources",
    "articles",
    "terms",
    "associations",
    "occurrences",
    "visits",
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
    ease_factor: Option<f64>,
    interval: Option<f64>,
    repetitions: Option<u32>,
    intra_cycles: Option<u32>,
    #[serde(rename = "box")]
    legacy_box: Option<u32>,
    correct_count: Option<u32>,
    lapses: Option<u32>,
    #[serde(default)]
    last_reviewed: Value,
    #[serde(default)]
    next_review: Value,
    #[serde(flatten)]
    source_fields: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadingImport {
    id: String,
    document: Value,
    owner_hints: Map<String, Value>,
}

fn validation(message: &str) -> DbError {
    DbError::Validation(message.into())
}

pub fn is_reading_import_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|value| value.hyphenated().to_string() == id)
}

impl ReadingImport {
    fn into_inbox_entry(self) -> DbResult<(String, Value)> {
        let document = &self.document;
        let graph = document
            .get("reading")
            .and_then(Value::as_object)
            .ok_or_else(|| validation("invalid reading vocabulary graph"))?;
        if !is_reading_import_id(&self.id)
            || document.get("schemaVersion").and_then(Value::as_u64) != Some(1)
            || document
                .get("generation")
                .and_then(Value::as_str)
                .is_none_or(|value| value.trim().is_empty())
            || document
                .get("tombstones")
                .is_some_and(|value| !value.is_object())
        {
            return Err(validation("invalid reading vocabulary import"));
        }
        for table in READING_GRAPH_TABLES {
            let Some(rows) = graph.get(*table) else {
                continue;
            };
            let mut ids = std::collections::HashSet::new();
            if rows.as_array().is_none_or(|rows| {
                rows.iter().any(|row| {
                    row.get("id")
                        .and_then(Value::as_str)
                        .is_none_or(|id| !id.starts_with('[') || !ids.insert(id))
                })
            }) {
                return Err(validation("invalid reading vocabulary graph table"));
            }
        }
        let value = json!({ "document": self.document, "ownerHints": self.owner_hints });
        let bytes =
            serde_json::to_vec(&value).map_err(|error| DbError::Validation(error.to_string()))?;
        if bytes.len() > MAX_READING_IMPORT_BYTES {
            return Err(validation("reading vocabulary import exceeds size limit"));
        }
        Ok((self.id, value))
    }
}

pub fn acknowledge_reading_import(
    conn: &Connection,
    id: &str,
) -> DbResult<ielts_domain::dto::SettingEntry> {
    if !is_reading_import_id(id) {
        return Err(validation("invalid reading vocabulary import ID"));
    }
    let entry = get_setting(conn, READING_IMPORT_INBOX, id)?
        .ok_or_else(|| validation("reading vocabulary import ID was not found"))?;
    if entry.value.is_null() {
        return Ok(entry);
    }
    upsert_setting(conn, READING_IMPORT_INBOX, id, &Value::Null)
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

fn word_review(word: &Word) -> DbResult<Value> {
    Ok(json!({
        "ease":word.ease_factor.unwrap_or(2.5).clamp(1.3, 3.0),
        "initialized":word.ease_factor.is_some(),
        "intervalDays":word.interval.filter(|interval| *interval >= 0.0).unwrap_or(1.0).floor(),
        "repetitions":word.repetitions.unwrap_or_default(),
        "intraCycles":word.intra_cycles.unwrap_or_default(),
        "correctCount":word.correct_count.unwrap_or_default(),
        "lapses":word.lapses.unwrap_or_default(),
        "box":word.legacy_box.unwrap_or(1).clamp(1, 5),
        "lastReviewedAt":review_date(&word.last_reviewed)?,
        "dueAt":review_date(&word.next_review)?,
    }))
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
    apply_bundle(conn, vec![data], &active_list, RestoreMode::Replace, None)
}

pub fn restore_payload(conn: &Connection, payload: Value) -> DbResult<String> {
    let decode_error = |error: serde_json::Error| DbError::Validation(error.to_string());
    if let Some(lists) = payload.get("lists") {
        let lists = serde_json::from_value(lists.clone()).map_err(decode_error)?;
        let active = payload
            .get("activeListId")
            .and_then(Value::as_str)
            .ok_or_else(|| validation("missing active vocabulary list"))?;
        let reading = payload
            .get("readingImport")
            .map(|reading| {
                serde_json::from_value::<ReadingImport>(reading.clone())
                    .map_err(decode_error)?
                    .into_inbox_entry()
            })
            .transpose()?;
        let mode = if payload.get("updateExisting").and_then(Value::as_bool) == Some(true) {
            RestoreMode::UpdateFromBackup
        } else {
            RestoreMode::KeepLocal
        };
        return apply_bundle(conn, lists, active, mode, reading);
    }
    if payload.get("readingImport").is_some() {
        return Err(validation(
            "reading vocabulary import requires a progress bundle",
        ));
    }
    restore(conn, serde_json::from_value(payload).map_err(decode_error)?)
}

pub fn restore_bundle(
    conn: &Connection,
    lists: Vec<Progress>,
    active_list: &str,
) -> DbResult<String> {
    apply_bundle(conn, lists, active_list, RestoreMode::KeepLocal, None)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RestoreMode {
    Replace,
    KeepLocal,
    UpdateFromBackup,
}

fn apply_bundle(
    conn: &Connection,
    mut lists: Vec<Progress>,
    active_list: &str,
    mode: RestoreMode,
    mut reading: Option<(String, Value)>,
) -> DbResult<String> {
    if lists.is_empty()
        || lists.len() > 100
        || lists.iter().map(|list| list.words.len()).sum::<usize>() > 50_000
    {
        return Err(validation("invalid vocabulary progress batch size"));
    }
    let mut ids = std::collections::HashSet::new();
    if !lists.iter().all(|list| ids.insert(list.list_id.trim())) || !ids.contains(active_list) {
        return Err(validation("invalid vocabulary progress batch list IDs"));
    }
    repair_imported_default(&mut lists, reading.as_mut().map(|(_, value)| value))?;
    let tx = conn.unchecked_transaction()?;
    if let Some((id, document)) = reading {
        if get_setting(&tx, READING_IMPORT_INBOX, &id)?.is_none() {
            upsert_setting(&tx, READING_IMPORT_INBOX, &id, &document)?;
        }
    }
    let saved_list = load_value(&tx, "vocabulary-active-list")?;
    let active_list = saved_list
        .as_str()
        .filter(|_| mode != RestoreMode::Replace)
        .unwrap_or(active_list);
    for list in lists {
        restore_list(&tx, list, mode)?;
    }
    upsert_setting(
        &tx,
        PREFERENCES,
        "vocabulary-active-list",
        &json!(active_list),
    )?;
    tx.commit()?;
    Ok(active_list.to_owned())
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

fn repair_imported_default(lists: &mut Vec<Progress>, reading: Option<&mut Value>) -> DbResult<()> {
    let Some(default) = lists
        .iter_mut()
        .find(|list| list.list_id.trim() == "default")
    else {
        return Ok(());
    };
    if default.cleared || !is_polluted_default(default.words.iter().map(|word| &word.meaning)) {
        return Ok(());
    }
    let original = std::mem::replace(&mut default.words, bundled_progress_words()?);
    let Some(terms) = reading
        .and_then(|value| value.get_mut("document"))
        .and_then(|value| value.pointer_mut("/reading/terms"))
        .and_then(Value::as_array_mut)
    else {
        return Ok(());
    };
    let mut owners = std::collections::HashMap::new();
    for word in original {
        if let Some(id) = word.source_fields.get("id").and_then(Value::as_str) {
            owners.insert(id.to_owned(), word);
        }
    }
    let mut relocated = Vec::new();
    for term in terms {
        let owner = &term["wordRef"];
        if owner.get("listId").and_then(Value::as_str) != Some("default") {
            continue;
        }
        let Some(old_id) = owner.get("wordId").and_then(Value::as_str) else {
            continue;
        };
        let Some(word) = owners.remove(old_id) else {
            continue;
        };
        if term.get("normalizedTerm").and_then(Value::as_str)
            != Some(normalize_term(&word.word).as_str())
        {
            continue;
        }
        term["wordRef"]["listId"] = json!("reading-highlights");
        relocated.push(word);
    }
    if relocated.is_empty() {
        return Ok(());
    }
    if let Some(list) = lists
        .iter_mut()
        .find(|list| list.list_id.trim() == "reading-highlights")
    {
        let mut seen: std::collections::HashSet<_> = list
            .words
            .iter()
            .map(|word| normalize_term(&word.word))
            .collect();
        list.words.extend(
            relocated
                .into_iter()
                .filter(|word| seen.insert(normalize_term(&word.word))),
        );
    } else {
        lists.push(Progress {
            kind: "progress".into(),
            version: "0.6.2-fix".into(),
            list_id: "reading-highlights".into(),
            name: None,
            config: Map::new(),
            words: relocated,
            cleared: false,
        });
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
        let key = json!(["default", id]).to_string();
        crate::delete_setting(conn, REVIEW, &key)?;
        crate::delete_setting(conn, METADATA, &key)?;
    }
    super::list_membership::clear_list_notes(conn, "default", ids)?;
    super::list_membership::clear_list_content(conn, "default", ids)
}

fn relocate_reading_graph(
    document: &mut Value,
    ids: &HashMap<String, String>,
    owners: &mut HashSet<String>,
) -> bool {
    let Some(terms) = document
        .pointer_mut("/document/reading/terms")
        .and_then(Value::as_array_mut)
    else {
        return false;
    };
    let mut changed = false;
    for term in terms {
        if term.pointer("/wordRef/listId").and_then(Value::as_str) != Some("default") {
            continue;
        }
        if let Some(id) = term
            .get("normalizedTerm")
            .and_then(Value::as_str)
            .and_then(|key| ids.get(key))
        {
            term["wordRef"] = json!({ "listId": READING_LIST, "wordId": id });
            owners.insert(id.clone());
            changed = true;
        }
    }
    changed
}

fn retain_reading_owners(
    conn: &Connection,
    ids: &HashMap<String, String>,
    owners: &mut HashSet<String>,
) -> DbResult<()> {
    let eligible: HashSet<_> = ids.values().map(String::as_str).collect();
    let mut sources = load_value(conn, READING_SOURCES)?;
    let mut graph_updated = false;
    if let Some(entries) = sources.as_object_mut() {
        for (key, source) in entries {
            match serde_json::from_str::<(String, String)>(key)
                .ok()
                .as_ref()
                .map(|(kind, _)| kind.as_str())
            {
                Some("reading") => {
                    for field in ["manual", "legacyManual", "occurrences", "legacyPending"] {
                        for row in source[field].as_array().into_iter().flatten() {
                            let id = row
                                .as_str()
                                .or_else(|| row.get("itemId").and_then(Value::as_str));
                            if let Some(id) = id.filter(|id| {
                                eligible.contains(id)
                                    && !source["excluded"].as_array().is_some_and(|rows| {
                                        rows.iter().any(|row| row.as_str() == Some(id))
                                    })
                            }) {
                                owners.insert(id.to_owned());
                            }
                        }
                    }
                }
                Some("legacy-backup") => {
                    graph_updated |= relocate_reading_graph(source, ids, owners)
                }
                _ => {}
            }
        }
    }
    if graph_updated {
        upsert_setting(conn, PREFERENCES, READING_SOURCES, &sources)?;
    }
    for mut item in crate::list_settings(conn, Some(READING_IMPORT_INBOX))? {
        if relocate_reading_graph(&mut item.value, ids, owners) {
            upsert_setting(conn, READING_IMPORT_INBOX, &item.key, &item.value)?;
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
        let from = json!(["default", id]).to_string();
        let to = json!([READING_LIST, id]).to_string();
        for namespace in [REVIEW, METADATA] {
            if get_setting(conn, namespace, &to)?.is_some() {
                continue;
            }
            if let Some(entry) = get_setting(conn, namespace, &from)? {
                upsert_setting(conn, namespace, &to, &entry.value)?;
            } else if namespace == REVIEW {
                if let Some(review) = crate::get_vocab(conn, id)?
                    .review
                    .filter(|row| row.initialized || row.last_reviewed_at.is_some())
                {
                    upsert_setting(conn, REVIEW, &to, &json!(review))?;
                }
            }
        }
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

fn restore_list(tx: &Connection, data: Progress, mode: RestoreMode) -> DbResult<()> {
    if !matches!(data.kind.as_str(), "progress" | "progress-backup")
        || data.version.trim().is_empty()
    {
        return Err(validation("expected a vocabulary progress export"));
    }
    let id = data.list_id.trim();
    let preserve_membership = !data.cleared
        && (mode == RestoreMode::KeepLocal || (mode == RestoreMode::UpdateFromBackup && id == "default"));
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
    let mut checked = std::collections::HashSet::new();
    for word in &data.words {
        let key = normalize_term(&word.word);
        if key.is_empty()
            || word.word.chars().count() > 200
            || !checked.insert(key)
            || word.meaning.trim().is_empty()
        {
            return Err(validation("invalid or duplicate vocabulary word"));
        }
        word_review(word)?;
    }

    if !preserve_membership {
        tx.execute(
            "DELETE FROM settings WHERE namespace IN (?1,?2) AND json_valid(key)
         AND json_extract(CASE WHEN json_valid(key) THEN key ELSE NULL END, '$[0]')=?3",
            params![REVIEW, METADATA, id],
        )?;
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
    for word in &data.words {
        let old = super::find_vocab_id_by_normalized(tx, &normalize_term(&word.word))?
            .map(|id| crate::get_vocab(tx, &id))
            .transpose()?;
        if mode == RestoreMode::KeepLocal {
            if let Some(item) = old.as_ref().filter(|item| known.contains(&item.id)) {
                let key = json!([id, item.id]).to_string();
                let reviewed_before_scoped_storage = item.review.as_ref().is_some_and(|review| {
                    review.initialized
                        || review.last_reviewed_at.is_some()
                        || review.due_at.is_some()
                        || review.correct_count > 0
                        || review.lapses > 0
                });
                if id != "default"
                    || reviewed_before_scoped_storage
                    || content.contains_key(&item.id)
                    || notes.contains_key(&item.id)
                    || get_setting(tx, REVIEW, &key)?.is_some()
                {
                    continue;
                }
            }
        }
        let item_id = replace_word(tx, word, old.as_ref(), tag)?;
        let scoped_key = json!([id, item_id]).to_string();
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
        content.insert(item_id.clone(), Value::Object(text));
        upsert_setting(&tx, REVIEW, &scoped_key, &word_review(word)?)?;
        let metadata: Map<String, Value> = [
            "freq",
            "source",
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
            upsert_setting(&tx, METADATA, &scoped_key, &Value::Object(metadata))?;
        } else if mode == RestoreMode::UpdateFromBackup {
            crate::delete_setting(tx, METADATA, &scoped_key)?;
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
        let title = existing_list
            .filter(|_| mode == RestoreMode::KeepLocal)
            .and_then(|list| list.get("title"))
            .and_then(Value::as_str)
            .or(data
                .name
                .as_deref()
                .map(str::trim)
                .filter(|title| !title.is_empty()))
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
            if mode != RestoreMode::KeepLocal || !plan.contains_key(target) {
                plan.insert(target.into(), json!(value.clamp(min, max)));
            }
        }
    }
    if let Some(notify) = data.config.get("notify").and_then(Value::as_bool) {
        if mode != RestoreMode::KeepLocal || !plan.contains_key("notify") {
            plan.insert("notify".into(), json!(notify));
        }
    }
    if let Some(theme @ ("auto" | "light" | "dark")) =
        data.config.get("theme").and_then(Value::as_str)
    {
        if mode != RestoreMode::KeepLocal || !plan.contains_key("theme") {
            plan.insert("theme".into(), json!(theme));
        }
    }
    if let Some(shortcuts) = data
        .config
        .get("shortcuts")
        .filter(|value| value.is_object())
    {
        if mode != RestoreMode::KeepLocal || !plan.contains_key("shortcuts") {
            plan.insert("shortcuts".into(), shortcuts.clone());
        }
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
                {"word": "storedreader", "meaning": "你曾拼写为: stordreader", "correctCount": 6, "box": 3, "note": "original note"}
            ]),
            RestoreMode::Replace,
        );
        let id = super::super::find_vocab_id_by_normalized(&conn, "storedreader")
            .unwrap()
            .unwrap();
        let source_key = json!(["reading", "asset-1"]).to_string();
        let backup_key = json!(["legacy-backup", "v1"]).to_string();
        let graph = json!({"document": {"reading": {"terms": [
            {"normalizedTerm":"storedreader", "wordRef":{"listId":"default","wordId":"legacy"}}
        ]}}});
        let snapshots =
            json!({ (source_key.clone()): {"manual":[id]}, (backup_key.clone()): graph });
        upsert_setting(&conn, PREFERENCES, READING_SOURCES, &snapshots).unwrap();
        conn.execute_batch(
            "CREATE TRIGGER repair_failure BEFORE UPDATE ON settings
            WHEN NEW.namespace='vocabulary-list-order' AND NEW.key='default'
            BEGIN SELECT RAISE(ABORT, 'repair test failure'); END;",
        )
        .unwrap();
        assert!(super::super::core_lexicon::initialize_core_words(&conn).is_err());
        assert_eq!(load_value(&conn, READING_SOURCES).unwrap(), snapshots);
        assert!(
            get_setting(&conn, REVIEW, &json!([READING_LIST, id]).to_string())
                .unwrap()
                .is_none()
        );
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
        let review = get_setting(&conn, REVIEW, &json!([READING_LIST, id]).to_string())
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(review["correctCount"], 6);
        assert_eq!(review["box"], 3);
        assert_eq!(
            load_value(&conn, NOTES).unwrap()[READING_LIST][&id],
            "original note"
        );
        let sources = load_value(&conn, READING_SOURCES).unwrap();
        assert_eq!(sources[&source_key], snapshots[&source_key]);
        assert_eq!(
            sources[&backup_key].pointer("/document/reading/terms/0/wordRef"),
            Some(&json!({"listId": READING_LIST, "wordId": id}))
        );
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
                {"word":"exact", "meaning":"my exact definition", "correctCount":8}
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
        assert_eq!(
            get_setting(&conn, REVIEW, &json!(["default", exact]).to_string())
                .unwrap()
                .unwrap()
                .value["correctCount"],
            8
        );
        assert!(!crate::get_vocab(&conn, &id_of("straypollution"))
            .unwrap()
            .tags
            .contains(&"ielts-core".into()));
    }

    #[test]
    fn polluted_default_restores_core_and_retains_independent_reading_owner() {
        let conn = database();
        let id = "4624a89b-fec0-40c2-aab5-6bc613bc1f02";
        let payload = json!({
            "lists": [{"type": "progress", "version": "0.6.2-fix", "listId": "default", "config": {}, "words": [
                {"id": "old-reader", "word": "readeronlyword", "meaning": "你曾拼写为: readerword", "note": "keep my note",
                 "box": 4, "correctCount": 9, "interval": 21, "repetitions": 7, "easeFactor": 2.3},
                {"word": "pollutedentry", "meaning": "你曾拼写为: pollutentry"},
                {"word": "emperor", "meaning": "你曾拼写为: empror"},
                {"word": "orphanone", "meaning": "first normal row"},
                {"word": "orphantwo", "meaning": "second normal row"}
            ]}],
            "activeListId": "default",
            "readingImport": {"id": id, "document": {"schemaVersion": 1, "generation": "old", "reading": {
                "terms": [{"id": "[\"term\",\"readeronlyword\"]", "normalizedTerm": "readeronlyword", "wordRef": {"listId": "default", "wordId": "old-reader"}}]
            }}, "ownerHints": {}}
        });
        restore_payload(&conn, payload.clone()).unwrap();
        restore_payload(&conn, payload).unwrap();
        let default = get_setting(&conn, ORDER, "default").unwrap().unwrap().value;
        let reading = get_setting(&conn, ORDER, "reading-highlights").unwrap().unwrap().value;
        assert_eq!(default.as_array().unwrap().len(), super::super::core_lexicon::bundled_word_positions().unwrap().len());
        assert_eq!(reading.as_array().unwrap().len(), 1);
        let owner_id = reading[0].as_str().unwrap();
        assert!(!default.as_array().unwrap().contains(&json!(owner_id)));
        let emperor = super::super::find_vocab_id_by_normalized(&conn, "emperor").unwrap().unwrap();
        let definition = get_setting(&conn, CONTENT, "default").unwrap().unwrap().value;
        assert_eq!(definition[emperor]["definition"], "n. 皇帝；君主");
        let owner = crate::get_vocab(&conn, owner_id).unwrap();
        assert_eq!(owner.term, "readeronlyword");
        assert!(super::super::find_vocab_id_by_normalized(&conn, "pollutedentry").unwrap().is_none());
        let review = get_setting(&conn, REVIEW, &json!(["reading-highlights", owner_id]).to_string()).unwrap().unwrap().value;
        assert_eq!((review["box"].as_u64(), review["correctCount"].as_u64(), review["intervalDays"].as_f64()), (Some(4), Some(9), Some(21.0)));
        assert_eq!(load_value(&conn, NOTES).unwrap()["reading-highlights"][owner_id], "keep my note");
        let inbox = get_setting(&conn, READING_IMPORT_INBOX, id).unwrap().unwrap().value;
        assert_eq!(inbox.pointer("/document/reading/terms/0/wordRef/listId"), Some(&json!("reading-highlights")));
    }

    #[test]
    fn explicitly_empty_legacy_default_stays_empty_after_core_initialization() {
        let conn = database();
        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        restore_payload(&conn, json!({
            "lists": [{"type": "progress", "version": "0.6.2-fix", "listId": "default", "config": {}, "words": [], "cleared": true}],
            "activeListId": "default"
        })).unwrap();
        crate::delete_setting(&conn, "vocabulary", "core-lexicon-repair-v1").unwrap();
        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        assert_eq!(get_setting(&conn, ORDER, "default").unwrap().unwrap().value, json!([]));
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM vocabulary_items WHERE EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value='ielts-core')", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn reading_import_is_atomic_and_acknowledged_receipts_are_not_requeued() {
        let conn = database();
        let id = "4624a89b-fec0-40c2-aab5-6bc613bc1f02";
        let document = json!({ "schemaVersion": 1, "generation": "original", "reading": { "articles": [] }, "tombstones": {} });
        let mut payload = json!({
            "lists": [{ "type": "progress", "version": "0.6.2-fix", "listId": "default", "config": {},
                "words": [{ "word": "embassy", "meaning": "大使馆" }] }],
            "activeListId": "default",
            "readingImport": { "id": id, "document": document, "ownerHints": {} },
        });
        let mut invalid = payload.clone();
        invalid["lists"][0]["words"][0]["meaning"] = json!("");
        assert!(restore_payload(&conn, invalid).is_err());
        let mut invalid_id = payload.clone();
        invalid_id["readingImport"]["id"] = json!("not a UUID");
        assert!(restore_payload(&conn, invalid_id).is_err());
        let mut invalid_graph = payload.clone();
        invalid_graph["readingImport"]["document"]["reading"]["articles"] =
            json!([{"id": "invalid"}]);
        assert!(restore_payload(&conn, invalid_graph).is_err());
        assert!(get_setting(&conn, READING_IMPORT_INBOX, id)
            .unwrap()
            .is_none());
        assert!(crate::list_vocab(&conn, 10, 0).unwrap().is_empty());
        assert!(acknowledge_reading_import(&conn, id).is_err());

        assert_eq!(restore_payload(&conn, payload.clone()).unwrap(), "default");
        assert_eq!(crate::list_vocab(&conn, 10, 0).unwrap()[0].term, "embassy");
        assert_eq!(
            get_setting(&conn, READING_IMPORT_INBOX, id)
                .unwrap()
                .unwrap()
                .value,
            json!({ "document": document, "ownerHints": {} })
        );
        assert!(acknowledge_reading_import(&conn, id)
            .unwrap()
            .value
            .is_null());
        assert!(acknowledge_reading_import(&conn, id)
            .unwrap()
            .value
            .is_null());
        payload["readingImport"]["document"]["generation"] = json!("duplicate");
        restore_payload(&conn, payload).unwrap();
        assert!(get_setting(&conn, READING_IMPORT_INBOX, id)
            .unwrap()
            .unwrap()
            .value
            .is_null());
    }

    #[test]
    fn legacy_bundle_preserves_pre_scoped_core_progress_and_bundled_order() {
        let conn = database();
        let term = crate::upsert_vocab(
            &conn,
            &UpsertVocabCommand {
                id: Some("older-personal-id".into()),
                term: "emperor".into(),
                definition: Some("本地释义".into()),
                phonetic: None,
                part_of_speech: None,
                example: None,
                source_asset_id: None,
                source_attempt_id: None,
                tags: vec![],
            },
        )
        .unwrap();
        super::super::core_lexicon::initialize_core_words(&conn).unwrap();
        crate::review_vocab(
            &conn,
            &crate::ReviewVocabCommand {
                item_id: term.id.clone(),
                grade: 3,
            },
        )
        .unwrap();
        let old = crate::get_vocab(&conn, &term.id).unwrap();
        let backup = json!({ "type":"progress", "version":"0.6.2-fix", "listId":"default", "config":{}, "words":[
            { "word":"emperor", "meaning":"旧备份释义", "correctCount":42 },
            { "word":"extra-study-entry", "meaning":"导入的新词", "correctCount":1 }
        ] });
        for _ in 0..2 {
            restore_bundle(
                &conn,
                vec![serde_json::from_value(backup.clone()).unwrap()],
                "default",
            )
            .unwrap();
        }
        assert_eq!(crate::get_vocab(&conn, &term.id).unwrap(), old);
        assert!(
            get_setting(&conn, REVIEW, &json!(["default", term.id]).to_string())
                .unwrap()
                .is_none()
        );
        let order = get_setting(&conn, ORDER, "default").unwrap().unwrap().value;
        assert_eq!(order[0], "older-personal-id");
        let extra = super::super::find_vocab_id_by_normalized(&conn, "extra-study-entry")
            .unwrap()
            .unwrap();
        assert_eq!(order.as_array().unwrap().last().unwrap(), &json!(extra));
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
        let metadata = get_setting(
            &conn,
            METADATA,
            &json!(["spelling-errors-p1", word.id]).to_string(),
        )
        .unwrap()
        .unwrap()
        .value;
        assert_eq!(metadata["errorCount"], 6);
    }

    #[test]
    fn vocabulary_only_backup_updates_matches_and_replaces_named_membership() {
        let conn = database();
        let book = |id, name, words| json!({ "type":"progress", "version":"0.6.2-fix", "listId":id, "name":name, "config":{}, "words":words });
        for row in [
            book(
                "default",
                "Core",
                json!([
                    { "word":"apple", "meaning":"local core", "phonetic":"scoped original" },
                    { "word":"orange", "meaning":"keep this" }
                ]),
            ),
            book(
                "list:named",
                "Local name",
                json!([
                    { "word":"apple", "meaning":"local named", "phonetic":"other phonetic" },
                    { "word":"banana", "meaning":"detach this" }
                ]),
            ),
        ] {
            restore(&conn, serde_json::from_value(row).unwrap()).unwrap();
        }
        let mut bundle = Vec::new();
        for (id, name) in [("default", "Core"), ("list:named", "Incoming name")] {
            bundle.push(book(
                id,
                name,
                json!([
                    { "word":"apple", "meaning":"from backup", "correctCount":5 }
                ]),
            ));
        }
        restore_payload(
            &conn,
            json!({ "lists": bundle, "activeListId": "default", "updateExisting": true }),
        )
        .unwrap();
        let word = super::super::find_vocab_id_by_normalized(&conn, "apple")
            .unwrap()
            .unwrap();
        for (id, phonetic) in [
            ("default", "scoped original"),
            ("list:named", "other phonetic"),
        ] {
            let content = get_setting(&conn, CONTENT, id).unwrap().unwrap().value;
            assert_eq!(content[&word]["phonetic"], phonetic);
            assert_eq!(content[&word]["definition"], "from backup");
            let key = json!([id, word]).to_string();
            assert_eq!(
                get_setting(&conn, REVIEW, &key).unwrap().unwrap().value["correctCount"],
                5
            );
        }
        let lists = load_value(&conn, LISTS).unwrap();
        assert_eq!(lists[0]["title"], "Incoming name");
        assert_eq!(lists[0]["members"], json!([word]));
        assert_eq!(
            get_setting(&conn, ORDER, "default")
                .unwrap()
                .unwrap()
                .value
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn legacy_bundle_merge_keeps_local_progress_and_rolls_back_partial_imports() {
        let conn = database();
        let book = |id: &str, meaning: &str, correct: u32| {
            json!({
                "type": "progress", "version": "0.6.2-fix", "listId": id, "config": {},
                "words": [{ "word": "apple", "meaning": meaning, "correctCount": correct }]
            })
        };
        let first = book("list:first", "本地释义", 12);
        restore(&conn, serde_json::from_value(first).unwrap()).unwrap();
        let incoming = [
            book("list:first", "旧释义", 2),
            book("list:second", "另一份释义", 4),
        ];
        let bundle = || {
            incoming
                .iter()
                .cloned()
                .map(|value| serde_json::from_value(value).unwrap())
                .collect()
        };
        assert_eq!(
            restore_bundle(&conn, bundle(), "list:second").unwrap(),
            "list:first"
        );
        restore_bundle(&conn, bundle(), "list:second").unwrap();
        let word = &crate::list_vocab(&conn, 10, 0).unwrap()[0];
        assert_eq!(word.definition.as_deref(), Some("本地释义"));
        for (id, count, definition) in [
            ("list:first", 12, "本地释义"),
            ("list:second", 4, "另一份释义"),
        ] {
            let key = json!([id, word.id]).to_string();
            assert_eq!(
                get_setting(&conn, REVIEW, &key).unwrap().unwrap().value["correctCount"],
                count
            );
            assert_eq!(
                get_setting(&conn, CONTENT, id).unwrap().unwrap().value[&word.id]["definition"],
                definition
            );
        }
        let invalid = [
            book("list:rollback", "临时释义", 5),
            book("unknown", "无效", 4),
        ]
        .into_iter()
        .map(|value| serde_json::from_value(value).unwrap())
        .collect();
        assert!(restore_bundle(&conn, invalid, "list:rollback").is_err());
        assert!(get_setting(&conn, CONTENT, "list:rollback")
            .unwrap()
            .is_none());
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
        let first_key = json!(["list:first", items[0].id]).to_string();
        let second_key = json!(["list:second", items[0].id]).to_string();
        let first_state = get_setting(&conn, REVIEW, &first_key)
            .unwrap()
            .unwrap()
            .value;
        let second_state = get_setting(&conn, REVIEW, &second_key)
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(first_state["box"], 4);
        assert_eq!(first_state["correctCount"], 3);
        assert_eq!(second_state["box"], 2);
        assert_eq!(second_state["correctCount"], 1);
        let metadata = get_setting(&conn, METADATA, &first_key)
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(metadata["freq"], 0.23);
        assert_eq!(metadata["source"], "P1 听力练习");
        assert!(get_setting(&conn, METADATA, &second_key).unwrap().is_none());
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

        let mut invalid = first;
        invalid["words"][0]["nextReview"] = json!("invalid");
        assert!(restore(&conn, serde_json::from_value(invalid).unwrap()).is_err());
        assert_eq!(
            get_setting(&conn, REVIEW, &first_key)
                .unwrap()
                .unwrap()
                .value,
            first_state
        );
    }
}
