use rusqlite::{params, Connection};
use serde::Serialize;

use crate::DbResult;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecallHit {
    pub source: String,
    pub ref_id: String,
    pub thread_id: Option<String>,
    pub title: String,
    pub snippet: String,
}

pub fn rebuild_recall_index(conn: &Connection) -> DbResult<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM recall_fts", [])?;
    tx.execute("INSERT INTO recall_fts SELECT * FROM recall_sources", [])?;
    tx.commit()?;
    Ok(())
}

pub(crate) struct RecallQuery {
    pub phrase: String,
    pub short_terms: String,
    pub first: String,
}

impl RecallQuery {
    pub fn parse(input: &str) -> Option<Self> {
        let clean: String = input
            .to_lowercase()
            .chars()
            .take(240)
            .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
            .collect();
        let words = clean.split_whitespace().take(16).collect::<Vec<_>>();
        let first = words.first()?.to_string();
        let (long, short): (Vec<_>, Vec<_>) = words
            .into_iter()
            .partition(|word| word.chars().count() >= 3);
        let phrase = long
            .iter()
            .map(|word| format!("\"{word}\""))
            .collect::<Vec<_>>()
            .join(" AND ");
        Some(Self {
            phrase,
            short_terms: serde_json::json!(short).to_string(),
            first,
        })
    }

    /// Parameters ?1–?3 are the phrase, short terms and selected sources.
    pub fn matches_sql(&self) -> String {
        let (base_rank, fts) = if self.phrase.is_empty() {
            ("0.0", "?1=''")
        } else {
            ("bm25(recall_fts)", "recall_fts MATCH ?1")
        };
        format!("SELECT source,ref_id,thread_id,occurred_at,title,body,{base_rank} AS rank
          FROM recall_fts
          WHERE {fts}
            AND (?3='[]' OR source IN (SELECT value FROM json_each(?3)))
            AND NOT EXISTS (SELECT 1 FROM json_each(?2) term
              WHERE body NOT LIKE '%' || term.value || '%' AND title NOT LIKE '%' || term.value || '%')")
    }
}

pub(crate) const RANK: &str =
    "rank + 0.000001 * max(0,coalesce(julianday('now')-julianday(occurred_at),365))/30.0";

/// Keep the hit text around the first term. The display projection removes markup.
pub(crate) const SNIPPET: &str =
    "substr(CASE WHEN instr(lower(body),?4)>0 THEN body ELSE title END,
    max(1,instr(lower(body),?4)-40),160)";

pub fn search_recall(
    conn: &Connection,
    input: &str,
    sources: &[String],
    limit: usize,
) -> DbResult<Vec<RecallHit>> {
    let Some(query) = RecallQuery::parse(input) else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare(&format!(
        "WITH hits AS MATERIALIZED ({}) SELECT source,ref_id,thread_id,COALESCE(title,''),{SNIPPET}
         FROM hits ORDER BY {RANK}, occurred_at DESC, ref_id DESC LIMIT ?5",
        query.matches_sql()
    ))?;
    let rows = stmt.query_map(
        params![
            query.phrase,
            query.short_terms,
            serde_json::json!(sources).to_string(),
            query.first,
            limit.clamp(1, 30)
        ],
        |row| {
            Ok(RecallHit {
                source: row.get(0)?,
                ref_id: row.get(1)?,
                thread_id: row.get(2)?,
                title: row.get(3)?,
                snippet: super::coach::companion::plain_text(&row.get::<_, String>(4)?),
            })
        },
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
