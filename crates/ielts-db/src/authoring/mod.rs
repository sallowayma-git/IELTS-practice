//! Papers the learner writes. The draft in `authored_exams` is all the editor
//! changes. Publishing freezes it into an ordinary practice asset, so attempts,
//! history and review need to know nothing about where a paper came from.
//! `authored_versions.payload_json` is the paper; the file behind
//! `practice_assets.content_ref` is a copy of it.

mod compile;

pub use compile::{compile, problems};

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::Deserialize;
use serde_json::{json, Value};

use ielts_domain::authored::{AuthoredActivity, AuthoredPaper, AUTHORED_ASSET_PREFIX};
use ielts_domain::domain::{Activity, AssetSourceKind};
use ielts_domain::dto::PracticeAssetV2;

use crate::listening::assets::{validate_exam_source, ListeningExamSourceV1};
use crate::reading::assets::{
    fingerprint_payload, reading_answerable, set_question_kinds, upsert_practice_asset,
    INDEX_DERIVATION_VERSION,
};
use crate::{DbError, DbResult};

/// The save or publish named a revision that is no longer the latest.
pub const CONFLICT: &str = "authoring.conflict";
/// The paper still has problems, or its recording is not on this machine.
pub const INCOMPLETE: &str = "authoring.incomplete";

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    List,
    Get { id: String },
    Create { paper: Box<AuthoredPaper> },
    Save { id: String, revision: i64, paper: Box<AuthoredPaper> },
    Publish { id: String, revision: i64 },
    Delete { id: String },
}

/// `dir` is the app's authored folder: payload copies, and `audio/` in it.
pub fn apply(conn: &Connection, dir: &Path, action: Action) -> DbResult<Value> {
    match action {
        Action::List => list(conn, dir),
        Action::Get { id } => view(conn, dir, &id),
        Action::Create { paper } => view(conn, dir, &create(conn, &paper)?),
        Action::Save { id, revision, paper } => {
            save(conn, &id, revision, &paper)?;
            view(conn, dir, &id)
        }
        Action::Publish { id, revision } => {
            publish(conn, dir, &id, revision)?;
            view(conn, dir, &id)
        }
        Action::Delete { id } => {
            delete(conn, &id)?;
            Ok(json!({ "deleted": true }))
        }
    }
}

pub fn create(conn: &Connection, paper: &AuthoredPaper) -> DbResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO authored_exams (id, activity, title, draft_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, activity_name(paper.activity), paper.title, serde_json::to_string(paper)?, now()],
    )?;
    Ok(id)
}

/// For any version's asset id, the newest version of the same paper.
pub fn latest_version_of(conn: &Connection, asset_id: &str) -> DbResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT v.asset_id FROM authored_versions own
             JOIN authored_exams e ON e.id = own.exam_id AND e.deleted_at IS NULL
             JOIN authored_versions v ON v.exam_id = e.id
             WHERE own.asset_id = ?1 ORDER BY v.version DESC LIMIT 1",
            [asset_id],
            |row| row.get(0),
        )
        .optional()?)
}

