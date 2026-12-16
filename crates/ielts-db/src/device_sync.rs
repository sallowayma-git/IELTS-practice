//! Portable aggregates and revision-aware documents.
//! SQL identifiers are protocol constants. A peer can only supply scalar values.
mod attempts;
mod drafts;
mod entities;
mod handoff;
pub mod merge;
mod revisions;
pub(crate) mod schedule;
mod words;
use crate::sqlite::{DbError, DbResult};
pub use drafts::adopt_on_open;
pub(crate) use entities::drop_triggers;
pub use entities::{attachment, sensitive};
pub use revisions::{copy_text, counts, prune, published, resolve, restore, review, review_matches, review_section, settled, Counts};
use rusqlite::{
    params_from_iter,
    types::{Value as Sql, ValueRef},
    Connection, OptionalExtension,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const FLAGS: &str = "practice_library_flags";
pub type Index = BTreeMap<String, String>;
/// What became of a revision a peer sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Live data changed.
    Applied,
    /// Nothing to do, held for later, or declined: do not send this revision again.
    Settled,
    /// A missing asset or dependency: try again in a later round.
    Unavailable,
}
pub(crate) fn unavailable() -> DbError {
    DbError::Validation("sync.unavailable".into())
}
pub(crate) fn waits(e: &DbError) -> bool {
    let foreign_key = |f: &rusqlite::ffi::Error| f.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY;
    match e {
        DbError::Validation(m) => m == "sync.unavailable",
        DbError::Sqlite(rusqlite::Error::SqliteFailure(f, _)) => foreign_key(f),
        _ => false,
    }
}
pub const REMOVED: &str = "-";
type Row = Vec<Value>;
#[derive(Clone, Serialize, Deserialize, Debug)]
pub enum Record {
    Favorite,
    Document {
        body: Value,
        parents: Vec<String>,
    },
    Removal {
        target: String,
    },
    Attempt {
        fingerprint: Option<String>,
        attempt: Row,
        answers: Vec<Row>,
        evaluations: Vec<Row>,
        events: Vec<Row>,
    },
}

