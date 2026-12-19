//! Read the existing expression-study settings without shipping whole rounds
//! with progress or replaying the answer history to show a page of headings.
use std::collections::HashMap;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;

use crate::{DbError, DbResult};

const NAMESPACE: &str = "expression-study";

pub fn progress(conn: &Connection) -> DbResult<HashMap<String, Value>> {
    let mut query = conn.prepare_cached(
        "SELECT value_json FROM settings
         WHERE namespace=?1 AND key GLOB 'item:*' ORDER BY key",
    )?;
    let mut result = HashMap::new();
    let mut rows = query.query([NAMESPACE])?;
    while let Some(row) = rows.next()? {
        let mut item: Value = serde_json::from_str(&row.get::<_, String>(0)?)
            .map_err(|e| DbError::Validation(format!("expression progress: {e}")))?;
        if let Some(identity) = item["identity"].as_str().map(str::to_owned) {
            result.insert(identity, item["state"].take());
        }
    }
    Ok(result)
}

#[derive(Debug, Serialize)]
pub struct RoundSummary {
    pub key: String,
    pub mode: String,
    pub time: i64,
    pub total: i64,
    pub hits: i64,
    pub elapsed: i64,
    pub answered: i64,
}

#[derive(Debug, Serialize)]
pub struct HistoryPage {
    pub items: Vec<RoundSummary>,
    pub total: usize,
}

/// One instance per shared SQLite connection. Old keys use random UUIDs, so
/// only the saved time orders them. Cache keys alone, never answer payloads.
#[derive(Default)]
pub struct RoundIndex {
    revision: Option<(i64, u64)>,
    keys: Vec<String>,
}

impl RoundIndex {
    pub fn page(&mut self, conn: &Connection, limit: u32, offset: u32) -> DbResult<HistoryPage> {
        let tx = conn.unchecked_transaction()?;
        // data_version sees other writers. total_changes also catches local
        // overwrites, bulk restore and deletion, including same-size edits.
        let version = tx.query_row("PRAGMA main.data_version", [], |row| row.get(0))?;
        let revision = (version, tx.total_changes());
        if self.revision != Some(revision) {
            self.keys = ordered_keys(&tx)?;
            self.revision = Some(revision);
        }
        let start = (offset as usize).min(self.keys.len());
        let end = self.keys.len().min(start + limit.clamp(1, 50) as usize);
        let items = summaries(&tx, &self.keys[start..end])?;
        tx.commit()?;
        Ok(HistoryPage { items, total: self.keys.len() })
    }
}

fn ordered_keys(conn: &Connection) -> DbResult<Vec<String>> {
    let mut query = conn.prepare_cached(
        "SELECT key FROM settings
         WHERE namespace=?1 AND key GLOB 'round:*' AND json_type(value_json,'$.results')='array'
         ORDER BY CAST(value_json->>'time' AS INTEGER) DESC, key",
    )?;
    let keys = query.query_map([NAMESPACE], |row| row.get(0))?;
    Ok(keys.collect::<Result<_, _>>()?)
}

fn summaries(conn: &Connection, keys: &[String]) -> DbResult<Vec<RoundSummary>> {
    let selected = serde_json::to_string(keys).map_err(|e| DbError::Message(e.to_string()))?;
    // Drive the join from the bounded page, using the (namespace,key) PK.
    let mut query = conn.prepare_cached(
        "SELECT s.key, CAST(coalesce(s.value_json->>'mode','') AS TEXT),
                CAST(coalesce(s.value_json->>'time',0) AS INTEGER),
                CAST(coalesce(s.value_json->>'total',0) AS INTEGER),
                CAST(coalesce(s.value_json->>'hits',0) AS INTEGER),
                CAST(coalesce(s.value_json->>'elapsed',0) AS INTEGER),
                json_array_length(s.value_json,'$.results')
         FROM json_each(?1) page CROSS JOIN settings s
         WHERE s.namespace=?2 AND s.key=page.value
         ORDER BY page.key",
    )?;
    let rows = query.query_map([selected.as_str(), NAMESPACE], |row| {
        Ok(RoundSummary {
            key: row.get(0)?,
            mode: row.get(1)?,
            time: row.get(2)?,
            total: row.get(3)?,
            hits: row.get(4)?,
            elapsed: row.get(5)?,
            answered: row.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn results(conn: &Connection, round_key: &str) -> DbResult<Value> {
    if !round_key.starts_with("round:") {
        return Err(DbError::Validation("invalid expression round key".into()));
    }
    let mut round = crate::get_setting(conn, NAMESPACE, round_key)?
        .ok_or_else(|| DbError::Message("expression round missing".into()))?;
    if !round.value["results"].is_array() {
        return Err(DbError::Validation("invalid expression results".into()));
    }
    Ok(round.value["results"].take())
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/expression_study.rs"]
mod tests;