/// Make every payload copy match its version and point `content_ref` at it.
/// Returns how many assets were re-pointed or written. A version that cannot be
/// repaired loses its `content_ref`, so a wrong file is never read; the others
/// are still repaired and the first failure is returned.
pub fn rewrite_files(conn: &Connection, dir: &Path) -> DbResult<usize> {
    let versions = {
        let mut query = conn.prepare(
            "SELECT v.asset_id, p.content_ref FROM authored_versions v
             JOIN practice_assets p ON p.id = v.asset_id",
        )?;
        let rows = query.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let mut changed = 0;
    let mut failure = None;
    for (asset_id, content_ref) in versions {
        // The id names a file, and a restored backup supplied it.
        if !names_a_file(&asset_id) {
            continue;
        }
        match restore_file(conn, dir, &asset_id, content_ref.as_deref()) {
            Ok(repaired) => changed += usize::from(repaired),
            Err(error) => {
                set_content_ref(conn, &asset_id, None)?;
                failure.get_or_insert(DbError::Validation(format!("authored file {asset_id}: {error}")));
            }
        }
    }
    failure.map_or(Ok(changed), Err)
}

/// Whether anything had to be written or re-pointed.
fn restore_file(conn: &Connection, dir: &Path, asset_id: &str, content_ref: Option<&str>) -> DbResult<bool> {
    let payload: String = conn.query_row(
        "SELECT payload_json FROM authored_versions WHERE asset_id = ?1",
        [asset_id],
        |row| row.get(0),
    )?;
    let path = payload_path(dir, asset_id);
    let wanted = path.display().to_string();
    // A file left by another restore can carry this id and different answers.
    let stale = !fs::read(&path).is_ok_and(|bytes| bytes == payload.as_bytes());
    if stale {
        write_atomic(&path, payload.as_bytes())?;
    } else if content_ref == Some(wanted.as_str()) {
        return Ok(false);
    }
    set_content_ref(conn, asset_id, Some(&wanted))?;
    Ok(true)
}

fn set_content_ref(conn: &Connection, asset_id: &str, content_ref: Option<&str>) -> DbResult<()> {
    conn.execute(
        "UPDATE practice_assets SET content_ref = ?2 WHERE id = ?1",
        params![asset_id, content_ref],
    )?;
    Ok(())
}

/// Whether the recording a published version plays is on this machine. True for
/// a version that plays none (reading), false for an unknown version.
pub fn recording_ready(conn: &Connection, dir: &Path, asset_id: &str) -> DbResult<bool> {
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT e.activity, v.payload_json FROM authored_versions v
             JOIN authored_exams e ON e.id = v.exam_id
             WHERE v.asset_id = ?1",
            [asset_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((activity, payload)) = row else {
        return Ok(false);
    };
    if activity != activity_name(AuthoredActivity::Listening) {
        return Ok(true);
    }
    // Validation keeps the audio path relative and of a playable type. A payload
    // it refuses plays nothing; one such paper must not fail a whole list.
    let Ok(source) = serde_json::from_str::<ListeningExamSourceV1>(&payload) else {
        return Ok(false);
    };
    if validate_exam_source(&source).is_err() {
        return Ok(false);
    }
    Ok(source.meta.audio.starts_with("audio/") && dir.join(&source.meta.audio).is_file())
}

struct Exam {
    paper: AuthoredPaper,
    revision: i64,
    published_revision: Option<i64>,
}

fn load(conn: &Connection, id: &str) -> DbResult<Exam> {
    let row: Option<(String, i64, Option<i64>)> = conn
        .query_row(
            "SELECT draft_json, revision, published_revision FROM authored_exams
             WHERE id = ?1 AND deleted_at IS NULL",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let (draft, revision, published_revision) = row.ok_or_else(|| not_found(id))?;
    Ok(Exam { paper: serde_json::from_str(&draft)?, revision, published_revision })
}

fn newest_asset(conn: &Connection, exam_id: &str) -> DbResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT asset_id FROM authored_versions WHERE exam_id = ?1 ORDER BY version DESC LIMIT 1",
            [exam_id],
            |row| row.get(0),
        )
        .optional()?)
}

fn published_audio_missing(
    conn: &Connection,
    dir: &Path,
    activity: &str,
    asset: Option<&str>,
) -> DbResult<bool> {
    match (activity, asset) {
        ("listening", Some(id)) => Ok(!recording_ready(conn, dir, id)?),
        _ => Ok(false),
    }
}

fn view(conn: &Connection, dir: &Path, id: &str) -> DbResult<Value> {
    let exam = load(conn, id)?;
    let latest = newest_asset(conn, id)?;
    let activity = activity_name(exam.paper.activity);
    Ok(json!({
        "id": id,
        "revision": exam.revision,
        "publishedRevision": exam.published_revision,
        "latestAssetId": latest,
        "publishedAudioMissing": published_audio_missing(conn, dir, activity, latest.as_deref())?,
        "problems": problems(&exam.paper),
        "audioMissing": audio_missing(dir, &exam.paper),
        "paper": exam.paper,
    }))
}

fn list(conn: &Connection, dir: &Path) -> DbResult<Value> {
    let mut query = conn.prepare(
        "SELECT id, draft_json, revision, published_revision, updated_at, activity, title FROM authored_exams
         WHERE deleted_at IS NULL ORDER BY updated_at DESC, id",
    )?;
    let mut rows = query.query([])?;
    let mut exams = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        // A draft that cannot be read still has its row, and must not hide the others.
        let draft: Option<AuthoredPaper> = serde_json::from_str(&row.get::<_, String>(1)?).ok();
        let question_count: u64 = draft
            .iter()
            .flat_map(|paper| &paper.groups)
            .flat_map(|group| &group.questions)
            .map(|question| u64::from(question.points))
            .sum();
        let latest = newest_asset(conn, &id)?;
        let activity = row.get::<_, String>(5)?;
        exams.push(json!({
            "latestAssetId": latest,
            "publishedAudioMissing": published_audio_missing(conn, dir, &activity, latest.as_deref())?,
            "id": id,
            "activity": activity,
            "title": row.get::<_, String>(6)?,
            "revision": row.get::<_, i64>(2)?,
            "publishedRevision": row.get::<_, Option<i64>>(3)?,
            "questionCount": question_count,
            "updatedAt": row.get::<_, String>(4)?,
        }));
    }
    Ok(json!({ "exams": exams }))
}

fn save(conn: &Connection, id: &str, revision: i64, paper: &AuthoredPaper) -> DbResult<()> {
    // Published versions of one paper all belong to one subject.
    if load(conn, id)?.paper.activity != paper.activity {
        return Err(DbError::Validation("authoring: a paper cannot change its subject".into()));
    }
    let saved = conn.execute(
        "UPDATE authored_exams SET title = ?3, draft_json = ?4, revision = revision + 1, updated_at = ?5
         WHERE id = ?1 AND revision = ?2 AND deleted_at IS NULL",
        params![id, revision, paper.title, serde_json::to_string(paper)?, now()],
    )?;
    if saved == 0 {
        return Err(DbError::Validation(CONFLICT.into()));
    }
    Ok(())
}