struct Table(&'static str, &'static str, &'static str);
const ATTEMPT:Table=Table("attempts",
"id,activity,asset_id,mode,status,started_at,submitted_at,completed_at,duration_ms,score_value,score_scale,correct_count,question_count,title_snapshot,prompt_snapshot,content_text,schema_version,created_at,updated_at,task_type,submitted_asset_fingerprint,chart_facts_snapshot,chart_image_snapshot",
"id=?1 AND status='completed' AND activity IN ('reading','writing','listening')
AND suite_id IS NULL AND mode NOT IN ('suite','memorize')
AND NOT EXISTS(SELECT 1 FROM writing_simulations WHERE task1_attempt_id=?1 OR task2_attempt_id=?1)
AND (asset_id IS NULL OR EXISTS(SELECT 1 FROM practice_assets p WHERE p.id=attempts.asset_id AND p.activity=attempts.activity
AND json_extract(p.metadata_json,'$.jiufenOwner') IS NULL AND json_extract(p.metadata_json,'$.idictationTestId') IS NULL))");
const ANSWER:Table=Table("attempt_answers","attempt_id,question_id,answer_json,is_correct,weight,question_kind,change_count,visit_count,elapsed_ms,marked,answered_at","attempt_id=?1 ORDER BY question_id");
const EVALUATION:Table=Table("writing_evaluations","attempt_id,id,status,stage,rubric_version,prompt_version,result_json,started_at,completed_at,updated_at",
"attempt_id=?1 AND status IN ('completed','degraded') ORDER BY id");
const EVENT:Table=Table("learning_events","attempt_id,id,event_type,source_kind,source_id,idempotency_key,activity,asset_id,question_id,skill_key,occurred_at,payload_json,schema_version,created_at,updated_at",
"attempt_id=?1 AND user_id='local' AND sensitivity='normal'
AND (source_kind<>'writing_evaluation' OR source_id IN
    (SELECT id FROM writing_evaluations WHERE attempt_id=?1 AND status IN ('completed','degraded'))) AND
(source_kind,event_type) IN (('reading_attempt','attempt_completed'),('listening_attempt','attempt_completed'),
('reading_question','reading_question_outcome'),('listening_question','listening_question_outcome'),
('writing_evaluation','writing_evaluation_completed')) ORDER BY id");

fn invalid() -> DbError {
    DbError::Validation("sync.invalid_record".into())
}
impl Table {
    fn read(&self, c: &Connection, id: &str) -> DbResult<Vec<Row>> {
        let mut q = c.prepare_cached(&format!(
            "SELECT {} FROM {} WHERE {}",
            self.1, self.0, self.2
        ))?;
        let mut rows = q.query([id])?;
        let mut result = Vec::new();
        while let Some(r) = rows.next()? {
            let mut values = Vec::new();
            for i in 0..r.as_ref().column_count() {
                values.push(match r.get_ref(i)? {
                    ValueRef::Integer(n) => Value::from(n),
                    ValueRef::Real(n) if n.is_finite() => Value::from(n),
                    ValueRef::Text(s) => {
                        Value::from(std::str::from_utf8(s).map_err(|_| invalid())?)
                    }
                    ValueRef::Null => Value::Null,
                    _ => return Err(invalid()),
                });
            }
            result.push(values);
        }
        Ok(result)
    }
    fn bind(&self, id: &str, row: &Row) -> DbResult<Vec<Sql>> {
        if row.len() != self.1.split(',').count() || row[0] != id {
            return Err(invalid());
        }
        row.iter()
            .map(|v| match v {
                Value::Null => Ok(Sql::Null),
                Value::String(s) => Ok(Sql::Text(s.clone())),
                Value::Number(n) => n
                    .as_i64()
                    .map(Sql::Integer)
                    .or_else(|| n.as_f64().map(Sql::Real))
                    .ok_or_else(invalid),
                _ => Err(invalid()),
            })
            .collect()
    }
    fn insert(&self, c: &Connection, id: &str, row: &Row) -> DbResult<()> {
        let args = self.bind(id, row)?;
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({})",
            self.0,
            self.1,
            vec!["?"; args.len()].join(",")
        );
        c.prepare_cached(&sql)?.execute(params_from_iter(args))?;
        Ok(())
    }
    /// Insert, or replace the row with the same `key` column.
    fn upsert(&self, c: &Connection, id: &str, row: &Row, key: &str) -> DbResult<()> {
        let args = self.bind(id, row)?;
        let sets = self.1.split(',').filter(|col| *col != key).map(|col| format!("{col}=excluded.{col}"));
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({}) ON CONFLICT({key}) DO UPDATE SET {}",
            self.0,
            self.1,
            vec!["?"; args.len()].join(","),
            sets.collect::<Vec<_>>().join(",")
        );
        c.prepare_cached(&sql)?.execute(params_from_iter(args))?;
        Ok(())
    }
}

pub fn digest<T: Serialize>(item: &T) -> DbResult<String> {
    Ok(hex::encode(Sha256::digest(
        serde_json::to_vec(item).map_err(|_| invalid())?,
    )))
}
pub fn check_binding(c: &Connection, generation: &str) -> DbResult<()> {
    if !c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_binding WHERE generation=?1)",
        [generation],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(DbError::Validation("sync.reset".into()));
    }
    Ok(())
}

fn asset_hash(c: &Connection, attempt: &Row) -> DbResult<Option<String>> {
    if attempt[2].is_null() && attempt[1] == "writing" {
        return Ok(None);
    }
    let id = attempt[2].as_str().ok_or_else(invalid)?;
    let hash: String = c.query_row(
        "SELECT fingerprint FROM practice_assets WHERE id=?1",
        [id],
        |r| r.get(0),
    )?;
    if hash.is_empty() || (!attempt[20].is_null() && attempt[20] != hash) {
        return Err(invalid());
    }
    Ok(Some(hash))
}

