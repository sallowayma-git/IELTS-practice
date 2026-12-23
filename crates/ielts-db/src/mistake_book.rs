//! A missed answer remains owned by the practice that produced it.

use std::collections::HashMap;

use dom_query::Document;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::settings::{delete_setting, list_settings, upsert_setting};
use crate::sqlite::{DbError, DbResult};
use crate::reading::scoring::normalize_question_id;

const REASONS: &str = "mistake_reasons";
const ENTRIES: &str = "mistake_entries";

const OCCURRENCES: &str = "
WITH mistakes AS (
    SELECT a.id AS attempt_id, COALESCE(a.asset_id,'') AS asset_id, q.question_id AS question_id,
           a.activity AS activity, COALESCE(a.title_snapshot, asset.title, a.asset_id, '') AS title,
           ielts_attempt_time(COALESCE(a.completed_at, a.submitted_at, a.started_at)) AS completed_at,
           q.question_kind AS question_kind, q.answer_json AS answer, NULL AS correct_answer,
           a.submitted_asset_fingerprint AS asset_fingerprint,
           CASE WHEN a.mode = 'suite' THEN a.suite_id END AS native_suite_id,
           NULL AS online_suite_id, NULL AS part
    FROM attempts a
    JOIN attempt_answers q ON q.attempt_id = a.id
    LEFT JOIN practice_assets asset ON asset.id = a.asset_id
    WHERE a.activity IN ('reading', 'listening') AND a.status = 'completed'
      AND a.mode <> 'memorize' AND q.is_correct = 0
      AND (a.asset_id IS NOT NULL OR ?4 OR (?2 IS NOT NULL AND a.activity = 'listening'))
      AND (NOT ?4 OR (
          a.activity = 'listening'
          AND COALESCE(q.question_kind, '') NOT IN ('single_choice', 'multi_choice', 'matching')
          AND json_type(q.answer_json) IN ('text', 'integer', 'real')
          AND trim(CAST(json_extract(q.answer_json, '$') AS TEXT), char(9,10,11,12,13,32)) <> ''
      ))
      AND (?2 IS NULL OR a.id = ?2)
    UNION ALL
    SELECT slot.submission_id, snapshot.asset_id, comparison.value ->> '$.questionId', 'reading',
           slot.title, ielts_attempt_time(suite.completed_at),
           COALESCE(comparison.value ->> '$.questionKind', (
               SELECT group_data.value ->> '$.kind'
               FROM json_each(snapshot.payload_json, '$.questionGroups') group_data
               JOIN json_each(group_data.value, '$.questionIds') question
               WHERE question.value = comparison.value ->> '$.questionId'
               LIMIT 1
           )),
           comparison.value -> '$.userAnswer', comparison.value -> '$.correctAnswer',
           snapshot.fingerprint, NULL, suite.id, 'P' || slot.part
    FROM remote_reading_suites suite
    JOIN remote_reading_suite_parts slot ON slot.suite_id = suite.id
    JOIN remote_reading_suite_snapshots snapshot ON snapshot.id = slot.snapshot_id
    JOIN json_each(slot.review_json, '$.rows') comparison
    WHERE NOT ?4 AND suite.owner = ?1 AND suite.completed_at IS NOT NULL
      AND json_type(comparison.value, '$.isCorrect') = 'false'
      AND json_type(comparison.value, '$.questionId') = 'text'
      AND (?2 IS NULL OR slot.submission_id = ?2)
)
SELECT m.attempt_id, m.asset_id, m.question_id, m.activity, m.title, m.completed_at, m.question_kind,
       m.answer, m.correct_answer, m.asset_fingerprint, m.native_suite_id, m.online_suite_id, m.part,
       COALESCE(json_extract(entry.value_json, '$.reasonIds'), '[]'),
       CASE WHEN json_type(entry.value_json, '$.note') = 'text'
            THEN json_extract(entry.value_json, '$.note') ELSE '' END
FROM mistakes m
LEFT JOIN settings entry ON entry.namespace = 'mistake_entries'
    AND entry.key = json_array(m.attempt_id, m.question_id)
WHERE (?3 IS NULL OR m.question_id = ?3)
ORDER BY julianday(m.completed_at) DESC, m.attempt_id DESC, m.question_id";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MistakeBook {
    pub occurrences: Vec<MistakeOccurrence>,
    pub reasons: Vec<MistakeReason>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MistakeOccurrence {
    pub attempt_id: String,
    pub asset_id: String,
    pub question_id: String,
    pub activity: String,
    pub title: String,
    pub completed_at: String,
    pub question_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question_label: Option<String>,
    pub answer: Value,
    pub correct_answer: Value,
    pub reason_ids: Vec<String>,
    pub note: String,
    pub asset_fingerprint: Option<String>,
    pub asset_revision: Option<u32>,
    pub suite_id: Option<String>,
    pub online_suite_id: Option<String>,
    pub online_suite_part: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MistakeReason {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Deserialize)]
