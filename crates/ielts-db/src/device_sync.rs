//! Portable aggregates and revision-aware documents.
//! SQL identifiers are protocol constants. A peer can only supply scalar values.
mod attempts;
mod drafts;
mod entities;
mod handoff;
pub mod merge;
mod own_papers;
mod revisions;
mod rows_v1;
pub(crate) mod schedule;
mod settlement;
mod words;
use crate::sqlite::{DbError, DbResult};
use ielts_domain::authored::AUTHORED_ASSET_PREFIX;
pub use drafts::adopt_on_open;
pub(crate) use settlement::settle_local_submission;
pub(crate) use entities::drop_triggers;
pub use entities::{attachment, sensitive};
pub use revisions::{copy_text, counts, prune, published, resolve, restore, review, review_matches, review_section, settled, Counts};
use rows_v1::*;
use rusqlite::{Connection, OptionalExtension};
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

impl Record {
    /// A truncated attempt must never get past the attachment permission gate.
    pub fn without_chart_image(&self) -> bool {
        match self {
            Self::Attempt { attempt, .. } => attempt.get(attempt_col::IMAGE).is_some_and(Value::is_null),
            Self::Document { body, .. } => body["chart_image_snapshot"].is_null(),
            _ => true,
        }
    }
}

fn invalid() -> DbError {
    DbError::Validation("sync.invalid_record".into())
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
    if attempt[attempt_col::ASSET].is_null() && attempt[attempt_col::ACTIVITY] == "writing" {
        return Ok(None);
    }
    let id = attempt[attempt_col::ASSET].as_str().ok_or_else(invalid)?;
    let hash: String = c.query_row(
        "SELECT fingerprint FROM practice_assets WHERE id=?1",
        [id],
        |r| r.get(0),
    )?;
    let submitted = &attempt[attempt_col::FINGERPRINT];
    if hash.is_empty() || (!submitted.is_null() && *submitted != hash) {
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
            && !id.starts_with(AUTHORED_ASSET_PREFIX)
            && !id.chars().any(char::is_control)
    })
}