fn valid_flag(key: &str) -> bool {
    key.split_once(':').is_some_and(|(a, id)| {
        matches!(a, "reading" | "listening")
            && !id.is_empty()
            && id.len() <= 256
            && !id.starts_with("jiufen")
            && !id.starts_with("idictation")
            && !id.chars().any(char::is_control)
    })
}

pub fn export(c: &Connection, key: &str) -> DbResult<Option<Record>> {
    if key.starts_with("v:") || key.starts_with("x:") {
        return revisions::export(c, key);
    }
    if let Some(k) = key.strip_prefix("f:").filter(|k| valid_flag(k)) {
        let favorite = crate::settings::get_setting(c, FLAGS, k)?
            .is_some_and(|v| v.value["isFavorite"] == true);
        return Ok(favorite.then_some(Record::Favorite));
    }
    let id = key.strip_prefix("a:").ok_or_else(invalid)?;
    let Some(mut attempt) = ATTEMPT.read(c, id)?.pop() else {
        return Ok(None);
    };
    let fingerprint = asset_hash(c, &attempt)?;
    if let Some(image) = attempt[22].as_str() {
        let data = crate::charts::expand(c,image.to_owned())?;
        crate::writing::topics::validate_inline_chart_image(&data)?;
        attempt[22] = data.into();
    }
    let mut events = EVENT.read(c, id)?;
    for event in &mut events {
        if event[3] == "writing_evaluation" {
            let mut data: Value = serde_json::from_str(event[11].as_str().ok_or_else(invalid)?)
                .map_err(|_| invalid())?;
            let obj = data.as_object_mut().ok_or_else(invalid)?;
            obj.retain(|k, _| {
                matches!(
                    k.as_str(),
                    "evaluationId" | "attemptId" | "status" | "stage" | "taskType" | "score"
                )
            });
            event[11] = Value::String(data.to_string());
        }
    }
    Ok(Some(Record::Attempt {
        fingerprint,
        attempt,
        answers: ANSWER.read(c, id)?,
        evaluations: EVALUATION.read(c, id)?,
        events,
    }))
}

/// Cache only hashes. Dirty keys and the read watermark share one WAL snapshot.
#[derive(Default)]
pub struct Catalog {
    pub index: Index,
    pub skipped: usize,
    serial: Option<i64>,
    excluded: std::collections::BTreeSet<String>,
}
impl Catalog {
    pub fn watermark(&self) -> Option<i64> {
        self.serial
    }
    pub fn filtered(&self, allowed: impl Fn(&str, &str) -> bool) -> Self {
        let index: Index = self
            .index
            .iter()
            .filter(|(k, h)| allowed(k, h))
            .map(|(k, h)| (k.clone(), h.clone()))
            .collect();
        Self {
            skipped: self.skipped + self.index.len() - index.len(),
            index,
            ..Default::default()
        }
    }
    pub fn refresh(&mut self, db: &Connection, generation: &str) -> DbResult<()> {
        let tx = db.unchecked_transaction()?;
        check_binding(&tx, generation)?;
        let max: i64 = tx.query_row(
            "SELECT coalesce(max(serial),0) FROM sync_changes",
            [],
            |r| r.get(0),
        )?;
        if self.serial == Some(max) {
            return Ok(());
        }
        let mut keys = BTreeMap::new();
        if self.serial.is_none() {
            entities::enumerate(&tx, &mut keys)?;
            let mut q=tx.prepare("SELECT 'a:'||id FROM attempts WHERE status='completed' AND activity IN ('reading','listening','writing')
                UNION ALL SELECT 'f:'||key FROM settings WHERE namespace='practice_library_flags' AND json_extract(value_json,'$.isFavorite')=1")?;
            for k in q.query_map([], |r| r.get::<_, String>(0))? {
                keys.insert(k?, false);
            }
        }
        let mut q = tx.prepare("SELECT object_key,removed FROM sync_changes WHERE serial>?1")?;
        for r in q.query_map([self.serial.unwrap_or(0)], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
        })? {
            let (key, removed) = r?;
            keys.insert(key, removed);
        }
        for (k, removed) in keys {
            self.excluded.remove(&k);
            self.index.remove(&k);
            if removed {
                self.index.insert(k, REMOVED.into());
                continue;
            }
            match export(&tx, &k) {
                Ok(Some(record)) => {
                    self.index.insert(k, digest(&record)?);
                }
                Ok(None) | Err(DbError::Validation(_)) => {
                    self.excluded.insert(k);
                }
                Err(e) => return Err(e),
            }
        }
        self.skipped = self.excluded.len();
        self.serial = Some(max);
        Ok(())
    }
}

