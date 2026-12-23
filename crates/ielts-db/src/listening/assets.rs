//! Listening asset index, resource pack seeding and audio serving.
//!
//! `practice_assets` is the queryable index; the exam payload stays in the
//! resource pack. Check the exam bytes against the indexed pack checksum
//! on load so a replaced file cannot change a saved paper's answer key. Audio never
//! reaches the webview as a path: it is resolved inside the pack root and
//! streamed by the host's `ielts-audio` protocol.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use ielts_domain::domain::{Activity, AssetSourceKind};
use ielts_domain::dto::{PracticeAssetV2, PracticeAssetV2Payload};

use crate::reading::assets::{
    list_assets, practice_asset_from_row, set_question_kinds, strip_answer_attributes, AssetIndexEntry,
};
use crate::reading::scoring::normalize_question_id;
use crate::sqlite::{DbError, DbResult};

use super::question_kinds;

/// The exam payload is a listening recording plus a paper; 32 MiB is far above
/// any IELTS audio file and keeps a corrupt pack from exhausting memory.
const MAX_AUDIO_BYTES: u64 = 32 * 1024 * 1024;

const LISTENING_ACTIVITY: &str = "listening";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningResourceManifestV1 {
    pub schema_version: u32,
    pub assets: Vec<ListeningResourceAsset>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningResourceAsset {
    pub id: String,
    pub file: String,
    pub sha256: String,
}

/// The versioned exam source a listening resource file carries.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningExamSourceV1 {
    pub schema_version: u32,
    pub exam_id: String,
    pub meta: ListeningExamMeta,
    pub question_count: u32,
    pub question_order: Vec<String>,
    pub question_groups: Vec<ListeningQuestionGroup>,
    #[serde(default)]
    pub interaction_model: Value,
    pub answer_key: Map<String, Value>,
    #[serde(default)]
    pub question_display_map: Value,
    #[serde(default)]
    pub review_explanations: Value,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningExamMeta {
    pub title: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub difficulty: Option<String>,
    #[serde(default)]
    pub frequency: Option<String>,
    pub audio: String,
    #[serde(default)]
    pub duration_seconds: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningQuestionGroup {
    pub group_id: String,
    pub section: u8,
    pub kind: String,
    pub question_ids: Vec<String>,
    #[serde(default)]
    pub lead_html: Option<String>,
    #[serde(default)]
    pub body_html: Option<String>,
}

/// Register every asset of a built-in listening pack.
///
/// Returns the number of assets the manifest declares and that were validated.
/// A row already derived from this manifest sha256 at this `content_ref` and
/// derivation version is skipped without reading the file. `content_ref` is an
/// absolute path, so a restored database or moved install directory fails the
/// match and is re-pointed; a derivation bump re-derives every row.
pub fn seed_builtin_listening_pack(conn: &Connection, pack_root: &Path) -> DbResult<usize> {
    let manifest_path = pack_root.join("manifest.json");
    let manifest_raw = fs::read_to_string(&manifest_path)?;
    let manifest: ListeningResourceManifestV1 = serde_json::from_str(&manifest_raw)
        .map_err(|err| DbError::Validation(format!("listening resource manifest: {err}")))?;
    if manifest.schema_version != 1 {
        return Err(DbError::Validation(format!(
            "unsupported listening resource manifest schema: {}",
            manifest.schema_version
        )));
    }

    let tx = conn.unchecked_transaction()?;
    for entry in &manifest.assets {
        validate_relative_path(&entry.file, "listening exam")?;
        let exam_path = pack_root.join(&entry.file);
        if listening_row_is_current(&tx, entry, pack_root, &exam_path)? {
            continue;
        }
        let raw = fs::read_to_string(&exam_path)?;
        let sha256 = hex::encode(Sha256::digest(raw.as_bytes()));
        if sha256 != entry.sha256 {
            return Err(DbError::Validation(format!(
                "listening resource checksum mismatch: {}",
                entry.id
            )));
        }
        let value: Value = serde_json::from_str(&raw).map_err(|err| {
            DbError::Validation(format!("listening resource {}: {err}", entry.id))
        })?;
        let payload: ListeningExamSourceV1 = serde_json::from_value(value.clone()).map_err(|err| {
            DbError::Validation(format!("listening resource {}: {err}", entry.id))
        })?;
        if payload.exam_id != entry.id {
            return Err(DbError::Validation(format!(
                "listening resource examId mismatch: manifest {}, payload {}",
                entry.id, payload.exam_id
            )));
        }
        validate_exam_source(&payload)?;
        // A pack whose recording is missing, unreadable or outside the pack
        // must fail at seed time, not when the learner presses play.
        resolve_pack_audio(pack_root, &payload.meta.audio)?;

        let existing_activity: Option<String> = tx
            .query_row(
                "SELECT activity FROM practice_assets WHERE id = ?1",
                params![entry.id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(activity) = existing_activity {
            if activity != LISTENING_ACTIVITY {
                return Err(DbError::Validation(format!(
                    "listening resource id belongs to a {activity} asset: {}",
                    entry.id
                )));
            }
        }

        let asset = PracticeAssetV2 {
            schema_version: PracticeAssetV2::SCHEMA_VERSION,
            id: entry.id.clone(),
            activity: Activity::Listening,
            source_kind: AssetSourceKind::Builtin,
            source_key: Some(entry.id.clone()),
            title: payload.meta.title.clone(),
            category: payload.meta.category.clone(),
            difficulty: payload.meta.difficulty.clone(),
            frequency: payload.meta.frequency.clone(),
            content_ref: Some(exam_path.display().to_string()),
            fingerprint: sha256.clone(),
            pdf_only: false,
            metadata: Some(json!({
                "resourcePack": pack_root
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(LISTENING_ACTIVITY),
                "sha256": sha256,
                "derivation": crate::reading::assets::INDEX_DERIVATION_VERSION,
                "audio": payload.meta.audio,
                "durationSeconds": payload.meta.duration_seconds,
                "parts": payload.question_groups.iter().map(|g|format!("P{}",g.section)).collect::<std::collections::BTreeSet<_>>(),
            })),
        };
        crate::reading::assets::upsert_practice_asset(&tx, &asset)?;
        set_question_kinds(
            &tx,
            &asset.id,
            &question_kinds::classify_question_kinds(&value),
        )?;
    }
    tx.commit()?;

    Ok(manifest.assets.len())
}

/// True when the indexed row was already derived from this manifest entry at
/// this location (see `reading_row_is_current`): skip reading and hashing it.
/// The recording is only stat-ed (`is_file`, no hashing): a missing file falls
/// through to the full path, which reports it.
fn listening_row_is_current(
    conn: &Connection,
    entry: &ListeningResourceAsset,
    pack_root: &Path,
    exam_path: &Path,
) -> DbResult<bool> {
    let audio: Option<Option<String>> = conn.query_row(
        "SELECT json_extract(metadata_json, '$.audio') FROM practice_assets
         WHERE id = ?1 AND activity = 'listening' AND content_ref = ?2
           AND fingerprint = ?3
           AND json_extract(metadata_json, '$.derivation') = ?4",
        params![
            entry.id,
            exam_path.display().to_string(),
            entry.sha256,
            crate::reading::assets::INDEX_DERIVATION_VERSION,
        ],
        |row| row.get(0),
    ).optional()?;
    Ok(audio
        .flatten()
        .is_some_and(|audio| validate_relative_path(&audio, "listening audio").is_ok() && pack_root.join(audio).is_file()))
}

/// Validate the payload's paper structure before it can become an asset.
pub fn validate_exam_source(payload: &ListeningExamSourceV1) -> DbResult<()> {
    if payload.schema_version != 1 {
        return Err(DbError::Validation(format!(
            "unsupported listening exam schema: {}",
            payload.schema_version
        )));
    }
    if payload.exam_id.trim().is_empty() {
        return Err(DbError::Validation(
            "listening exam is missing examId".into(),
        ));
    }
    validate_relative_path(&payload.meta.audio, "listening audio")?;
    // `audio_mime` owns the supported-extension list; serving and seeding must
    // never disagree about which files can be played.
    audio_mime(Path::new(&payload.meta.audio))?;
    if payload.question_order.is_empty() {
        return Err(DbError::Validation(format!(
            "listening exam {} has no questions",
            payload.exam_id
        )));
    }
    if payload.question_count as usize != payload.question_order.len() {
        return Err(DbError::Validation(format!(
            "listening exam {} declares {} questions but orders {}",
            payload.exam_id,
            payload.question_count,
            payload.question_order.len()
        )));
    }

    let mut ordered = std::collections::BTreeSet::new();
    for raw in &payload.question_order {
        let question_id = normalize_question_id(raw);
        if question_id.is_empty() {
            return Err(DbError::Validation(format!(
                "listening exam {} has an empty question id",
                payload.exam_id
            )));
        }
        if !ordered.insert(question_id.clone()) {
            return Err(DbError::Validation(format!(
                "listening exam {} lists {question_id} twice",
                payload.exam_id
            )));
        }
    }

    // The answer key is the scoring truth. A key that cannot be scored (empty
    // answer, wrong JSON shape) or two raw keys that normalize to the same
    // question would silently score every attempt wrong, so both are rejected
    // here instead of at submit time.
    let mut answer_key = BTreeMap::new();
    for (raw, value) in &payload.answer_key {
        let question_id = normalize_question_id(raw);
        if question_id.is_empty() {
            return Err(DbError::Validation(format!(
                "listening exam {} has an empty answerKey key",
                payload.exam_id
            )));
        }
        if answer_key.insert(question_id.clone(), value).is_some() {
            return Err(DbError::Validation(format!(
                "listening exam {} has answerKey entries that normalize to the same question: {question_id}",
                payload.exam_id
            )));
        }
        validate_answer_value(&payload.exam_id, &question_id, value)?;
    }
    // The interaction control decides how a question is collected, and the
    // scorer already derives it from the kind (`multi_choice` is a checkbox
    // group). A paper that renders a control the scorer never sees would score
    // every answer wrong, so reject the mismatch at seed time. A question with
    // no interactionModel entry keeps its kind-derived control.
    let mut interaction_controls = BTreeMap::new();
    if let Some(model) = payload.interaction_model.as_object() {
        for (raw, entry) in model {
            let question_id = normalize_question_id(raw);
            let Some(control) = entry.get("control").and_then(Value::as_str) else {
                continue;
            };
            if !question_id.is_empty() {
                interaction_controls.insert(question_id, control.to_string());
            }
        }
    }
    let mut grouped = std::collections::BTreeSet::new();
    for group in &payload.question_groups {
        if !(1..=4).contains(&group.section) {
            return Err(DbError::Validation(format!(
                "listening group {} has invalid section {}",
                group.group_id, group.section
            )));
        }
        if !question_kinds::is_allowed_kind(&group.kind) {
            return Err(DbError::Validation(format!(
                "listening group {} has unknown question kind: {}",
                group.group_id, group.kind
            )));
        }
        if group.question_ids.is_empty() {
            return Err(DbError::Validation(format!(
                "listening group {} has no questions",
                group.group_id
            )));
        }
        for raw in &group.question_ids {
            let question_id = normalize_question_id(raw);
            if !ordered.contains(&question_id) {
                return Err(DbError::Validation(format!(
                    "listening group {} references {question_id}, which is not in questionOrder",
                    group.group_id
                )));
            }
            if !answer_key.contains_key(&question_id) {
                return Err(DbError::Validation(format!(
                    "listening question {question_id} has no answerKey entry"
                )));
            }
            if !grouped.insert(question_id.clone()) {
                return Err(DbError::Validation(format!(
                    "listening question {question_id} appears in two groups"
                )));
            }
            if let Some(control) = interaction_controls.get(&question_id) {
                let expects_checkbox = group.kind == "multi_choice";
                if expects_checkbox != (control == "checkbox") {
                    let expected = if expects_checkbox { "checkbox" } else { "not-checkbox" };
                    return Err(DbError::Validation(format!(
                        "listening question {question_id} is {} but declares control {control:?}; expected {expected}",
                        group.kind
                    )));
                }
            }
        }
    }
    if grouped.len() != ordered.len() {
        let unassigned = ordered
            .difference(&grouped)
            .next()
            .cloned()
            .unwrap_or_default();
        return Err(DbError::Validation(format!(
            "listening question {unassigned} is not assigned to a group"
        )));
    }
    Ok(())
}

/// One answer is either a single accepted string or a list of accepted
/// alternatives. Neither form may be empty: an empty answer marks every
/// response wrong while looking like a valid key.
fn validate_answer_value(exam_id: &str, question_id: &str, value: &Value) -> DbResult<()> {
    let invalid = |reason: &str| {
        Err(DbError::Validation(format!(
            "listening exam {exam_id} has an invalid answerKey value for {question_id}: {reason}"
        )))
    };
    match value {
        Value::String(answer) if !answer.trim().is_empty() => Ok(()),
        Value::String(_) => invalid("empty string"),
        Value::Array(answers) if !answers.is_empty() => {
            let all_strings = answers.iter().all(|answer| {
                answer
                    .as_str()
                    .is_some_and(|answer| !answer.trim().is_empty())
            });
            if all_strings {
                Ok(())
            } else {
                invalid("array must contain only non-empty strings")
            }
        }
        Value::Array(_) => invalid("empty array"),
        Value::Null => invalid("null"),
        Value::Bool(_) => invalid("boolean"),
        Value::Number(_) => invalid("number"),
        Value::Object(_) => invalid("object"),
    }
}

/// Resolve `audio` inside `pack_root` for both seeding and serving.
///
/// The relative-path check and the canonicalize containment check live here so
/// the two callers can never disagree about what counts as inside the pack.
/// The result is guaranteed to be an existing regular file.
fn resolve_pack_audio(pack_root: &Path, audio: &str) -> DbResult<PathBuf> {
    validate_relative_path(audio, "listening audio")?;
    let root = pack_root.canonicalize()?;
    let resolved = root.join(audio).canonicalize().map_err(|error| {
        DbError::Validation(format!("listening audio is not accessible ({error}): {audio}"))
    })?;
    if !resolved.starts_with(&root) {
        return Err(DbError::Validation(format!(
            "listening audio escapes the pack root: {audio}"
        )));
    }
    if !resolved.is_file() {
        return Err(DbError::Validation(format!(
            "listening audio is not a regular file: {audio}"
        )));
    }
    Ok(resolved)
}

/// A manifest or payload path must stay inside the pack root.
fn validate_relative_path(raw: &str, label: &str) -> DbResult<()> {
    let invalid = |reason: &str| {
        Err(DbError::Validation(format!(
            "invalid {label} path ({reason}): {raw}"
        )))
    };
    if raw.trim().is_empty() {
        return invalid("empty");
    }
    if raw.contains('\\') {
        // "\Windows\x" has a root but no drive prefix, so is_absolute() is
        // false on Windows and join would discard the pack dir entirely.
        return invalid("backslash");
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return invalid("absolute");
    }
    for component in path.components() {
        match component {
            Component::ParentDir => return invalid("parent directory"),
            Component::RootDir | Component::Prefix(_) => return invalid("rooted"),
            _ => {}
        }
    }
    Ok(())
}

/// Indexed listening assets only. Reuses the fixed `list_assets` filter so a
/// reading or writing row can never leak into the listening library.
pub fn list_listening_assets(conn: &Connection) -> DbResult<Vec<AssetIndexEntry>> {
    list_assets(conn, Some(Activity::Listening))
}

/// Load the listening payload (answer material included).
pub fn load_listening_payload(
    conn: &Connection,
    asset_id: &str,
) -> DbResult<PracticeAssetV2Payload> {
    let asset = load_listening_asset(conn, asset_id)?;
    if asset.metadata.as_ref().is_some_and(|m| m["remoteProvider"] == "jiufen") {
        return crate::reading::load_practice_asset_payload_for_activity(conn, asset_id, Activity::Listening);
    }
    let content_ref = asset.content_ref.as_deref().ok_or_else(|| {
        DbError::Validation(format!("listening asset has no content_ref: {asset_id}"))
    })?;
    let raw = fs::read_to_string(content_ref)?;
    if let Some(expected) = asset.metadata.as_ref().and_then(|m| m["sha256"].as_str()) {
        if expected != asset.fingerprint || hex::encode(Sha256::digest(raw.as_bytes())) != expected {
            return Err(DbError::Validation(format!("listening asset checksum mismatch: {asset_id}")));
        }
    }
    let payload: Value = serde_json::from_str(&raw)
        .map_err(|err| DbError::Validation(format!("listening asset json: {err}")))?;
    Ok(PracticeAssetV2Payload { asset, payload })
}

/// The payload the practice webview may see.
///
/// Same contract as [`crate::reading::assets::load_practice_asset_payload_for_view`]:
/// inline `data-answer` attributes are
/// removed. `answerKey` is left in place because the reading view contract
/// leaves it in place; scoring never trusts the caller's copy.
pub fn load_listening_payload_for_view(
    conn: &Connection,
    asset_id: &str,
) -> DbResult<Value> {
    Ok(load_listening_asset_for_view(conn, asset_id)?.payload)
}

/// The same sanitized view payload, with the indexed asset used to load it.
pub fn load_listening_asset_for_view(
    conn: &Connection,
    asset_id: &str,
) -> DbResult<PracticeAssetV2Payload> {
    let mut loaded = load_listening_payload(conn, asset_id)?;
    strip_answer_attributes(&mut loaded.payload);
    // An online paper's cached payload carries the transcript; only the review hands it out.
    if loaded.asset.metadata.as_ref().is_some_and(|m| m["remoteProvider"] == "jiufen") {
        if let Some(payload) = loaded.payload.as_object_mut() {
            payload.remove("studyMaterial");
        }
    }
    Ok(loaded)
}

/// questionId (normalized) -> section, read from a payload value.
pub fn load_sections(payload: &Value) -> BTreeMap<String, u8> {
    question_kinds::load_sections(payload)
}

/// questionId (normalized) -> section for one indexed asset.
pub fn load_listening_sections(
    conn: &Connection,
    asset_id: &str,
) -> DbResult<BTreeMap<String, u8>> {
    let asset = load_listening_asset(conn, asset_id)?;
    sections_for_asset(conn, &asset)
}

pub(super) fn sections_for_asset(
    conn: &Connection,
    asset: &PracticeAssetV2,
) -> DbResult<BTreeMap<String, u8>> {
    if let Some(sections) = asset.metadata.as_ref().and_then(|m| m.get("remoteSections")) {
        return serde_json::from_value(sections.clone())
            .map_err(|error| DbError::Validation(error.to_string()));
    }
    Ok(load_sections(&load_listening_payload(conn, &asset.id)?.payload))
}

/// Resolve `meta.audio` inside the pack root to a playable file.
///
/// Only the asset row and the payload JSON are read; the audio bytes are never
/// touched, so the caller can drop the database lock and stream the file. The
/// pack-root containment and the size cap are enforced here. Returns the file
/// path and its MIME type.
pub fn resolve_listening_audio(
    conn: &Connection,
    asset_id: &str,
    pack_root: &Path,
) -> DbResult<(PathBuf, &'static str)> {
    let asset = load_listening_asset(conn, asset_id)?;
    let content_ref = asset.content_ref.as_deref().ok_or_else(|| {
        DbError::Validation(format!("listening asset has no content_ref: {asset_id}"))
    })?;
    let payload: Value = serde_json::from_str(&fs::read_to_string(content_ref)?)
        .map_err(|err| DbError::Validation(format!("listening asset json: {err}")))?;
    let audio = payload
        .pointer("/meta/audio")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            DbError::Validation(format!("listening asset has no meta.audio: {asset_id}"))
        })?;
    let resolved = resolve_pack_audio(pack_root, audio)?;
    let len = fs::metadata(&resolved)?.len();
    if len == 0 || len > MAX_AUDIO_BYTES {
        return Err(DbError::Validation(format!(
            "listening audio is empty or exceeds {MAX_AUDIO_BYTES} bytes: {audio}"
        )));
    }
    let mime = audio_mime(&resolved)?;
    Ok((resolved, mime))
}

pub(crate) fn load_listening_asset(conn: &Connection, asset_id: &str) -> DbResult<PracticeAssetV2> {
    let asset = conn
        .query_row(
            "SELECT id, activity, source_kind, source_key, title, category, difficulty,
                    frequency, content_ref, schema_version, fingerprint, pdf_only, metadata_json
             FROM practice_assets WHERE id = ?1",
            params![asset_id],
            practice_asset_from_row,
        )
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::Validation(format!("listening asset not found: {asset_id}"))
            }
            other => DbError::Sqlite(other),
        })?;
    if asset.activity != Activity::Listening {
        return Err(DbError::Validation(format!(
            "asset is not a {LISTENING_ACTIVITY} asset: {asset_id}"
        )));
    }
    Ok(asset)
}

fn audio_mime(path: &Path) -> DbResult<&'static str> {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
        .as_deref()
    {
        Some("mp3") => Ok("audio/mpeg"),
        Some("m4a") => Ok("audio/mp4"),
        Some("wav") => Ok("audio/wav"),
        other => Err(DbError::Validation(format!(
            "unsupported listening audio extension: {}",
            other.unwrap_or("<none>")
        ))),
    }
}
