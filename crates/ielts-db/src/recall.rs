use rusqlite::{params, Connection};
use serde::Serialize;

use crate::coach::REPLAY_ALLOWED;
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
    crate::mistake_book::index_reasons(&tx, None)?;
    tx.commit()?;
    Ok(())
}

/// Rebuilds the index when its row count differs from its sources', as after a
/// restore or an interrupted write the triggers never saw. Two counts, so cheap
/// enough for every start. Returns whether it rebuilt.
pub fn ensure_recall_index_consistent(conn: &Connection) -> DbResult<bool> {
    let (sources, indexed): (i64, i64) = conn.query_row(
        "SELECT (SELECT COUNT(*) FROM recall_sources), (SELECT COUNT(*) FROM recall_fts)",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if sources == indexed {
        return Ok(false);
    }
    rebuild_recall_index(conn)?;
    Ok(true)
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
    // The FTS projection is shared with older installed builds. Check live
    // authority before ranking so superseded or expired rows cannot crowd out hits.
    // A date-only query can also retrieve facts without a generated note.
    let date = input.trim();
    let by_day = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
        && (sources.is_empty() || sources.iter().any(|s| s == "journal"));
    let unexpired = crate::memory::unexpired_sql("'now'");
    let mut stmt = conn.prepare(&format!(
        "WITH hits AS MATERIALIZED ({}),
         visible AS (
           SELECT * FROM hits h WHERE
             (source <> 'journal' OR EXISTS (
                SELECT 1 FROM daily_journals j WHERE j.id=h.ref_id
                  AND j.user_id='local' AND j.status='published'))
             AND (source <> 'message' OR EXISTS (
                SELECT 1 FROM coach_messages m WHERE m.id=h.ref_id AND {REPLAY_ALLOWED}))
             AND (source <> 'thread' OR NOT EXISTS (
                SELECT 1 FROM coach_messages m WHERE m.thread_id=h.ref_id AND m.role='user'
                  AND m.sequence=(SELECT min(f.sequence) FROM coach_messages f
                                  WHERE f.thread_id=m.thread_id AND f.role='user')
                  AND NOT {REPLAY_ALLOWED}))
             AND (source <> 'memory' OR EXISTS (
                SELECT 1 FROM memory_items m WHERE m.id=h.ref_id AND m.user_id='local'
                  AND m.status='active' AND {unexpired}))
             AND (source <> 'weekly' OR EXISTS (
                SELECT 1 FROM dream_runs r WHERE r.id=h.ref_id AND r.user_id='local'
                  AND r.status='completed' AND r.input_hash LIKE 'weekly:%'))
           UNION ALL
           SELECT 'journal',id,NULL,updated_at,journal_date,
             journal_date || ' · 练习记录 ' || coalesce(json_extract(facts_json,'$.attemptsCount'),0), -1.0
           FROM daily_journals WHERE user_id='local' AND journal_date=?5
             AND status='published' AND rendered_markdown IS NULL
         )
         SELECT source,ref_id,thread_id,COALESCE(title,''),
            CASE WHEN source='weekly' THEN body ELSE {SNIPPET} END
         FROM visible ORDER BY {RANK}, occurred_at DESC, ref_id DESC",
        query.matches_sql()
    ))?;
    let mut rows = stmt.query(params![
        query.phrase,
        query.short_terms,
        serde_json::json!(sources).to_string(),
        query.first,
        by_day.then_some(date)
    ])?;
    let mut hits = Vec::new();
    while hits.len() < limit.clamp(1, 30) {
        let Some(row) = rows.next()? else { break };
        let source: String = row.get(0)?;
        let ref_id: String = row.get(1)?;
        let text: String = row.get(4)?;
        let snippet = if source == "weekly" {
            let Some(line) = crate::weekly_report::store::recall_excerpt(&ref_id, &text, &query.first) else {
                continue;
            };
            line
        } else {
            text
        };
        hits.push(RecallHit {
            source,
            ref_id,
            thread_id: row.get(2)?,
            title: row.get(3)?,
            snippet: super::coach::companion::plain_text(&snippet),
        });
    }
    Ok(hits)
}