fn json_field(value: &Value) -> DbResult<Value> {
    serde_json::from_str(value.as_str().ok_or_else(invalid)?).map_err(|_| invalid())
}

// Never let a malformed payload poison later json_extract queries. Validate
// content independently of the sender's digest before acquiring a writer.
fn validate(key: &str, record: &Record) -> DbResult<()> {
    use ielts_domain::learning_events::LearningEventType;
    if let Record::Document { body, parents } = record {
        entities::split(key)?;
        if !body.is_object()
            || parents.len() > 24
            || parents
                .iter()
                .any(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(invalid());
        }
        return Ok(());
    }
    if let Record::Removal { target } = record {
        if key != format!("x:{target}")
            || target.len() > 300
            || !(target.starts_with("a:") || target.strip_prefix("f:").is_some_and(valid_flag))
        {
            return Err(invalid());
        }
        return Ok(());
    }
    let Record::Attempt {
        attempt,
        answers,
        evaluations,
        events,
        ..
    } = record
    else {
        return key
            .strip_prefix("f:")
            .filter(|k| valid_flag(k))
            .map(|_| ())
            .ok_or_else(invalid);
    };
    let id = key
        .strip_prefix("a:")
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .ok_or_else(invalid)?;
    if attempt.len() != ATTEMPT.1.split(',').count()
        || attempt[0] != id
        || attempt[4] != "completed"
        || attempt[8].as_u64().is_none()
        || answers.len() > 500
        || events.len() > 1000
        || evaluations.len() > 100
    {
        return Err(invalid());
    }
    match (attempt[1].as_str(), attempt[3].as_str()) {
        (Some("writing"), Some("bank" | "freeform")) if answers.is_empty() => (),
        (Some("reading" | "listening"), Some("single" | "endless")) if evaluations.is_empty() => (),
        _ => return Err(invalid()),
    }
    for row in answers {
        json_field(row.get(2).ok_or_else(invalid)?)?;
    }
    for row in evaluations {
        let result = row.get(6).ok_or_else(invalid)?;
        if !result.is_null() && !json_field(result)?.is_object() {
            return Err(invalid());
        }
    }
    for row in events {
        if row.len() != EVENT.1.split(',').count()
            || row[6] != attempt[1]
            || !json_field(&row[11])?.is_object()
        {
            return Err(invalid());
        }
        let source = row[4].as_str().ok_or_else(invalid)?;
        let kind: LearningEventType =
            serde_json::from_value(row[2].clone()).map_err(|_| invalid())?;
        let version = row[12].as_i64().ok_or_else(invalid)?;
        if version != LearningEventType::SCHEMA_VERSION
            || row[5] != crate::learning_events::event_key(kind, Some(source), version)
        {
            return Err(invalid());
        }
        let valid = match kind {
            LearningEventType::AttemptCompleted => source == id && row[8].is_null(),
            LearningEventType::ReadingQuestionOutcome
            | LearningEventType::ListeningQuestionOutcome => {
                source == format!("{id}:{}", row[8].as_str().ok_or_else(invalid)?)
            }
            LearningEventType::WritingEvaluationCompleted => {
                evaluations.iter().any(|e| e[1] == source)
            }
            _ => false,
        };
        if !valid
            || !row[3]
                .as_str()
                .is_some_and(|s| s.starts_with(attempt[1].as_str().unwrap_or_default()))
        {
            return Err(invalid());
        }
    }
    Ok(())
}