pub struct SaveMistakeReason {
    pub id: Option<String>,
    pub label: String,
}

#[derive(Debug, Deserialize)]
pub struct DeleteMistakeReason {
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMistakeEntry {
    pub attempt_id: String,
    pub question_id: String,
    pub reason_ids: Vec<String>,
    pub note: String,
}

const PRESETS: &[(&str, &str)] = &[
    ("misread", "审题不清"), ("translation", "翻译不当"), ("location", "定位错误"),
    ("vocabulary", "词义不熟"), ("paraphrase", "漏看同义替换"), ("distractor", "干扰项误导"),
    ("spelling", "拼写错误"), ("timing", "时间不足"),
];

pub fn list_reasons(conn: &Connection) -> DbResult<Vec<MistakeReason>> {
    let mut labels: HashMap<String, String> = PRESETS.iter()
        .map(|&(id, label)| (id.into(), label.into())).collect();
    for entry in list_settings(conn, Some(REASONS))? {
        let label = entry.value.as_str().unwrap_or_default().trim();
        if label.is_empty() {
            labels.remove(&entry.key);
        } else {
            labels.insert(entry.key, label.to_owned());
        }
    }
    Ok(labels.into_iter().map(|(id, label)| MistakeReason { id, label }).collect())
}

// The existing settings triggers index the note. Project every selected label
// into the same search row on edits and after a backup restore.
pub(crate) fn index_reasons(conn: &Connection, entry_key: Option<&str>) -> DbResult<()> {
    update_reason_index(conn, entry_key, None)
}

pub(crate) fn index_reason_references(conn: &Connection, reason_id: &str) -> DbResult<()> {
    update_reason_index(conn, None, Some(reason_id))
}

fn update_reason_index(conn: &Connection, entry_key: Option<&str>, reason_id: Option<&str>) -> DbResult<()> {
    let labels: HashMap<_, _> = list_reasons(conn)?.into_iter().map(|r| (r.id, r.label)).collect();
    conn.execute(
        "UPDATE recall_fts SET body = (
            SELECT coalesce(entry.value_json->>'$.note', '') || ' ' ||
                coalesce((SELECT group_concat(label.value, ' ')
                    FROM json_each(CASE WHEN json_type(entry.value_json, '$.reasonIds') = 'array'
                        THEN entry.value_json->'$.reasonIds'
                        ELSE json_array(entry.value_json->>'$.reasonId') END) id
                    JOIN json_each(?1) label ON label.key=id.value), '')
            FROM settings entry WHERE entry.namespace='mistake_entries' AND entry.key=recall_fts.ref_id)
         WHERE source='mistake' AND (?2 IS NULL OR ref_id=?2)
           AND (?3 IS NULL OR ref_id IN (
               SELECT key FROM settings WHERE namespace='mistake_entries'
                 AND (value_json->>'$.reasonId'=?3 OR ?3 IN (SELECT value FROM json_each(value_json, '$.reasonIds')))
           ))",
        params![json!(labels).to_string(), entry_key, reason_id],
    )?;
    Ok(())
}

fn json_column(row: &Row<'_>, col: usize) -> rusqlite::Result<Value> {
    row.get::<_, Option<String>>(col)?
        .map(|raw| {
            serde_json::from_str(&raw).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    col,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })
        .transpose()
        .map(|value| value.unwrap_or(Value::Null))
}

fn occurrence(row: &Row<'_>) -> rusqlite::Result<MistakeOccurrence> {
    Ok(MistakeOccurrence {
        attempt_id: row.get(0)?,
        asset_id: row.get(1)?,
        question_id: row.get(2)?,
        activity: row.get(3)?,
        title: row.get(4)?,
        completed_at: row.get(5)?,
        question_kind: row.get(6)?,
        question_label: None,
        answer: json_column(row, 7)?,
        correct_answer: json_column(row, 8)?,
        asset_fingerprint: row.get(9)?,
        asset_revision: None,
        suite_id: row.get(10)?,
        online_suite_id: row.get(11)?,
        online_suite_part: row.get(12)?,
        reason_ids: serde_json::from_value(json_column(row, 13)?).unwrap_or_default(),
        note: row.get(14)?,
    })
}

fn book(conn: &Connection, occurrences: Vec<MistakeOccurrence>) -> DbResult<MistakeBook> {
    let mut reasons = list_reasons(conn)?;
    reasons.sort_by(|left, right| left.label.cmp(&right.label).then(left.id.cmp(&right.id)));
    Ok(MistakeBook {
        occurrences,
        reasons,
    })
}

