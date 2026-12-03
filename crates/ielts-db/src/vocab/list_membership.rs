//! Detach words from one captured vocabulary list, leaving shared words intact.

use crate::{delete_setting, get_setting, upsert_setting, DbError, DbResult};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::HashSet;

const PREFERENCES: &str = "frontend-preferences";

pub fn remove_items(conn: &Connection, list_id: &str, item_id: Option<&str>) -> DbResult<usize> {
    let (tag, spelling_field) = match list_id {
        "spelling-errors-p1" => ("listening-spelling-p1", Some("p1")),
        "spelling-errors-p4" => ("listening-spelling-p4", Some("p4")),
        "spelling-errors-master" => ("listening-spelling", Some("count")),
        "reading-highlights" => ("reading", None),
        _ => {
            return Err(DbError::Validation(
                "vocabulary list cannot be edited".into(),
            ))
        }
    };
    let tx = conn.unchecked_transaction()?;
    let rows: Vec<(String, String)> = {
        let mut query = tx.prepare(
            "SELECT id,tags_json FROM vocabulary_items
             WHERE (?1 IS NULL OR id=?1)
               AND EXISTS (SELECT 1 FROM json_each(tags_json) WHERE value=?2)",
        )?;
        let rows = query.query_map((item_id, tag), |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    let ids: HashSet<&str> = rows.iter().map(|(id, _)| id.as_str()).collect();
    if ids.is_empty() {
        return Ok(0);
    }
    for (id, tags) in &rows {
        let mut tags: Vec<String> =
            serde_json::from_str(tags).map_err(|error| DbError::Message(error.to_string()))?;
        tags.retain(|value| value != tag);
        let tags =
            serde_json::to_string(&tags).map_err(|error| DbError::Message(error.to_string()))?;
        tx.execute(
            "UPDATE vocabulary_items SET tags_json=?1 WHERE id=?2",
            (&tags, id),
        )?;
        let key = serde_json::json!([list_id, id]).to_string();
        delete_setting(&tx, "vocabulary-review", &key)?;
        delete_setting(&tx, "vocabulary-progress-metadata", &key)?;
        if let Some(field) = spelling_field {
            if let Some(entry) = get_setting(&tx, "vocabulary-spelling", id)? {
                let mut evidence = entry.value;
                if let Some(fields) = evidence.as_object_mut() {
                    fields.remove(field);
                    upsert_setting(&tx, "vocabulary-spelling", id, &evidence)?;
                }
            }
        }
    }

    clear_list_notes(&tx, list_id, &ids)?;
    clear_list_content(&tx, list_id, &ids)?;
    if spelling_field.is_none() {
        clear_reading_occurrences(&tx, &ids)?;
    }
    tx.commit()?;
    Ok(ids.len())
}

pub(super) fn clear_list_content(conn: &Connection, list: &str, ids: &HashSet<&str>) -> DbResult<()> {
    const CONTENT: &str = "vocabulary-list-content";
    if let Some(entry) = get_setting(conn, CONTENT, list)? {
        let mut value = entry.value;
        if let Some(words) = value.as_object_mut() {
            words.retain(|id, _| !ids.contains(id.as_str()));
            upsert_setting(conn, CONTENT, list, &value)?;
        }
    }
    const ORDER: &str = "vocabulary-list-order";
    if let Some(entry) = get_setting(conn, ORDER, list)? {
        let mut value = entry.value;
        if let Some(order) = value.as_array_mut() {
            order.retain(|id| !id.as_str().is_some_and(|id| ids.contains(id)));
            upsert_setting(conn, ORDER, list, &value)?;
        }
    }
    Ok(())
}

pub(super) fn clear_list_notes(conn: &Connection, list: &str, ids: &HashSet<&str>) -> DbResult<()> {
    const KEY: &str = "vocabulary-notes";
    if let Some(entry) = get_setting(conn, PREFERENCES, KEY)? {
        let mut notes = entry.value;
        if let Some(list) = notes.get_mut(list).and_then(Value::as_object_mut) {
            list.retain(|id, _| !ids.contains(id.as_str()));
            upsert_setting(conn, PREFERENCES, KEY, &notes)?;
        }
    }
    Ok(())
}

fn clear_reading_occurrences(conn: &Connection, ids: &HashSet<&str>) -> DbResult<()> {
    const KEY: &str = "reading-vocabulary-occurrences";
    let Some(entry) = get_setting(conn, PREFERENCES, KEY)? else {
        return Ok(());
    };
    let mut sources = entry.value;
    if let Some(sources) = sources.as_object_mut() {
        for (source_id, source) in sources {
            let Ok((activity, _)) = serde_json::from_str::<(String, String)>(source_id) else {
                continue;
            };
            if activity != "reading" {
                continue;
            }
            let mut detached = HashSet::new();
            if let Some(occurrences) = source.get_mut("occurrences").and_then(Value::as_array_mut) {
                occurrences.retain(|row| {
                    let item = row
                        .get("itemId")
                        .and_then(Value::as_str)
                        .filter(|id| ids.contains(id));
                    if let Some(id) = item {
                        detached.insert(id.to_string());
                    }
                    item.is_none()
                });
            }
            if let Some(manual) = source.get_mut("manual").and_then(Value::as_array_mut) {
                manual.retain(|row| {
                    let item = row.as_str().filter(|id| ids.contains(id));
                    if let Some(id) = item {
                        detached.insert(id.to_string());
                    }
                    item.is_none()
                });
            }
            if let Some(manual) = source.get_mut("legacyManual").and_then(Value::as_array_mut) {
                manual.retain(|row| {
                    let item = row.as_str().filter(|id| ids.contains(id));
                    if let Some(id) = item {
                        detached.insert(id.to_string());
                    }
                    item.is_none()
                });
            }
            if let Some(pending) = source
                .get_mut("legacyPending")
                .and_then(Value::as_array_mut)
            {
                pending.retain(|row| {
                    let item = row
                        .get("itemId")
                        .and_then(Value::as_str)
                        .filter(|id| ids.contains(id));
                    if let Some(id) = item {
                        detached.insert(id.to_string());
                    }
                    item.is_none()
                });
            }
            if !detached.is_empty() {
                if let Some(source) = source.as_object_mut() {
                    let mut excluded: Vec<String> = source
                        .get("excluded")
                        .and_then(|value| serde_json::from_value(value.clone()).ok())
                        .unwrap_or_default();
                    excluded.extend(detached);
                    excluded.sort();
                    excluded.dedup();
                    source.insert("excluded".into(), serde_json::json!(excluded));
                }
            }
        }
    }
    upsert_setting(conn, PREFERENCES, KEY, &sources)?;
    Ok(())
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/vocab_list_membership.rs"]
mod tests;