/// Validate untrusted input and hash the frame before taking the app's writer.
pub fn prepare<'a>(
    key: &'a str,
    expected: &'a str,
    record: &'a Record,
) -> DbResult<impl FnOnce(&Connection, &str) -> DbResult<Outcome> + 'a> {
    prepare_signed(key, expected, record, None)
}
pub fn prepare_signed<'a>(
    key: &'a str,
    expected: &'a str,
    record: &'a Record,
    origin: Option<(&'a str, &'a str)>,
) -> DbResult<impl FnOnce(&Connection, &str) -> DbResult<Outcome> + 'a> {
    validate(key, record)?;
    if digest(record)? != expected {
        return Err(invalid());
    }
    Ok(move |c: &Connection, generation: &str| {
        insert_verified(c, generation, key, expected, record, origin)
    })
}

/// Re-export inside the transaction to verify parent links, allowed states,
/// asset identity and the exact agreed digest before commit.
fn insert_verified(
    c: &Connection,
    generation: &str,
    key: &str,
    expected: &str,
    record: &Record,
    origin: Option<(&str, &str)>,
) -> DbResult<Outcome> {
    let tx = c.unchecked_transaction()?;
    check_binding(&tx, generation)?;
    // A deletion here blocks both stages of one attempt: its checkpoint and its result.
    let sibling = key
        .strip_prefix("a:")
        .map(|id| format!("v:draft:{id}"))
        .or_else(|| key.strip_prefix("v:draft:").map(|id| format!("a:{id}")));
    let removed: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_changes WHERE object_key IN (?1,?2) AND removed=1)",
        rusqlite::params![key, sibling],
        |r| r.get(0),
    )?;
    if removed {
        return Ok(Outcome::Settled);
    }
    let outcome = match apply_record(&tx, key, expected, record) {
        Ok(outcome) => outcome,
        // Dropping the transaction takes back whatever the attempt wrote.
        Err(e) if waits(&e) => return Ok(Outcome::Unavailable),
        Err(e) => return Err(e),
    };
    if outcome == Outcome::Settled && !settled(&tx, key, expected)? {
        // Dealt with and not kept anywhere: remember it, so it is not sent again.
        revisions::see(&tx, key, expected)?;
    }
    let agreed = export(&tx, key)?.as_ref().map(digest).transpose()?.as_deref() == Some(expected);
    if let (true, Some((signer, sig))) = (agreed, origin) {
        tx.execute("INSERT INTO sync_origins VALUES(?1,?2,?3,?4) ON CONFLICT(object_key) DO UPDATE SET revision=excluded.revision,signer=excluded.signer,signature=excluded.signature", [key,expected,signer,sig])?;
    }
    tx.commit()?;
    Ok(outcome)
}
fn apply_record(tx: &Connection, key: &str, expected: &str, record: &Record) -> DbResult<Outcome> {
    match record {
        Record::Document { .. } | Record::Removal { .. } => revisions::apply(tx, key, record),
        Record::Attempt { .. } => attempts::apply(tx, key, expected, record),
        Record::Favorite => {
            if export(tx, key)?.is_some() {
                return Ok(Outcome::Settled);
            }
            write_new(tx, key, expected, record, false)?;
            Ok(Outcome::Applied)
        }
    }
}
/// Finish submissions that waited because the learner was still editing here.
pub fn release_held(c: &Connection, generation: &str) -> DbResult<usize> {
    let mut q = c.prepare("SELECT object_key,revision,payload FROM sync_revisions WHERE state='pending' AND object_key LIKE 'a:%'")?;
    let held = q
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut applied = 0;
    for (key, revision, payload) in held {
        let record: Record = serde_json::from_str(&payload).map_err(|_| invalid())?;
        let outcome = insert_verified(c, generation, &key, &revision, &record, None)?;
        applied += usize::from(outcome == Outcome::Applied);
    }
    Ok(applied)
}