fn list_occurrences(
    conn: &Connection,
    online_owner: Option<&str>,
    listening_fills: bool,
) -> DbResult<Vec<MistakeOccurrence>> {
    let mut statement = conn.prepare(OCCURRENCES)?;
    let rows = statement.query_map(
        params![online_owner, Option::<String>::None, Option::<String>::None, listening_fills],
        occurrence,
    )?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get(conn: &Connection, online_owner: Option<&str>) -> DbResult<MistakeBook> {
    book(conn, list_occurrences(conn, online_owner, false)?)
}

pub fn for_asset(conn: &Connection, activity: &str, id: &str, offset: i64) -> DbResult<Vec<MistakeOccurrence>> {
    let mut statement = conn.prepare(&format!(
        "SELECT * FROM ({OCCURRENCES}) WHERE activity=?5 AND asset_id=?6
         ORDER BY julianday(completed_at) DESC, attempt_id DESC, question_id LIMIT 6 OFFSET ?7"
    ))?;
    let rows = statement.query_map(params![None::<String>, None::<String>, None::<String>, false, activity, id, offset], occurrence)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn recent_for_companion(
    conn: &Connection, activity: Option<&str>, question_kind: Option<&str>, limit: usize,
) -> DbResult<Vec<MistakeOccurrence>> {
    let mut statement = conn.prepare(&format!(
        "SELECT * FROM ({OCCURRENCES}) WHERE (?5 IS NULL OR activity=?5)
         AND (?6 IS NULL OR CASE
           WHEN lower(?6) IN ('tfng','true_false_not_given')
             THEN lower(question_kind) IN ('tfng','true_false_not_given')
           WHEN lower(?6) IN ('ynng','yes_no_not_given')
             THEN lower(question_kind) IN ('ynng','yes_no_not_given')
           ELSE lower(question_kind)=lower(?6)
         END) ORDER BY julianday(completed_at) DESC,attempt_id DESC,question_id LIMIT ?7"
    ))?;
    let rows = statement.query_map(
        params![Option::<String>::None,Option::<String>::None,Option::<String>::None,false,activity,question_kind,limit.clamp(1,20)],
        occurrence,
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[derive(Default)]
struct ListeningFillPaper {
    controls: HashMap<String, bool>,
    labels: HashMap<String, String>,
}

fn verified_listening_paper(
    conn: &Connection,
    asset_id: &str,
    version: &str,
) -> Option<ListeningFillPaper> {
    // Read only local files or an already resident provider payload. The list
    // remains available offline and never restores a provider session.
    let asset = crate::listening::assets::load_listening_asset(conn, asset_id).ok()?;
    if asset.fingerprint != version {
        return None;
    }
    let exam = crate::listening::assets::load_listening_payload(conn, asset_id).ok()?;
    let payload = exam.payload;
    let mut paper = ListeningFillPaper::default();
    for (id, control) in crate::reading::assets::load_controls(&payload) {
        let text = match control.as_str() {
            Some("text" | "textarea" | "number") => true,
            Some("select" | "radio" | "checkbox" | "dragdrop") => false,
            _ => continue,
        };
        paper.controls.insert(id, text);
    }
    for group in payload["questionGroups"].as_array().into_iter().flatten() {
        let Some(html) = group["bodyHtml"].as_str() else { continue };
        let document = Document::from(html);
        for node in document.select("input[name], textarea[name], select[name]").nodes() {
            let Some(name) = node.attr("name") else { continue };
            let id = normalize_question_id(&name);
            let Some(tag) = node.node_name() else { continue };
            let text = tag.as_ref() == "textarea" || (tag.as_ref() == "input"
                && node.attr("type").is_none_or(|kind| {
                    matches!(kind.to_ascii_lowercase().as_str(), "text" | "number" | "search")
                }));
            // Native controls handle the actual value entered for the question.
            // Any explicit choice control takes priority over a text marker.
            paper.controls.entry(id).and_modify(|value| *value &= text).or_insert(text);
        }
    }
    if let Some(labels) = payload["questionDisplayMap"].as_object() {
        for (id, label) in labels {
            if let Some(label) = label.as_str().map(ToOwned::to_owned)
                .or_else(|| label.as_u64().map(|number| number.to_string()))
            {
                paper.labels.insert(normalize_question_id(id), label);
            }
        }
    }
    Some(paper)
}

pub fn get_listening_fills(conn: &Connection) -> DbResult<MistakeBook> {
    let listening = list_occurrences(conn, None, true)?;
    let mut papers = HashMap::new();
    let rows = listening
        .into_iter()
        .filter_map(|mut row| {
            if row.answer.as_str().is_some_and(|answer| answer.trim().is_empty()) {
                return None;
            }
            let paper = row.asset_fingerprint.as_ref().filter(|_| !row.asset_id.is_empty())
                .and_then(|version| papers.entry((row.asset_id.clone(), version.clone()))
                    .or_insert_with(|| verified_listening_paper(conn, &row.asset_id, version))
                    .as_ref());
            let id = normalize_question_id(&row.question_id);
            let text = paper.and_then(|paper| paper.controls.get(&id).copied()).unwrap_or_else(|| {
                // Typed completion and short-answer records from an older or
                // unreachable source remain visible. Labelling can be choice-based.
                matches!(row.question_kind.as_deref(), Some("form_completion" | "notes_completion"
                    | "table_completion" | "flow_chart_completion" | "summary_completion"
                    | "sentence_completion" | "diagram_completion" | "short_answer"))
            });
            if !text {
                return None;
            }
            row.question_label = paper.and_then(|paper| paper.labels.get(&id).cloned());
            Some(row)
        })
        .collect();
    book(conn, rows)
}

pub fn save_reason(conn: &Connection, cmd: SaveMistakeReason) -> DbResult<MistakeReason> {
    let label = cmd.label.trim();
    if label.is_empty() || label.chars().count() > 60 {
        return Err(DbError::Validation("错因标签须为 1–60 个字符".into()));
    }
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let reasons = list_reasons(&tx)?;
    if let Some(id) = cmd.id.as_deref() {
        if !reasons.iter().any(|reason| reason.id == id) {
            return Err(DbError::Validation("错因已不存在".into()));
        }
    }
    if reasons.iter().any(|reason| {
        Some(reason.id.as_str()) != cmd.id.as_deref() && reason.label.eq_ignore_ascii_case(label)
    }) {
        return Err(DbError::Validation("已有同名错因".into()));
    }
    let id = cmd.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    upsert_setting(&tx, REASONS, &id, &json!(label))?;
    if reasons.iter().any(|reason| reason.id == id) {
        index_reason_references(&tx, &id)?;
    }
    tx.commit()?;
    Ok(MistakeReason {
        id,
        label: label.to_owned(),
    })
}

pub fn delete_reason(conn: &Connection, cmd: DeleteMistakeReason) -> DbResult<bool> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    if PRESETS.iter().any(|&(id, _)| id == cmd.id) {
        upsert_setting(&tx, REASONS, &cmd.id, &Value::Null)?;
    } else {
        delete_setting(&tx, REASONS, &cmd.id)?;
    }
    tx.execute(
        "DELETE FROM settings WHERE namespace=?1 AND json_array_length(value_json,'$.reasonIds')=1
         AND value_json->>'$.reasonIds[0]'=?2 AND coalesce(value_json->>'$.note','')=''",
        params![ENTRIES, cmd.id],
    )?;
    tx.execute(
        "UPDATE settings SET value_json=json_set(value_json,'$.reasonIds',
            (SELECT json_group_array(value) FROM json_each(value_json,'$.reasonIds') WHERE value<>?2)),
            updated_at=?3 WHERE namespace=?1 AND ?2 IN (SELECT value FROM json_each(value_json,'$.reasonIds'))",
        params![ENTRIES, cmd.id, chrono::Utc::now().to_rfc3339()],
    )?;
    index_reasons(&tx, None)?;
    tx.commit()?;
    Ok(true)
}

pub fn save_entry(
    conn: &Connection,
    online_owner: Option<&str>,
    cmd: SaveMistakeEntry,
) -> DbResult<bool> {
    let note = &cmd.note;
    if note.chars().count() > 4000 {
        return Err(DbError::Validation("错题笔记最多 4000 个字符".into()));
    }
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let matched = tx
        .query_row(
            OCCURRENCES,
            params![online_owner, cmd.attempt_id, cmd.question_id, false],
            occurrence,
        )
        .optional()?;
    if matched.is_none() {
        return Err(DbError::Validation("该错题已不存在".into()));
    }
    let mut ids = cmd.reason_ids;
    ids.sort();
    ids.dedup();
    let reasons = list_reasons(&tx)?;
    if ids.iter().any(|id| !reasons.iter().any(|reason| &reason.id == id)) {
        return Err(DbError::Validation("错因已不存在".into()));
    }
    let key: String = tx.query_row(
        "SELECT json_array(?1, ?2)",
        params![cmd.attempt_id, cmd.question_id],
        |row| row.get(0),
    )?;
    if ids.is_empty() && note.trim().is_empty() {
        delete_setting(&tx, ENTRIES, &key)?;
    } else {
        upsert_setting(
            &tx,
            ENTRIES,
            &key,
            &json!({ "attemptId": cmd.attempt_id, "reasonIds": ids, "note": note }),
        )?;
        index_reasons(&tx, Some(&key))?;
    }
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/mistake_book.rs"]
mod tests;
