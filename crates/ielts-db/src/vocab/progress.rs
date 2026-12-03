use crate::{
    get_setting, normalize_term, upsert_setting, upsert_vocab, DbError, DbResult,
    UpsertVocabCommand,
};
use chrono::DateTime;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Map, Value};

const PREFERENCES: &str = "frontend-preferences";
const REVIEW: &str = "vocabulary-review";
const METADATA: &str = "vocabulary-progress-metadata";
const CONTENT: &str = "vocabulary-list-content";
const ORDER: &str = "vocabulary-list-order";
const LISTS: &str = "vocabulary-custom-lists";
const NOTES: &str = "vocabulary-notes";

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
}

#[derive(Deserialize)]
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

fn list_tag(id: &str) -> Option<&'static str> {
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

fn replace_word(conn: &Connection, word: &Word, term: &str, tag: Option<&str>) -> DbResult<String> {
    let old_id: Option<String> = conn.query_row(
        "SELECT id FROM vocabulary_items WHERE normalized_term=?1 ORDER BY created_at,id LIMIT 1",
        [normalize_term(term)],
        |row| row.get(0),
    ).optional()?;
    let old = old_id
        .as_deref()
        .map(|id| crate::get_vocab(conn, id))
        .transpose()?;
    let item = upsert_vocab(
        conn,
        &UpsertVocabCommand {
            id: old_id,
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

pub fn restore(conn: &Connection, data: Progress) -> DbResult<String> {
    let active_list = data.list_id.trim().to_owned();
    apply_bundle(conn, vec![data], &active_list, false)
}

pub fn restore_bundle(
    conn: &Connection,
    lists: Vec<Progress>,
    active_list: &str,
) -> DbResult<String> {
    apply_bundle(conn, lists, active_list, true)
}

fn apply_bundle(
    conn: &Connection,
    lists: Vec<Progress>,
    active_list: &str,
    merge: bool,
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
    let tx = conn.unchecked_transaction()?;
    let saved_list = load_value(&tx, "vocabulary-active-list")?;
    let active_list = saved_list.as_str().filter(|_| merge).unwrap_or(active_list);
    for list in lists {
        restore_list(&tx, list, merge)?;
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

fn restore_list(tx: &Connection, data: Progress, merge: bool) -> DbResult<()> {
    if !matches!(data.kind.as_str(), "progress" | "progress-backup")
        || data.version.trim().is_empty()
    {
        return Err(validation("expected a vocabulary progress export"));
    }
    let id = data.list_id.trim();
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

    if !merge {
        tx.execute(
            "DELETE FROM settings WHERE namespace IN (?1,?2) AND json_valid(key)
         AND json_extract(CASE WHEN json_valid(key) THEN key ELSE NULL END, '$[0]')=?3",
            params![REVIEW, METADATA, id],
        )?;
        if let Some(tag) = tag {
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
    let mut notes = if merge {
        all_notes
            .get(id)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    } else {
        Map::new()
    };
    let mut content = if merge {
        existing_map(CONTENT)?
    } else {
        Map::new()
    };
    let mut member_ids: Vec<String> = if merge {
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
    if merge && !named {
        let persisted = get_setting(tx, ORDER, id)?;
        let mut query = tx.prepare("SELECT id FROM vocabulary_items WHERE EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value=?1) ORDER BY id")?;
        let current = query
            .query_map([tag], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(order) = persisted.and_then(|row| row.value.as_array().cloned()) {
            member_ids.extend(
                order
                    .into_iter()
                    .filter_map(|item| item.as_str().map(str::to_owned)),
            );
        }
        let mut seen: std::collections::HashSet<_> = member_ids.iter().cloned().collect();
        member_ids.extend(current.into_iter().filter(|item| seen.insert(item.clone())));
    }
    let mut known: std::collections::HashSet<_> = member_ids.iter().cloned().collect();
    for word in &data.words {
        let item_id = replace_word(&tx, word, word.word.trim(), tag)?;
        let scoped_key = json!([id, item_id]).to_string();
        let existing_review = get_setting(tx, REVIEW, &scoped_key)?.is_some();
        let new_member = known.insert(item_id.clone());
        let preserve = merge
            && !new_member
            && (existing_review
                || named
                || id != "default"
                || content.contains_key(&item_id)
                || notes.contains_key(&item_id));
        if preserve {
            continue;
        }
        let mut text = Map::from_iter([(
            "definition".into(),
            Value::String(word.meaning.trim().into()),
        )]);
        for (key, value) in [("example", &word.example), ("phonetic", &word.phonetic)] {
            if let Some(value) = value {
                text.insert(key.into(), Value::String(value.trim().into()));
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
            .filter(|_| merge)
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
    for (source, target, min, max) in [
        ("dailyNew", "newLimit", 0, 200),
        ("reviewLimit", "reviewLimit", 1, 300),
        ("masteryCount", "masteryCount", 1, 10),
    ] {
        if let Some(value) = data.config.get(source).and_then(Value::as_u64) {
            if !merge || !plan.contains_key(target) {
                plan.insert(target.into(), json!(value.clamp(min, max)));
            }
        }
    }
    if let Some(notify) = data.config.get("notify").and_then(Value::as_bool) {
        if !merge || !plan.contains_key("notify") {
            plan.insert("notify".into(), json!(notify));
        }
    }
    if let Some(theme @ ("auto" | "light" | "dark")) =
        data.config.get("theme").and_then(Value::as_str)
    {
        if !merge || !plan.contains_key("theme") {
            plan.insert("theme".into(), json!(theme));
        }
    }
    if let Some(shortcuts) = data
        .config
        .get("shortcuts")
        .filter(|value| value.is_object())
    {
        if !merge || !plan.contains_key("shortcuts") {
            plan.insert("shortcuts".into(), shortcuts.clone());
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
        for payload in [first.clone(), second] {
            restore(&conn, serde_json::from_value(payload).unwrap()).unwrap();
        }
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
        assert_eq!(plan["theme"], "dark");
        assert_eq!(plan["shortcuts"]["easy"], "Q");
        assert_eq!(
            load_value(&conn, "vocabulary-study-plan").unwrap()["newLimit"],
            17
        );
        assert_eq!(
            load_value(&conn, "vocabulary-study-plan").unwrap()["masteryCount"],
            6
        );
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