fn write_new(
    tx: &Connection,
    key: &str,
    expected: &str,
    record: &Record,
    finish: bool,
) -> DbResult<()> {
    match record {
        Record::Document { .. } | Record::Removal { .. } => unreachable!(),
        Record::Favorite => {
            let k = key
                .strip_prefix("f:")
                .filter(|k| valid_flag(k))
                .ok_or_else(invalid)?;
            let mut value = crate::settings::get_setting(&tx, FLAGS, k)?
                .map(|v| v.value)
                .unwrap_or_else(|| serde_json::json!({}));
            value
                .as_object_mut()
                .ok_or_else(invalid)?
                .insert("isFavorite".into(), true.into());
            crate::settings::upsert_setting(&tx, FLAGS, k, &value)?;
        }
        Record::Attempt {
            fingerprint,
            attempt,
            answers,
            evaluations,
            events,
        } => {
            let id = key
                .strip_prefix("a:")
                .filter(|id| !id.is_empty() && id.len() <= 256)
                .ok_or_else(invalid)?;
            let mut stored;
            let attempt = if let Some(image) = attempt.get(22).and_then(Value::as_str) {
                stored = attempt.clone();
                stored[22] = crate::charts::store(tx,image)?.into();
                &stored
            } else { attempt };
            if finish {
                let current = entities::read(tx, &format!("v:draft:{id}"))?.ok_or_else(invalid)?;
                if attempt[1] != current["activity"]
                    || attempt[2] != current["asset_id"]
                    || attempt[3] != current["mode"]
                {
                    return Err(invalid());
                }
                let assignments = ATTEMPT
                    .1
                    .split(',')
                    .skip(1)
                    .enumerate()
                    .map(|(i, col)| format!("{col}=json_extract(?1,'$[{}]')", i + 1))
                    .collect::<Vec<_>>()
                    .join(",");
                tx.execute(
                    &format!("UPDATE attempts SET {assignments} WHERE id=?2"),
                    [&serde_json::json!(attempt).to_string(), id],
                )?;
                crate::safety::with_delete_gate(tx, || {
                    tx.execute("DELETE FROM attempt_answers WHERE attempt_id=?1", [id])?;
                    Ok(())
                })?;
            } else {
                ATTEMPT.insert(&tx, id, attempt)?;
            }
            if attempt[1] == "writing" {
                // The historical editor clones this immutable submitted text.
                // No active drafts, request IDs or submit tokens cross devices.
                let text = attempt[15].as_str().ok_or_else(invalid)?;
                tx.execute("INSERT INTO writing_drafts(attempt_id,content_text,prompt_snapshot,word_count,updated_at)
                    SELECT id,content_text,prompt_snapshot,?2,updated_at FROM attempts WHERE id=?1 ON CONFLICT(attempt_id) DO UPDATE SET content_text=excluded.content_text,prompt_snapshot=excluded.prompt_snapshot,word_count=excluded.word_count,updated_at=excluded.updated_at,idempotency_key=NULL",
                    rusqlite::params![id,text.split_whitespace().count() as i64])?;
            }
            if &asset_hash(&tx, attempt)? != fingerprint {
                return Err(invalid());
            }
            for (table, rows) in [
                (&ANSWER, answers),
                (&EVALUATION, evaluations),
                (&EVENT, events),
            ] {
                for row in rows {
                    table.insert(&tx, id, row)?;
                }
            }
        }
    }
    if digest(&export(&tx, key)?.ok_or_else(invalid)?)? != expected {
        return Err(invalid());
    }
    Ok(())
}