fn delete(conn: &Connection, id: &str) -> DbResult<()> {
    let deleted = conn.execute(
        "UPDATE authored_exams SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now()],
    )?;
    if deleted == 0 {
        return Err(not_found(id));
    }
    Ok(())
}

/// One transaction: the asset, its version row and the file appear together.
/// A revision that was already published makes no new version.
fn publish(conn: &Connection, dir: &Path, id: &str, revision: i64) -> DbResult<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let exam = load(&tx, id)?;
    if exam.revision != revision {
        return Err(DbError::Validation(CONFLICT.into()));
    }
    if !problems(&exam.paper).is_empty() || audio_missing(dir, &exam.paper) {
        return Err(DbError::Validation(INCOMPLETE.into()));
    }
    if exam.published_revision == Some(revision) {
        return Ok(());
    }
    let version: i64 = tx.query_row(
        "SELECT COALESCE(MAX(version), 0) + 1 FROM authored_versions WHERE exam_id = ?1",
        [id],
        |row| row.get(0),
    )?;
    let asset_id = format!("{AUTHORED_ASSET_PREFIX}{id}-v{version}");
    let payload = compile(&exam.paper, &asset_id)?;
    // The file holds exactly these bytes, so one hash serves both graders.
    let text = serde_json::to_string(&payload)?;
    let path = payload_path(dir, &asset_id);
    index_asset(&tx, &exam.paper, &asset_id, &payload, &path)?;
    tx.execute(
        "INSERT INTO authored_versions (asset_id, exam_id, version, payload_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![asset_id, id, version, text, now()],
    )?;
    tx.execute(
        "UPDATE authored_exams SET published_revision = ?2 WHERE id = ?1",
        params![id, revision],
    )?;
    write_atomic(&path, text.as_bytes())?;
    tx.commit()?;
    Ok(())
}

fn index_asset(
    conn: &Connection,
    paper: &AuthoredPaper,
    asset_id: &str,
    payload: &Value,
    path: &Path,
) -> DbResult<()> {
    let fingerprint = fingerprint_payload(payload);
    let (activity, kinds, metadata) = match paper.activity {
        AuthoredActivity::Reading => (
            Activity::Reading,
            crate::reading::question_kinds::classify_question_kinds(payload),
            json!({
                "sha256": fingerprint,
                "derivation": INDEX_DERIVATION_VERSION,
                "answerable": reading_answerable(false, payload),
            }),
        ),
        AuthoredActivity::Listening => (
            Activity::Listening,
            crate::listening::question_kinds::classify_question_kinds(payload),
            listening_metadata(payload, &fingerprint)?,
        ),
    };
    let category = payload
        .pointer("/meta/category")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| paper.category.clone());
    let asset = PracticeAssetV2 {
        schema_version: PracticeAssetV2::SCHEMA_VERSION,
        id: asset_id.to_owned(),
        activity,
        source_kind: AssetSourceKind::Imported,
        source_key: Some(asset_id.to_owned()),
        title: paper.title.trim().to_owned(),
        category,
        difficulty: None,
        frequency: None,
        content_ref: Some(path.display().to_string()),
        fingerprint,
        pdf_only: false,
        metadata: Some(metadata),
    };
    upsert_practice_asset(conn, &asset)?;
    set_question_kinds(conn, asset_id, &kinds)
}

/// Also refuses a payload the listening grader would not accept.
fn listening_metadata(payload: &Value, fingerprint: &str) -> DbResult<Value> {
    let source: ListeningExamSourceV1 = serde_json::from_value(payload.clone())?;
    validate_exam_source(&source)?;
    let parts: BTreeSet<String> = source
        .question_groups
        .iter()
        .map(|group| format!("P{}", group.section))
        .collect();
    Ok(json!({
        "sha256": fingerprint,
        "derivation": INDEX_DERIVATION_VERSION,
        "audio": source.meta.audio,
        "durationSeconds": source.meta.duration_seconds,
        "parts": parts,
    }))
}

fn audio_missing(dir: &Path, paper: &AuthoredPaper) -> bool {
    paper
        .audio
        .as_ref()
        .is_some_and(|audio| !dir.join("audio").join(&audio.file).is_file())
}

fn payload_path(dir: &Path, asset_id: &str) -> PathBuf {
    dir.join(format!("{asset_id}.json"))
}

fn names_a_file(asset_id: &str) -> bool {
    asset_id.starts_with(AUTHORED_ASSET_PREFIX)
        && asset_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn write_atomic(path: &Path, bytes: &[u8]) -> DbResult<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn activity_name(activity: AuthoredActivity) -> &'static str {
    match activity {
        AuthoredActivity::Reading => "reading",
        AuthoredActivity::Listening => "listening",
    }
}

fn not_found(id: &str) -> DbError {
    DbError::Validation(format!("authored paper not found: {id}"))
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

#[cfg(test)]
mod tests;