pub fn export(c: &Connection, key: &str) -> DbResult<Option<Record>> {
    if own_papers::withheld(c, key)? {
        return Ok(None);
    }
    export_public(c, key)
}
/// The record of a key that `own_papers::withheld` has let through.
fn export_public(c: &Connection, key: &str) -> DbResult<Option<Record>> {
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
    if let Some(image) = attempt[attempt_col::IMAGE].as_str() {
        let data = crate::charts::expand(c,image.to_owned())?;
        crate::writing::topics::validate_inline_chart_image(&data)?;
        attempt[attempt_col::IMAGE] = data.into();
    }
    let mut events = EVENT.read(c, id)?;
    for event in &mut events {
        if event[event_col::SOURCE_KIND] == "writing_evaluation" {
            let mut data = json_field(&event[event_col::PAYLOAD])?;
            let obj = data.as_object_mut().ok_or_else(invalid)?;
            obj.retain(|k, _| {
                matches!(
                    k.as_str(),
                    "evaluationId" | "attemptId" | "status" | "stage" | "taskType" | "score"
                )
            });
            event[event_col::PAYLOAD] = Value::String(data.to_string());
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
            let exported = match own_papers::withheld(&tx, &k) {
                // Not counted as skipped: there is nothing a peer is missing.
                Ok(true) => continue,
                Ok(false) => export_public(&tx, &k),
                Err(e) => Err(e),
            };
            match exported {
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
    if let Record::Document { body, parents } = record {
        let (spec, id) = entities::split(key)?;
        if !body.is_object()
            || parents.len() > 24
            || parents
                .iter()
                .any(|s| s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(invalid());
        }
        return handoff::validate_rows(spec.0, id, body);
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
    ATTEMPT.validate(id, attempt)?;
    if attempt[attempt_col::STATUS] != "completed"
        || attempt[attempt_col::DURATION].as_u64().is_none()
        || answers.len() > 500
        || events.len() > 1000
        || evaluations.len() > 100
    {
        return Err(invalid());
    }
    let activity = attempt[attempt_col::ACTIVITY].as_str().ok_or_else(invalid)?;
    match (activity, attempt[attempt_col::MODE].as_str()) {
        ("writing", Some("bank" | "freeform")) if answers.is_empty() && attempt[attempt_col::CONTENT].is_string() => (),
        ("reading" | "listening", Some("single" | "endless")) if evaluations.is_empty() => (),
        _ => return Err(invalid()),
    }
    for row in answers {
        ANSWER.validate(id, row)?;
        json_field(&row[answer_col::ANSWER])?;
    }
    for row in evaluations {
        EVALUATION.validate(id, row)?;
        let result = &row[evaluation_col::RESULT];
        if !matches!(row[evaluation_col::STATUS].as_str(), Some("completed" | "degraded"))
            || (!result.is_null() && !json_field(result)?.is_object())
        {
            return Err(invalid());
        }
    }
    for row in events {
        validate_event(id, activity, evaluations, row)?;
    }
    Ok(())
}

fn validate_event(id: &str, activity: &str, evaluations: &[Row], row: &[Value]) -> DbResult<()> {
    use ielts_domain::learning_events::LearningEventType;
    EVENT.validate(id, row)?;
    let source = row[event_col::SOURCE].as_str().ok_or_else(invalid)?;
    let kind: LearningEventType = serde_json::from_value(row[event_col::EVENT_TYPE].clone())
        .map_err(|_| invalid())?;
    let version = row[event_col::VERSION].as_i64().ok_or_else(invalid)?;
    if row[event_col::ACTIVITY] != activity || !json_field(&row[event_col::PAYLOAD])?.is_object()
        || version != LearningEventType::SCHEMA_VERSION
        || row[event_col::KEY] != crate::learning_events::event_key(kind, Some(source), version)
    {
        return Err(invalid());
    }
    let question = &row[event_col::QUESTION];
    let source_kind = row[event_col::SOURCE_KIND].as_str().ok_or_else(invalid)?;
    let valid = match (kind, activity, source_kind) {
        (LearningEventType::AttemptCompleted, "reading", "reading_attempt")
        | (LearningEventType::AttemptCompleted, "listening", "listening_attempt") => {
            source == id && question.is_null()
        }
        (LearningEventType::ReadingQuestionOutcome, "reading", "reading_question")
        | (LearningEventType::ListeningQuestionOutcome, "listening", "listening_question") => {
            source == format!("{id}:{}", question.as_str().ok_or_else(invalid)?)
        }
        (LearningEventType::WritingEvaluationCompleted, "writing", "writing_evaluation") => {
            evaluations.iter().any(|e| e[evaluation_col::ID] == source)
        }
        _ => false,
    };
    if !valid {
        return Err(invalid());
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
    // A peer restored from our backup may still hold rows about own papers.
    if own_papers::owned(&tx, key)? {
        revisions::see(&tx, key, expected)?;
        tx.commit()?;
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
    let mut applied = 0;
    release_held_into(c, generation, &mut applied)?;
    Ok(applied)
}

/// Each entry commits independently. The caller can still notify open pages
/// about earlier commits if a later database or binding failure stops the pass.
pub fn release_held_into(c: &Connection, generation: &str, applied: &mut usize) -> DbResult<()> {
    check_binding(c, generation)?;
    let mut q = c.prepare("SELECT object_key,revision FROM sync_revisions
        WHERE state='pending' AND object_key LIKE 'a:%' ORDER BY saved_at,rowid")?;
    let held = q
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (key, revision) in held {
        match retry_submission(c, generation, &key, &revision) {
            Ok(Outcome::Applied) => *applied += 1,
            Ok(Outcome::Settled | Outcome::Unavailable) => (),
            Err(e) if waits(&e) => (),
            Err(e) if drafts::refuses(&e) => {
                // The failed write has rolled back. A lost binding must
                // abort the batch, even on the conflict path.
                let tx = c.unchecked_transaction()?;
                check_binding(&tx, generation)?;
                revisions::shelve_pending(&tx, &key, &revision)?;
                tx.commit()?;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn retry_submission(c: &Connection, generation: &str, key: &str, revision: &str) -> DbResult<Outcome> {
    let payload: Option<String> = c.prepare_cached(
        "SELECT payload FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='pending'"
    )?.query_row([key, revision], |r| r.get(0)).optional()?;
    let Some(payload) = payload else { return Ok(Outcome::Settled) };
    let record: Record = serde_json::from_str(&payload).map_err(|_| invalid())?;
    let apply = prepare(key, revision, &record)?;
    apply(c, generation)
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
            let attempt = if let Some(image) = attempt[attempt_col::IMAGE].as_str() {
                stored = attempt.clone();
                stored[attempt_col::IMAGE] = crate::charts::store(tx,image)?.into();
                &stored
            } else { attempt };
            if finish {
                let assignments = ATTEMPT.assignments(None);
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
            if attempt[attempt_col::ACTIVITY] == "writing" {
                // The historical editor clones this immutable submitted text.
                // No active drafts, request IDs or submit tokens cross devices.
                let text = attempt[attempt_col::CONTENT].as_str().ok_or_else(invalid)?;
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
