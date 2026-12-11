use crate::{
    get_setting, get_vocab, normalize_term, upsert_setting, upsert_vocab, DbError, DbResult,
    UpsertVocabCommand,
};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub term: String,
    pub definition: Option<String>,
    pub example: Option<String>,
    pub phonetic: Option<String>,
    pub freq: Option<f64>,
    pub importance: Option<u8>,
    pub pronunciation_risk: Option<bool>,
    pub spelling_risk: Option<bool>,
    pub topic: Option<String>,
    pub synonym_group: Option<String>,
    pub source_asset_id: Option<String>,
    pub source_attempt_id: Option<String>,
}

#[derive(Default, Serialize)]
pub struct MergeCounts {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
}

const CONTENT: &str = "vocabulary-list-content";
const ORDER: &str = "vocabulary-list-order";
const PREFERENCES: &str = "frontend-preferences";
const LISTS: &str = "vocabulary-custom-lists";

fn validation(message: &str) -> DbError {
    DbError::Validation(message.into())
}

pub fn merge(conn: &Connection, list_id: &str, entries: Vec<Entry>) -> DbResult<MergeCounts> {
    merge_into(conn, list_id, entries, None)
}

pub fn merge_into(
    conn: &Connection,
    list_id: &str,
    entries: Vec<Entry>,
    new_list_title: Option<&str>,
) -> DbResult<MergeCounts> {
    let mut unique = HashSet::new();
    if entries.is_empty()
        || entries.len() > 5000
        || entries.iter().any(|entry| {
            let term = normalize_term(&entry.term);
            term.is_empty()
                || entry.term.chars().count() > 200
                || !unique.insert(term)
                || entry.importance.is_some_and(|level| level > 3)
                || [&entry.topic, &entry.synonym_group].into_iter()
                    .flatten().any(|value| value.chars().count() > 80)
                || [&entry.source_asset_id, &entry.source_attempt_id].into_iter()
                    .flatten().any(|value| value.len() > 512)
                || entry
                    .freq
                    .is_some_and(|value| !value.is_finite() || !(0.0..=1.0).contains(&value))
        })
    {
        return Err(validation("词表包含无效或重复词条"));
    }

    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let tag = super::progress::list_tag(list_id);
    let mut collections = get_setting(&tx, PREFERENCES, LISTS)?.map_or(json!([]), |row| row.value);
    if let Some(title) = new_list_title.map(str::trim) {
        let lists = collections
            .as_array_mut()
            .ok_or_else(|| validation("词表数据不可用"))?;
        if !list_id.starts_with("list:") || title.is_empty() || title.chars().count() > 40 {
            return Err(validation("无效的自定义词表名称"));
        }
        let duplicate = lists.iter().any(|list| {
            list.get("id").and_then(Value::as_str) == Some(list_id)
                || list.get("title").and_then(Value::as_str)
                    .is_some_and(|saved| saved.to_lowercase() == title.to_lowercase())
        });
        if duplicate {
            return Err(validation("词表已存在"));
        }
        lists.push(json!({ "id": list_id, "title": title, "members": [] }));
    }
    let named = collections.as_array_mut().and_then(|lists| {
        lists
            .iter_mut()
            .find(|list| list.get("id").and_then(Value::as_str) == Some(list_id))
    });
    let mut order = if let Some(tag) = tag {
        built_in_order(&tx, list_id, tag)?
    } else {
        named
            .as_ref()
            .and_then(|list| list.get("members"))
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| validation("目标词表已不可用"))?
    };
    let mut members: HashSet<_> = order
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let mut content = get_setting(&tx, CONTENT, list_id)?
        .and_then(|row| row.value.as_object().cloned())
        .unwrap_or_default();
    let mut counts = MergeCounts::default();
    let mut content_changed = false;
    for entry in entries {
        let term = normalize_term(&entry.term);
        let item = if let Some(id) = super::find_vocab_id_by_normalized(&tx, &term)? {
            get_vocab(&tx, &id)?
        } else {
            upsert_vocab(
                &tx,
                &UpsertVocabCommand {
                    id: None,
                    term: entry.term.trim().into(),
                    definition: entry.definition.clone(),
                    phonetic: entry.phonetic.clone(),
                    example: entry.example.clone(),
                    part_of_speech: None,
                    source_asset_id: entry.source_asset_id.clone(),
                    source_attempt_id: entry.source_attempt_id.clone(),
                    tags: Vec::new(),
                },
            )?
        };
        let added = members.insert(item.id.clone());
        if added {
            if let Some(tag) = tag {
                tx.execute(
                    "UPDATE vocabulary_items SET tags_json=json_insert(tags_json, '$[#]', ?1)
                    WHERE id=?2 AND NOT EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value=?1)",
                    (tag, &item.id),
                )?;
            }
            order.push(json!(item.id));
        }
        let original = content.get(&item.id).and_then(Value::as_object);
        let patch: Map<String, Value> = [
            (
                "definition",
                entry.definition.as_deref(),
                item.definition.as_deref(),
            ),
            ("example", entry.example.as_deref(), item.example.as_deref()),
            (
                "phonetic",
                entry.phonetic.as_deref(),
                item.phonetic.as_deref(),
            ),
        ]
        .into_iter()
        .filter_map(|(key, incoming, fallback)| {
            let incoming = incoming.map(str::trim).filter(|text| !text.is_empty())?;
            let existing = original
                .and_then(|row| row.get(key))
                .map_or(fallback, Value::as_str);
            (existing != Some(incoming)).then(|| (key.into(), json!(incoming)))
        })
        .chain(
            entry
                .freq
                .filter(|value| {
                    original
                        .and_then(|row| row.get("freq"))
                        .and_then(Value::as_f64)
                        != Some(*value)
                })
                .map(|value| ("freq".into(), json!(value))),
        )
        .chain([
            ("importance", entry.importance.map(|value| json!(value))),
            ("pronunciationRisk", entry.pronunciation_risk.map(|value| json!(value))),
            ("spellingRisk", entry.spelling_risk.map(|value| json!(value))),
            ("topic", entry.topic.as_deref().map(str::trim).filter(|value| !value.is_empty()).map(|value| json!(value))),
            ("synonymGroup", entry.synonym_group.as_deref().map(str::trim).filter(|value| !value.is_empty()).map(|value| json!(value))),
        ].into_iter().filter_map(|(key, value)| {
            let value = value?;
            (original.and_then(|row| row.get(key)) != Some(&value)).then(|| (key.into(), value))
        }))
        .collect();
        let updated = !patch.is_empty();
        if updated {
            let mut fields = original.cloned().unwrap_or_default();
            fields.extend(patch);
            content.insert(item.id, Value::Object(fields));
            content_changed = true;
        }
        match (added, updated) {
            (true, _) => counts.added += 1,
            (false, true) => counts.updated += 1,
            (false, false) => counts.unchanged += 1,
        }
    }
    if content_changed {
        upsert_setting(&tx, CONTENT, list_id, &Value::Object(content))?;
    }
    if counts.added != 0 {
        if let Some(list) = named {
            list["members"] = Value::Array(order);
            upsert_setting(&tx, PREFERENCES, LISTS, &collections)?;
        } else {
            upsert_setting(&tx, ORDER, list_id, &Value::Array(order))?;
        }
    }
    tx.commit()?;
    Ok(counts)
}

fn built_in_order(conn: &Connection, list_id: &str, tag: &str) -> DbResult<Vec<Value>> {
    let mut query = conn.prepare(
        "SELECT id, normalized_term FROM vocabulary_items
        WHERE EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value=?1) ORDER BY id",
    )?;
    let mut rows = query
        .query_map([tag], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if list_id == "default" {
        let positions = super::core_lexicon::bundled_word_positions()?;
        rows.sort_by_key(|(_, term)| positions.get(term).copied().unwrap_or(usize::MAX));
    }
    let ids: HashSet<_> = rows.iter().map(|(id, _)| id.as_str()).collect();
    let mut seen = HashSet::new();
    let stored = get_setting(conn, ORDER, list_id)?;
    Ok(stored
        .as_ref()
        .and_then(|row| row.value.as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .chain(rows.iter().map(|(id, _)| id.as_str()))
        .filter(|id| ids.contains(id) && seen.insert(*id))
        .map(|id| json!(id))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocab::{read_review, store_review, ReviewState};

    fn database() -> Connection {
        let mut db = Connection::open_in_memory().unwrap();
        crate::migrate(&mut db).unwrap();
        db
    }

    fn entries(rows: Value) -> Vec<Entry> {
        serde_json::from_value(rows).unwrap()
    }

    #[test]
    fn creates_a_named_list_and_copies_scoped_fields_in_the_same_transaction() {
        let conn = database();
        merge(&conn, "custom", entries(json!([{"term":"orchard", "importance":1}]))).unwrap();
        let item = crate::list_vocab(&conn, 10, 0).unwrap().pop().unwrap();
        let words = json!([{"term":"orchard", "importance":3, "pronunciationRisk":true, "spellingRisk":false}]);
        let result = merge_into(&conn, "list:focus", entries(words.clone()), Some("Focus")).unwrap();
        assert_eq!(result.added, 1);
        assert_eq!(get_setting(&conn, PREFERENCES, LISTS).unwrap().unwrap().value,
            json!([{"id":"list:focus", "title":"Focus", "members":[item.id]}]));
        assert_eq!(get_setting(&conn, CONTENT, "list:focus").unwrap().unwrap().value[&item.id],
            json!({"importance":3, "pronunciationRisk":true, "spellingRisk":false}));
        assert_eq!(get_setting(&conn, CONTENT, "custom").unwrap().unwrap().value[&item.id], json!({"importance":1}));
        assert!(merge_into(&conn, "list:duplicate", entries(words), Some("focus")).is_err());
        assert!(get_setting(&conn, CONTENT, "list:duplicate").unwrap().is_none());
        assert!(merge_into(&conn, "list:invalid", entries(json!([{"term":"plum","importance":4}])), Some("Invalid")).is_err());
        assert_eq!(crate::list_vocab(&conn, 10, 0).unwrap().len(), 1);
    }

    #[test]
    fn late_membership_failure_rolls_back_words_tags_and_scoped_content() {
        let conn = database();
        merge(
            &conn,
            "custom",
            entries(json!([{"term":"orchard", "definition":"shared definition"}])),
        )
        .unwrap();
        upsert_setting(
            &conn,
            PREFERENCES,
            LISTS,
            &json!([{"id":"list:hold", "title":"Hold", "members":[]}]),
        )
        .unwrap();
        let before = crate::list_vocab(&conn, 10, 0).unwrap();
        let input = json!([
            {"term":"newword", "definition":"new definition"},
            {"term":"orchard", "definition":"scoped definition", "freq":0.25}
        ]);
        conn.execute_batch(
            "CREATE TRIGGER deny_membership BEFORE UPDATE ON settings
            WHEN NEW.namespace='frontend-preferences' AND NEW.key='vocabulary-custom-lists'
            BEGIN SELECT RAISE(ABORT, 'intentional failure'); END;",
        )
        .unwrap();
        assert!(merge(&conn, "list:hold", entries(input.clone())).is_err());
        assert_eq!(crate::list_vocab(&conn, 10, 0).unwrap(), before);
        assert!(get_setting(&conn, CONTENT, "list:hold").unwrap().is_none());
        assert_eq!(
            get_setting(&conn, PREFERENCES, LISTS)
                .unwrap()
                .unwrap()
                .value[0]["members"],
            json!([])
        );

        conn.execute_batch("DROP TRIGGER deny_membership;").unwrap();
        assert_eq!(
            merge(&conn, "list:hold", entries(input.clone()))
                .unwrap()
                .added,
            2
        );
        assert_eq!(
            merge(&conn, "list:hold", entries(input)).unwrap().unchanged,
            2
        );
        let stored = get_setting(&conn, PREFERENCES, LISTS)
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(stored[0]["members"].as_array().unwrap().len(), 2);
        assert_eq!(stored[0]["members"][1], json!(before[0].id));
        assert_eq!(get_vocab(&conn, &before[0].id).unwrap(), before[0]);
        let scoped = get_setting(&conn, CONTENT, "list:hold")
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(
            scoped[&before[0].id],
            json!({"definition":"scoped definition", "freq":0.25})
        );
    }

    #[test]
    fn merge_updates_only_nonblank_scoped_fields_and_keeps_notes_and_reviews() {
        let conn = database();
        merge(
            &conn,
            "custom",
            entries(json!([{"term":"orchard", "definition":"original", "phonetic":"ɑː"}])),
        )
        .unwrap();
        let item = crate::list_vocab(&conn, 10, 0).unwrap().pop().unwrap();
        let notes = json!({"custom": { (item.id.clone()): "mine" }});
        let review = ReviewState {
            correct_count: 4,
            legacy_box: Some(3),
            ease: 2.5,
            initialized: false,
            intra_cycles: 0,
            interval_days: 1.0,
            repetitions: 0,
            due_at: None,
            last_reviewed_at: None,
            lapses: 0,
        };
        upsert_setting(&conn, PREFERENCES, "vocabulary-notes", &notes).unwrap();
        store_review(&conn, &item.id, "custom", &review).unwrap();
        let changed = merge(
            &conn,
            "custom",
            entries(json!([{"term":"orchard", "definition":"  new  ", "phonetic":"   "}])),
        )
        .unwrap();
        assert_eq!(changed.updated, 1);
        let content = get_setting(&conn, CONTENT, "custom")
            .unwrap()
            .unwrap()
            .value;
        assert_eq!(content[&item.id], json!({"definition":"new"}));
        assert_eq!(
            get_vocab(&conn, &item.id).unwrap().phonetic.as_deref(),
            Some("ɑː")
        );
        assert_eq!(
            get_setting(&conn, PREFERENCES, "vocabulary-notes")
                .unwrap()
                .unwrap()
                .value,
            notes
        );
        assert_eq!(
            read_review(&conn, &item.id, "custom").unwrap(),
            Some(review)
        );
        assert!(merge(
            &conn,
            "list:missing",
            entries(json!([{"term":"neveradded"}]))
        )
        .is_err());
        assert_eq!(crate::list_vocab(&conn, 10, 0).unwrap().len(), 1);
    }
}
