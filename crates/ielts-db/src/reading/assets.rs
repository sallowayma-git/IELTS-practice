//! Reading asset index + fingerprint (Phase 6).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use ielts_domain::domain::{Activity, AssetSourceKind};
use ielts_domain::dto::{answer_value_is_given, PracticeAssetV2, PracticeAssetV2Payload};

use crate::sqlite::{DbError, DbResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexEntry {
    #[serde(default)]
    pub source_kind: String,
    pub id: String,
    pub title: String,
    pub category: Option<String>,
    pub difficulty: Option<String>,
    pub frequency: Option<String>,
    pub fingerprint: String,
    pub schema_version: u32,
    pub content_ref: Option<String>,
    /// Vue guards historically looked for payloadRef; keep both names.
    pub payload_ref: Option<String>,
    /// Always present so list filters (`activity === 'reading'`) work.
    pub activity: String,
    pub pdf_only: bool,
    /// Stable tag keys (single_choice, multi_choice, judgement, completion,
    /// heading_match, paragraph_match, matching), canonically ordered and
    /// deduplicated. Empty for a pdf-only or not-yet-classified asset.
    pub question_kinds: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
}

/// Bump when the seeder derives different index data from the same payload
/// (question kinds, `answerable`, metadata shape). Seeding skips a row whose
/// stored sha256 and derivation version match the manifest, so a bump is what
/// forces the next launch to re-derive every built-in row.
pub(crate) const INDEX_DERIVATION_VERSION: u32 = 2;

const MAX_PDF_BYTES: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingResourceManifest {
    pub schema_version: u32,
    pub pack_id: String,
    pub asset_count: usize,
    pub entries: Vec<ReadingResourceEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingResourceEntry {
    pub exam_id: String,
    pub file: String,
    pub title: String,
    pub category: Option<String>,
    pub difficulty: Option<String>,
    pub frequency: Option<String>,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingSeedReport {
    pub pack_id: String,
    pub declared: usize,
    pub imported: usize,
}

#[derive(Clone, Copy)]
pub enum ReadingPackImport {
    Live,
    Startup,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingPackBlocker {
    pub asset_id: String,
    pub title: String,
    pub mode: String,
    pub session_id: Option<String>,
    pub attempt_id: Option<String>,
}

struct ProtectedReadingAsset {
    fingerprint: String,
    blockers: Vec<ReadingPackBlocker>,
}

pub fn fingerprint_payload(payload: &Value) -> String {
    let bytes = serde_json::to_vec(payload).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    hex::encode(hasher.finalize())
}

/// Validate and register the immutable reading resource pack shipped with the app.
/// Payloads remain in the bundle; SQLite stores only the queryable index and absolute content ref.
pub fn seed_builtin_reading_pack(
    conn: &Connection,
    pack_dir: &Path,
) -> DbResult<ReadingSeedReport> {
    seed_builtin_reading_pack_for_ota(conn, pack_dir, ReadingPackImport::Startup)
}

pub fn seed_builtin_reading_pack_for_ota(
    conn: &Connection,
    pack_dir: &Path,
    import: ReadingPackImport,
) -> DbResult<ReadingSeedReport> {
    let manifest_path = pack_dir.join("manifest.json");
    let manifest_raw = fs::read_to_string(&manifest_path)?;
    let manifest: ReadingResourceManifest = serde_json::from_str(&manifest_raw)
        .map_err(|err| DbError::Validation(format!("reading resource manifest: {err}")))?;
    if manifest.schema_version != 1 {
        return Err(DbError::Validation(format!(
            "unsupported reading resource manifest schema: {}",
            manifest.schema_version
        )));
    }
    if manifest.asset_count != manifest.entries.len() {
        return Err(DbError::Validation(format!(
            "reading resource count mismatch: declared {}, found {}",
            manifest.asset_count,
            manifest.entries.len()
        )));
    }

    let tx = conn.unchecked_transaction()?;
    let mut protected = None;
    let mut retained = 0;
    let mut blockers = Vec::new();
    for entry in &manifest.entries {
        // A pack must never overwrite a paper the learner wrote.
        if entry.exam_id.starts_with(ielts_domain::authored::AUTHORED_ASSET_PREFIX) {
            return Err(DbError::Validation(format!(
                "reading resource uses a reserved id: {}",
                entry.exam_id
            )));
        }
        let relative = Path::new(&entry.file);
        // Manifest paths are always forward-slash relative. A rooted path like
        // "\Windows\x" has no drive prefix, so is_absolute() is false on
        // Windows and join would discard the pack dir: reject any backslash.
        if relative.is_absolute() || entry.file.contains("..") || entry.file.contains('\\') {
            return Err(DbError::Validation(format!(
                "invalid reading resource path: {}",
                entry.file
            )));
        }
        let payload_path = pack_dir.join(relative);
        // The manifest can be unchanged while one installed file has been
        // damaged or replaced. Reject the whole candidate before committing
        // its index so the startup fallback can re-activate the bundled pack.
        let raw = fs::read(&payload_path)?;
        let raw_hash = hex::encode(Sha256::digest(&raw));
        if raw_hash != entry.sha256 {
            return Err(DbError::Validation(format!(
                "reading resource checksum mismatch: {}",
                entry.exam_id
            )));
        }
        if reading_row_is_current(&tx, entry, &manifest.pack_id, &payload_path)? {
            continue;
        }
        let payload: Value = serde_json::from_slice(&raw).map_err(|err| {
            DbError::Validation(format!("reading resource {}: {err}", entry.exam_id))
        })?;
        let payload_id = payload
            .get("examId")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                DbError::Validation(format!("resource missing examId: {}", entry.file))
            })?;
        if payload_id != entry.exam_id {
            return Err(DbError::Validation(format!(
                "reading resource examId mismatch: manifest {}, payload {}",
                entry.exam_id, payload_id
            )));
        }
        let asset = PracticeAssetV2 {
            schema_version: PracticeAssetV2::SCHEMA_VERSION,
            id: entry.exam_id.clone(),
            activity: Activity::Reading,
            source_kind: AssetSourceKind::Builtin,
            source_key: Some(format!("{}:{}", manifest.pack_id, entry.exam_id)),
            title: entry.title.clone(),
            category: entry.category.clone(),
            difficulty: entry.difficulty.clone(),
            frequency: entry.frequency.clone(),
            content_ref: Some(payload_path.display().to_string()),
            fingerprint: fingerprint_payload(&payload),
            pdf_only: false,
            metadata: Some(json!({
                "resourcePack": &manifest.pack_id,
                "sha256": &entry.sha256,
                "derivation": INDEX_DERIVATION_VERSION,
                "answerable": reading_answerable(false, &payload),
            })),
        };
        // Skip the session scan entirely when the bundled pack is unchanged.
        if protected.is_none() {
            protected = Some(protected_reading_assets(&tx)?);
        }
        if let Some(previous) = protected
            .as_ref()
            .and_then(|assets| assets.get(&asset.id))
            .filter(|previous| previous.fingerprint != asset.fingerprint)
        {
            match import {
                ReadingPackImport::Live => {
                    blockers.extend_from_slice(&previous.blockers);
                    continue;
                }
                // A newer app can bundle a replacement pack. Keep the exact
                // question and answer key for resumable work when still readable.
                ReadingPackImport::Startup
                    if load_verified_reading_payload(&tx, &asset.id).is_ok() =>
                {
                    retained += 1;
                    continue;
                }
                ReadingPackImport::Startup => {}
            }
        }
        upsert_practice_asset(&tx, &asset)?;
        set_question_kinds(
            &tx,
            &asset.id,
            &crate::reading::question_kinds::classify_question_kinds(&payload),
        )?;
    }
    if !blockers.is_empty() {
        return Err(DbError::ReadingPackBlocked(blockers));
    }
    remember_installed_reading_files(&tx, &manifest)?;
    tx.commit()?;

    Ok(ReadingSeedReport {
        pack_id: manifest.pack_id,
        declared: manifest.asset_count,
        imported: manifest.entries.len() - retained,
    })
}

/// Only a successfully verified pack can replace this connection's index.
/// Restoring a foreign database may remove or unbind every practice_assets
/// row. The next restore must still be able to find the installed files.
fn remember_installed_reading_files(conn: &Connection, manifest: &ReadingResourceManifest) -> DbResult<()> {
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS installed_reading_files (
             id TEXT PRIMARY KEY, source_key TEXT, fingerprint TEXT, content_ref TEXT
         ) WITHOUT ROWID;
         DELETE FROM temp.installed_reading_files;"
    )?;
    let ids: Vec<_> = manifest.entries.iter().map(|entry| &entry.exam_id).collect();
    conn.execute(
        "INSERT INTO temp.installed_reading_files
         SELECT id, source_key, fingerprint, content_ref FROM practice_assets
         WHERE activity='reading' AND source_kind='builtin' AND pdf_only=0 AND content_ref IS NOT NULL
           AND id IN (SELECT value FROM json_each(?1))",
        [serde_json::to_string(&ids)?],
    )?;
    Ok(())
}

/// After checking the file checksum, skip JSON parsing and index writes when
/// the derivation, metadata and absolute install path are unchanged.
fn reading_row_is_current(
    conn: &Connection,
    entry: &ReadingResourceEntry,
    pack_id: &str,
    payload_path: &Path,
) -> DbResult<bool> {
    let mut statement = conn.prepare_cached(
        "SELECT EXISTS (
             SELECT 1 FROM practice_assets
             WHERE id = ?1 AND activity = 'reading' AND content_ref = ?2
               AND source_key = ?3 AND title = ?4
               AND category IS ?5 AND difficulty IS ?6 AND frequency IS ?7
               AND json_extract(metadata_json, '$.sha256') = ?8
               AND json_extract(metadata_json, '$.derivation') = ?9
         )",
    )?;
    let current = statement.query_row(
        params![
            entry.exam_id,
            payload_path.display().to_string(),
            format!("{pack_id}:{}", entry.exam_id),
            entry.title,
            entry.category,
            entry.difficulty,
            entry.frequency,
            entry.sha256,
            INDEX_DERIVATION_VERSION,
        ],
        |row| row.get(0),
    )?;
    Ok(current)
}

/// Keep resumable bundled questions readable after the native installer replaces
/// its resource directory. Existing downloaded and imported files stay in place.
pub fn preserve_bundled_reading_sessions(
    conn: &Connection,
    bundle: &Path,
    retained: &Path,
) -> DbResult<()> {
    let tx = conn.unchecked_transaction()?;
    for id in protected_reading_assets(&tx)?.keys() {
        let asset = get_practice_asset(&tx, id)?;
        if !asset
            .content_ref
            .as_deref()
            .is_some_and(|path| Path::new(path).starts_with(bundle))
        {
            continue;
        }
        let payload = load_verified_reading_payload(&tx, id)?.payload;
        fs::create_dir_all(retained)?;
        // One stable filename per question bounds storage across app releases.
        // Publish the complete verified payload before switching its SQLite ref.
        let filename = format!("{}.json", hex::encode(Sha256::digest(id.as_bytes())));
        let path = retained.join(filename);
        let mut file = tempfile::NamedTempFile::new_in(retained)?;
        serde_json::to_writer(file.as_file_mut(), &payload)
            .map_err(|err| DbError::Message(err.to_string()))?;
        file.as_file().sync_all()?;
        file.persist(&path).map_err(|err| err.error)?;
        tx.execute(
            "UPDATE practice_assets SET content_ref = ?1 WHERE id = ?2",
            params![path.to_string_lossy(), id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

fn protected_reading_assets(conn: &Connection) -> DbResult<HashMap<String, ProtectedReadingAsset>> {
    let mut stmt = conn.prepare(
        "SELECT pa.id, pa.fingerprint, pa.title, 'single', NULL, a.id, answer.answer_json, answer.marked
         FROM practice_assets pa
         JOIN attempts a ON a.asset_id = pa.id
         JOIN attempt_answers answer ON answer.attempt_id = a.id
         WHERE pa.activity = 'reading' AND a.activity = 'reading' AND a.mode = 'single'
           AND a.suite_id IS NULL AND lower(a.status) IN ('draft', 'active')
           AND (a.submitted_asset_fingerprint IS NULL OR a.submitted_asset_fingerprint = pa.fingerprint)
         UNION ALL
         SELECT pa.id, pa.fingerprint, pa.title, 'suite', suite.id, NULL, NULL, 0
         FROM practice_assets pa
         JOIN reading_suite_items item ON item.asset_id = pa.id
         JOIN reading_suites suite ON suite.id = item.suite_id
         LEFT JOIN attempts draft ON draft.id = item.attempt_id
         WHERE pa.activity = 'reading' AND suite.status = 'active' AND item.status <> 'submitted'
           AND COALESCE(item.fingerprint,
                        draft.submitted_asset_fingerprint, pa.fingerprint) = pa.fingerprint
         ORDER BY 1, 4, 5, 6",
    )?;
    let mut protected = HashMap::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let mode: String = row.get(3)?;
        if mode == "single" && !row.get::<_, bool>(7)? {
            let value = row
                .get::<_, Option<String>>(6)?
                .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
            if !value.as_ref().is_some_and(answer_value_is_given) {
                continue;
            }
        }
        add_reading_pack_blocker(
            &mut protected,
            row.get(1)?,
            ReadingPackBlocker {
                asset_id: row.get(0)?,
                title: row.get(2)?,
                mode,
                session_id: row.get(4)?,
                attempt_id: row.get(5)?,
            },
        );
    }
    for session in crate::modes::endless::list_endless_with_saved_answers(conn, true)? {
        let asset = get_practice_asset(conn, &session.current_asset_id)?;
        add_reading_pack_blocker(
            &mut protected,
            asset.fingerprint,
            ReadingPackBlocker {
                asset_id: asset.id,
                title: asset.title,
                mode: "endless".into(),
                session_id: Some(session.id),
                attempt_id: None,
            },
        );
    }
    Ok(protected)
}

fn add_reading_pack_blocker(
    protected: &mut HashMap<String, ProtectedReadingAsset>,
    fingerprint: String,
    blocker: ReadingPackBlocker,
) {
    let asset = protected
        .entry(blocker.asset_id.clone())
        .or_insert_with(|| ProtectedReadingAsset {
            fingerprint,
            blockers: Vec::new(),
        });
    if !asset.blockers.contains(&blocker) {
        asset.blockers.push(blocker);
    }
}

/// Canonical SQL name of an activity. `practice_assets.activity` is the one
/// authority for what an asset is; never infer it from the caller's module.
pub(crate) fn activity_name(activity: Activity) -> &'static str {
    match activity {
        Activity::Reading => "reading",
        Activity::Writing => "writing",
        Activity::Listening => "listening",
        Activity::Vocabulary => "vocabulary",
    }
}

pub fn upsert_practice_asset(conn: &Connection, asset: &PracticeAssetV2) -> DbResult<()> {
    let now = chrono::Utc::now().to_rfc3339();
    let meta = asset.metadata.as_ref().map(|v| v.to_string());
    // The existing revision column follows a reading attempt from draft to
    // submission. Old clients left it empty, so capture the previous index
    // fingerprint before changing the resource behind an open attempt.
    if asset.activity == Activity::Reading {
        conn.execute(
            "UPDATE attempts SET submitted_asset_fingerprint = (
                 SELECT fingerprint FROM practice_assets WHERE id = ?1
             ) WHERE asset_id = ?1 AND activity = 'reading'
                 AND lower(status) IN ('draft', 'active') AND submitted_asset_fingerprint IS NULL
                 AND EXISTS (SELECT 1 FROM practice_assets WHERE id = ?1 AND fingerprint <> ?2)",
            params![asset.id, asset.fingerprint],
        )?;
    }
    conn.execute(
        "INSERT INTO practice_assets (
            id, activity, source_kind, source_key, title, category, difficulty, frequency,
            content_ref, schema_version, fingerprint, pdf_only, metadata_json, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)
         ON CONFLICT(id) DO UPDATE SET
            source_key = CASE WHEN practice_assets.activity='reading' AND excluded.activity='reading'
                                AND practice_assets.source_kind='builtin' AND excluded.source_kind='builtin'
                              THEN excluded.source_key ELSE practice_assets.source_key END,
            title = excluded.title,
            category = excluded.category,
            difficulty = excluded.difficulty,
            frequency = excluded.frequency,
            content_ref = excluded.content_ref,
            schema_version = excluded.schema_version,
            fingerprint = excluded.fingerprint,
            pdf_only = excluded.pdf_only,
            metadata_json = excluded.metadata_json,
            updated_at = excluded.updated_at",
        params![
            asset.id,
            activity_name(asset.activity),
            match asset.source_kind {
                AssetSourceKind::Builtin => "builtin",
                AssetSourceKind::Imported => "imported",
                AssetSourceKind::Freeform => "freeform",
            },
            asset.source_key,
            asset.title,
            asset.category,
            asset.difficulty,
            asset.frequency,
            asset.content_ref,
            asset.schema_version as i64,
            asset.fingerprint,
            if asset.pdf_only { 1 } else { 0 },
            meta,
            now,
        ],
    )?;
    Ok(())
}

pub fn list_assets(
    conn: &Connection,
    activity: Option<Activity>,
) -> DbResult<Vec<AssetIndexEntry>> {
    let mut sql = String::from(
        "SELECT id, title, category, difficulty, frequency, fingerprint, schema_version, content_ref, pdf_only, question_kinds_json, activity, json_extract(metadata_json, '$.parts'), source_kind
         FROM practice_assets WHERE id NOT LIKE 'jiufen-native-%' AND (activity = 'writing' OR id NOT LIKE 'user-%')",
    );
    if activity.is_some() {
        sql.push_str(" AND activity = ?1");
    }
    sql.push_str(" ORDER BY category, title");
    let mut stmt = conn.prepare(&sql)?;
    let map_row = |row: &rusqlite::Row<'_>| {
        let content_ref: Option<String> = row.get(7)?;
        let question_kinds_json: Option<String> = row.get(9)?;
        Ok(AssetIndexEntry {
            source_kind: row.get(12)?,
            id: row.get(0)?,
            title: row.get(1)?,
            category: row.get(2)?,
            difficulty: row.get(3)?,
            frequency: row.get(4)?,
            fingerprint: row.get(5)?,
            schema_version: row.get::<_, i64>(6)? as u32,
            content_ref: content_ref.clone(),
            payload_ref: content_ref,
            activity: row.get(10)?,
            parts: row
                .get::<_, Option<String>>(11)?
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default(),
            pdf_only: row.get::<_, i64>(8)? != 0,
            question_kinds: parse_question_kinds(question_kinds_json.as_deref()),
        })
    };
    let rows = if let Some(act) = activity {
        stmt.query_map(params![activity_name(act)], map_row)?
    } else {
        stmt.query_map([], map_row)?
    };
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Return a verified PDF-only resource as a data URL for the packaged Tauri
/// webview. Vue receives no filesystem path and cannot ask for arbitrary files.
pub fn load_pdf_data_url(conn: &Connection, asset_id: &str) -> DbResult<String> {
    let (activity, pdf_only, content_ref): (String, i64, Option<String>) = conn
        .query_row(
            "SELECT activity, pdf_only, content_ref FROM practice_assets WHERE id = ?1",
            params![asset_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => {
                DbError::Validation(format!("reading asset not found: {asset_id}"))
            }
            other => DbError::Sqlite(other),
        })?;
    if activity != "reading" || pdf_only == 0 {
        return Err(DbError::Validation(format!(
            "asset is not a PDF-only reading resource: {asset_id}"
        )));
    }
    let path = content_ref.ok_or_else(|| {
        DbError::Validation(format!("PDF reading asset has no content_ref: {asset_id}"))
    })?;
    let bytes = fs::read(path)?;
    if bytes.is_empty() || bytes.len() > MAX_PDF_BYTES || !bytes.starts_with(b"%PDF-") {
        return Err(DbError::Validation(format!(
            "PDF reading asset is invalid or exceeds {MAX_PDF_BYTES} bytes: {asset_id}"
        )));
    }
    Ok(format!(
        "data:application/pdf;base64,{}",
        STANDARD.encode(bytes)
    ))
}

pub fn get_practice_asset(conn: &Connection, asset_id: &str) -> DbResult<PracticeAssetV2> {
    conn.query_row(
        "SELECT id, activity, source_kind, source_key, title, category, difficulty,
                    frequency, content_ref, schema_version, fingerprint, pdf_only, metadata_json
             FROM practice_assets WHERE id = ?1",
        params![asset_id],
        practice_asset_from_row,
    )
    .map_err(|err| match err {
        rusqlite::Error::QueryReturnedNoRows => {
            DbError::Validation(format!("asset not found: {asset_id}"))
        }
        other => DbError::Sqlite(other),
    })
}

/// Load the complete JSON payload for one asset whose activity is `expected`.
///
/// The reading view and scorer verify the same parsed file before using it.
/// Autosaves use the indexed revision without opening the file. Remote
/// providers own their revisions and can refresh transient presentation data.
pub fn load_practice_asset_payload_for_activity(
    conn: &Connection,
    asset_id: &str,
    expected: Activity,
) -> DbResult<PracticeAssetV2Payload> {
    let activity = activity_name(expected);
    let asset = get_practice_asset(conn, asset_id)?;

    if asset.activity != expected {
        return Err(DbError::Validation(format!(
            "asset is not a {activity} asset: {asset_id}"
        )));
    }
    if asset
        .metadata
        .as_ref()
        .is_some_and(|m| m["remoteProvider"] == "jiufen")
    {
        let payload = crate::transient_assets::get(conn, asset_id)?;
        if payload["examId"] != asset_id {
            return Err(DbError::Validation("remote asset identity mismatch".into()));
        }
        return Ok(PracticeAssetV2Payload { asset, payload });
    }
    let content_ref = asset.content_ref.as_deref().ok_or_else(|| {
        DbError::Validation(format!("{activity} asset has no content_ref: {asset_id}"))
    })?;
    let payload = read_asset_file(content_ref)?;

    let loaded = PracticeAssetV2Payload { asset, payload };
    if expected == Activity::Reading {
        verify_reading_fingerprint(&loaded)?;
    }
    Ok(loaded)
}

fn read_asset_file(path: &str) -> DbResult<Value> {
    let raw = fs::read_to_string(path)?;
    serde_json::from_str(&raw).map_err(|err| DbError::Validation(format!("asset json: {err}")))
}

fn verify_reading_fingerprint(loaded: &PracticeAssetV2Payload) -> DbResult<()> {
    if fingerprint_payload(&loaded.payload) != loaded.asset.fingerprint {
        return Err(DbError::Validation(format!(
            "reading asset fingerprint mismatch: {}",
            loaded.asset.id
        )));
    }
    Ok(())
}

/// Load the complete JSON payload for one reading asset.
pub fn load_practice_asset_payload(
    conn: &Connection,
    asset_id: &str,
) -> DbResult<PracticeAssetV2Payload> {
    load_practice_asset_payload_for_activity(conn, asset_id, Activity::Reading)
}

/// Explicit verification also covers a transient provider with no local file.
pub fn load_verified_reading_payload(
    conn: &Connection,
    asset_id: &str,
) -> DbResult<PracticeAssetV2Payload> {
    let loaded = load_practice_asset_payload(conn, asset_id)?;
    if loaded.asset.content_ref.is_none() {
        verify_reading_fingerprint(&loaded)?;
    }
    Ok(loaded)
}

/// Settings uses the writer that seeded the pack. A fresh recovery or
/// maintenance connection may only have the destination's existing rows.
pub(crate) struct InstalledReadingFiles<'a>(rusqlite::Statement<'a>);

impl<'a> InstalledReadingFiles<'a> {
    pub(crate) fn open(conn: &'a Connection) -> DbResult<Self> {
        let seeded: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM temp.sqlite_schema WHERE name='installed_reading_files')",
            [], |row| row.get(0),
        )?;
        let sql = if seeded {
            "SELECT content_ref FROM temp.installed_reading_files
             WHERE id=?1 AND source_key=?2 AND fingerprint=?3"
        } else {
            "SELECT content_ref FROM practice_assets WHERE id=?1 AND source_key=?2 AND fingerprint=?3
             AND activity='reading' AND source_kind='builtin' AND pdf_only=0 AND content_ref IS NOT NULL"
        };
        Ok(Self(conn.prepare(sql)?))
    }

    pub(crate) fn verified_path(&mut self, id: &str, source_key: &str, fingerprint: &str) -> DbResult<Option<String>> {
        if source_key.is_empty() {
            return Ok(None);
        }
        let path: Option<String> = self.0.query_row(params![id, source_key, fingerprint], |r| r.get(0)).optional()?;
        let Some(path) = path else { return Ok(None) };
        let Ok(payload) = read_asset_file(&path) else { return Ok(None) };
        Ok((payload["examId"].as_str() == Some(id) && fingerprint_payload(&payload) == fingerprint).then_some(path))
    }
}

/// Load a reading payload for display in the practice webview.
///
/// Verify the original payload before removing inline `data-answer` attributes
/// so answers never sit in the practice DOM. Scoring loads the unmodified
/// payload again and checks the revision supplied by the practice page.
pub fn load_practice_asset_payload_for_view(
    conn: &Connection,
    asset_id: &str,
) -> DbResult<PracticeAssetV2Payload> {
    let mut loaded = load_practice_asset_payload(conn, asset_id)?;
    strip_answer_attributes(&mut loaded.payload);
    if loaded.payload["idictation"]["subject"] == "reading" {
        loaded.payload["answerKey"] = serde_json::json!({});
    }
    Ok(loaded)
}

/// Remove `data-answer` HTML attributes from every string in a payload (the
/// `answerKey` map itself is left alone). Other `data-answer-*` attributes are
/// UI hooks, not answers, and are kept.
pub fn strip_answer_attributes(value: &mut Value) {
    match value {
        Value::String(text) => {
            if let Some(stripped) = strip_data_answer_attrs(text) {
                *text = stripped;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip_answer_attributes),
        Value::Object(map) => map
            .iter_mut()
            .filter(|(key, _)| key.as_str() != "answerKey")
            .for_each(|(_, item)| strip_answer_attributes(item)),
        _ => {}
    }
}

/// Returns `None` when the text has no `data-answer` attribute inside a tag.
fn strip_data_answer_attrs(html: &str) -> Option<String> {
    let bytes = html.as_bytes();
    let mut out = String::new();
    let mut copied = 0;
    let mut i = 0;
    while let Some(offset) = find_ascii_ci(&bytes[i..], DATA_ANSWER) {
        let at = i + offset;
        i = at + 1;
        if !is_data_answer_attr(bytes, at) {
            continue;
        }
        let end = attribute_end(bytes, at + DATA_ANSWER.len());
        let mut start = at;
        while start > copied && bytes[start - 1].is_ascii_whitespace() {
            start -= 1;
        }
        out.push_str(&html[copied..start]);
        copied = end;
        i = end;
    }
    if copied == 0 {
        return None;
    }
    out.push_str(&html[copied..]);
    Some(out)
}

const DATA_ANSWER: &[u8] = b"data-answer";

fn find_ascii_ci(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
}

/// An attribute name (not `data-answer-value` etc.) inside an open tag.
fn is_data_answer_attr(bytes: &[u8], at: usize) -> bool {
    let name_char = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':');
    let open = bytes[..at].iter().rposition(|b| *b == b'<');
    let close = bytes[..at].iter().rposition(|b| *b == b'>');
    at > 0
        && bytes[at - 1].is_ascii_whitespace()
        && !bytes.get(at + DATA_ANSWER.len()).is_some_and(name_char)
        && open.is_some_and(|open| close.is_none_or(|close| open > close))
}

/// End of the attribute whose name ends at `after`: `="v"`, `='v'`, `=v` or
/// a bare boolean attribute.
fn attribute_end(bytes: &[u8], after: usize) -> usize {
    let skip_ws = |mut at: usize| {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        at
    };
    let eq = skip_ws(after);
    if bytes.get(eq) != Some(&b'=') {
        return after;
    }
    let value = skip_ws(eq + 1);
    match bytes.get(value) {
        Some(&quote) if quote == b'"' || quote == b'\'' => bytes[value + 1..]
            .iter()
            .position(|b| *b == quote)
            .map_or(bytes.len(), |offset| value + offset + 2),
        _ => {
            let mut end = value;
            while bytes
                .get(end)
                .is_some_and(|b| !b.is_ascii_whitespace() && *b != b'>')
            {
                end += 1;
            }
            end
        }
    }
}

/// Map one `practice_assets` row. Every known activity round-trips; an unknown
/// string is an error, never a silent fallback to Reading.
pub(crate) fn practice_asset_from_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<PracticeAssetV2> {
    let activity = match row.get::<_, String>(1)?.as_str() {
        "reading" => Activity::Reading,
        "writing" => Activity::Writing,
        "listening" => Activity::Listening,
        "vocabulary" => Activity::Vocabulary,
        value => return Err(invalid_column_value(1, value, "activity")),
    };
    let source_kind = match row.get::<_, String>(2)?.as_str() {
        "builtin" => AssetSourceKind::Builtin,
        "imported" => AssetSourceKind::Imported,
        "freeform" => AssetSourceKind::Freeform,
        value => return Err(invalid_column_value(2, value, "source_kind")),
    };
    let metadata_json: Option<String> = row.get(12)?;
    let metadata = metadata_json
        .map(|raw| {
            serde_json::from_str(&raw).map_err(|err| {
                rusqlite::Error::FromSqlConversionFailure(
                    12,
                    rusqlite::types::Type::Text,
                    Box::new(err),
                )
            })
        })
        .transpose()?;

    Ok(PracticeAssetV2 {
        schema_version: row.get::<_, i64>(9)? as u32,
        id: row.get(0)?,
        activity,
        source_kind,
        source_key: row.get(3)?,
        title: row.get(4)?,
        category: row.get(5)?,
        difficulty: row.get(6)?,
        frequency: row.get(7)?,
        content_ref: row.get(8)?,
        fingerprint: row.get(10)?,
        pdf_only: row.get::<_, i64>(11)? != 0,
        metadata,
    })
}

fn invalid_column_value(index: usize, value: &str, field: &str) -> rusqlite::Error {
    crate::sqlite::invalid_column_value(index, value, field)
}

/// Load a reading payload JSON file and register it as a practice asset.
pub fn import_asset_payload_file(conn: &Connection, path: &Path) -> DbResult<PracticeAssetV2> {
    let raw = fs::read_to_string(path)?;
    let payload: Value =
        serde_json::from_str(&raw).map_err(|e| DbError::Validation(format!("asset json: {e}")))?;
    import_asset_payload(conn, &payload, Some(path.display().to_string()))
}

pub fn import_asset_payload(
    conn: &Connection,
    payload: &Value,
    content_ref: Option<String>,
) -> DbResult<PracticeAssetV2> {
    let exam_id = payload
        .get("examId")
        .or_else(|| payload.get("id"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| DbError::Validation("asset missing examId".into()))?
        .to_string();
    let title = payload
        .pointer("/meta/title")
        .or_else(|| payload.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or(&exam_id)
        .to_string();
    let category = payload
        .pointer("/meta/category")
        .or_else(|| payload.get("category"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let frequency = payload
        .pointer("/meta/frequency")
        .or_else(|| payload.get("frequency"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let fp = fingerprint_payload(payload);
    let asset = PracticeAssetV2 {
        schema_version: PracticeAssetV2::SCHEMA_VERSION,
        id: exam_id.clone(),
        activity: Activity::Reading,
        source_kind: AssetSourceKind::Imported,
        source_key: Some(exam_id.clone()),
        title,
        category,
        difficulty: None,
        frequency,
        content_ref,
        fingerprint: fp,
        pdf_only: false,
        metadata: Some(json_meta(payload)),
    };
    upsert_practice_asset(conn, &asset)?;
    set_question_kinds(
        conn,
        &asset.id,
        &crate::reading::question_kinds::classify_question_kinds(payload),
    )?;
    Ok(asset)
}

/// Store the classified tag keys for one asset. Called right after every
/// insert/update of `practice_assets` so the column never drifts from the
/// payload it was computed from.
pub(crate) fn set_question_kinds(
    conn: &Connection,
    asset_id: &str,
    kinds: &[String],
) -> DbResult<()> {
    let encoded = serde_json::to_string(kinds).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "UPDATE practice_assets SET question_kinds_json = ?1 WHERE id = ?2",
        params![encoded, asset_id],
    )?;
    Ok(())
}

fn parse_question_kinds(raw: Option<&str>) -> Vec<String> {
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
        .unwrap_or_default()
}

fn json_meta(payload: &Value) -> Value {
    let mut metadata = json!({
        "questionCount": payload.get("questionCount").cloned().unwrap_or(Value::Null),
        "hasAnswerKey": payload.get("answerKey").is_some(),
        "answerable": reading_answerable(false, payload),
    });
    let is_idictation = payload["examId"].as_str().is_some_and(|id| id.starts_with("idictation-reading-"));
    if let Some(test_id) = payload.pointer("/idictation/testId").and_then(Value::as_str).filter(|_| is_idictation) {
        metadata["idictationTestId"] = json!(test_id);
    }
    metadata
}

/// "Payload is scorable": non-PDF with an answer key. Written into
/// `metadata_json.answerable` at index time. Pool eligibility (idictation
/// papers are excluded) is the pool consumer's policy, not part of this flag.
pub(crate) fn reading_answerable(pdf_only: bool, payload: &Value) -> bool {
    !pdf_only && !load_answer_key(payload).is_empty()
}

use serde_json::json;

#[cfg(test)]
mod resource_pack_tests {
    use super::*;
    use crate::{migrate, open_connection, DbOpenOptions};

    #[test]
    fn seed_is_validated_and_idempotent() {
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("reading");
        fs::create_dir_all(pack.join("payloads")).unwrap();
        let payload = json!({
            "examId": "p1-test-1",
            "meta": { "title": "Test passage", "category": "P1", "frequency": "low" },
            "answerKey": { "q1": "A" }
        });
        let raw = format!("{}\n", serde_json::to_string_pretty(&payload).unwrap());
        fs::write(pack.join("payloads/p1-test-1.json"), &raw).unwrap();
        let checksum = hex::encode(Sha256::digest(raw.as_bytes()));
        let manifest = json!({
            "schemaVersion": 1,
            "packId": "test-pack",
            "assetCount": 1,
            "entries": [{
                "examId": "p1-test-1",
                "file": "payloads/p1-test-1.json",
                "title": "Test passage",
                "category": "P1",
                "difficulty": null,
                "frequency": "low",
                "sha256": checksum
            }]
        });
        fs::write(
            pack.join("manifest.json"),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();

        let mut conn =
            open_connection(&DbOpenOptions::create(temp.path().join("test.db"))).unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(seed_builtin_reading_pack(&conn, &pack).unwrap().imported, 1);
        assert_eq!(seed_builtin_reading_pack(&conn, &pack).unwrap().imported, 1);
        assert_eq!(
            list_assets(&conn, Some(Activity::Reading)).unwrap().len(),
            1
        );
        assert_eq!(
            load_practice_asset_payload(&conn, "p1-test-1")
                .unwrap()
                .payload["answerKey"]["q1"],
            "A"
        );
        // Same path, same metadata, same size, valid JSON and a new answer.
        let replaced = raw.replace(r#""A""#, r#""B""#);
        fs::write(pack.join("payloads/p1-test-1.json"), replaced).unwrap();
        let error = seed_builtin_reading_pack(&conn, &pack).unwrap_err();
        assert!(error.to_string().contains("checksum mismatch"));
        fs::write(pack.join("payloads/p1-test-1.json"), raw).unwrap();
        assert_eq!(load_practice_asset_payload(&conn, "p1-test-1").unwrap().payload, payload);
    }

    #[test]
    fn seed_rejects_backslash_paths_that_escape_the_pack_dir() {
        // "\Windows\x" has a root but no drive prefix, so is_absolute() is
        // false on Windows and join would discard the pack dir entirely.
        let temp = tempfile::tempdir().unwrap();
        let pack = temp.path().join("reading");
        fs::create_dir_all(&pack).unwrap();
        let manifest = json!({
            "schemaVersion": 1,
            "packId": "test-pack",
            "assetCount": 1,
            "entries": [{
                "examId": "evil-1",
                "file": "\\Windows\\evil.json",
                "title": "Escape",
                "category": null,
                "difficulty": null,
                "frequency": null,
                "sha256": "0".repeat(64)
            }]
        });
        fs::write(
            pack.join("manifest.json"),
            serde_json::to_string_pretty(&manifest).unwrap(),
        )
        .unwrap();

        let mut conn =
            open_connection(&DbOpenOptions::create(temp.path().join("test.db"))).unwrap();
        migrate(&mut conn).unwrap();
        let err = seed_builtin_reading_pack(&conn, &pack).unwrap_err();
        assert!(
            matches!(&err, DbError::Validation(msg) if msg.contains("invalid reading resource path")),
            "{err}"
        );
        assert_eq!(
            list_assets(&conn, Some(Activity::Reading)).unwrap().len(),
            0
        );
    }

    #[test]
    fn data_answer_attributes_are_stripped_but_ui_hooks_and_text_stay() {
        let strip = |html: &str| strip_data_answer_attrs(html).unwrap_or_else(|| html.into());
        assert_eq!(
            strip(
                r#"7 <input name="q7" class="blank" data-answer="waterproof cloth" id="q7-anchor"> was"#
            ),
            r#"7 <input name="q7" class="blank" id="q7-anchor"> was"#
        );
        assert_eq!(
            strip("<input DATA-ANSWER = 'a b' name=q1><input data-answer=x/y>"),
            "<input name=q1><input>"
        );
        assert_eq!(strip("<input data-answer name=q1>"), "<input name=q1>");
        let kept = r#"<span data-answer-value="A" data-answer-question-id="q1">the data-answer is prose</span>"#;
        assert_eq!(strip_data_answer_attrs(kept), None);

        let mut payload = json!({
            "passage": {"blocks": [{"html": "<p>x</p>"}]},
            "questionGroups": [{"bodyHtml": "<input name=\"q1\" data-answer=\"1906\">"}],
            "answerKey": {"q1": "1906"}
        });
        strip_answer_attributes(&mut payload);
        assert_eq!(
            payload["questionGroups"][0]["bodyHtml"],
            "<input name=\"q1\">"
        );
        assert_eq!(payload["answerKey"]["q1"], "1906");
    }
}

pub fn load_answer_key(payload: &Value) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    if let Some(obj) = payload.get("answerKey").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            map.insert(normalize_qid(k), v.clone());
        }
    }
    map
}

pub fn load_controls(payload: &Value) -> serde_json::Map<String, Value> {
    let mut map = serde_json::Map::new();
    if let Some(obj) = payload.get("interactionModel").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(control) = v.get("control") {
                map.insert(normalize_qid(k), control.clone());
            }
        }
    }
    // ReadingExamSourceV1 declares controls on its question groups. Arrays in
    // other kinds remain alternative answers, not multi-select mark ranges.
    if let Some(groups) = payload.get("questionGroups").and_then(Value::as_array) {
        for group in groups {
            if group.get("kind").and_then(Value::as_str) != Some("multi_choice") {
                continue;
            }
            if let Some(ids) = group.get("questionIds").and_then(Value::as_array) {
                for id in ids.iter().filter_map(Value::as_str) {
                    map.entry(normalize_qid(id))
                        .or_insert_with(|| Value::String("checkbox".into()));
                }
            }
        }
    }
    map
}

pub fn load_kinds(payload: &Value) -> serde_json::Map<String, Value> {
    let mut map = HashMap::new();
    if let Some(groups) = payload.get("questionGroups").and_then(|v| v.as_array()) {
        for g in groups {
            let kind = group_kind(g);
            if let Some(ids) = g.get("questionIds").and_then(|v| v.as_array()) {
                for id in ids {
                    if let Some(s) = id.as_str() {
                        map.insert(normalize_qid(s), kind.clone());
                    }
                }
            }
        }
    }
    map.into_iter()
        .map(|(k, v)| (k, Value::String(v)))
        .collect()
}

/// The question kind a group is scored and learned under. Payloads type every
/// matching task as the generic `matching`; its instructions say which one it
/// is, so the sub-type is resolved here, once, where questions are indexed.
/// A matching group whose instructions are not recognised stays `matching`.
pub(super) fn group_kind(group: &Value) -> String {
    let kind = group
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    if kind != "matching" {
        return kind.to_string();
    }
    let html = group.get("bodyHtml").and_then(|v| v.as_str()).unwrap_or("");
    matching_subtype(&instruction_text(html)).to_string()
}

fn matching_subtype(text: &str) -> &'static str {
    const RULES: [(&[&str], &str); 6] = [
        (
            &["list of headings", "correct heading"],
            "matching_headings",
        ),
        (
            &["paragraph contains", "section contains"],
            "matching_information",
        ),
        (
            &["correct ending", "sentence ending"],
            "matching_sentence_endings",
        ),
        // A word bank for a summary is summary completion, not matching.
        (&["complete the summary"], "summary_completion"),
        (&["classify the following"], "classification"),
        // People, places, dates, researchers, categories: "matching features".
        (&["match each"], "matching_features"),
    ];
    RULES
        .iter()
        .find(|(needles, _)| needles.iter().any(|needle| text.contains(needle)))
        .map_or("matching", |(_, kind)| kind)
}

/// Lower-cased text of an HTML fragment with tags removed and spaces collapsed.
fn instruction_text(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    text.replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn normalize_qid(s: &str) -> String {
    crate::reading::scoring::normalize_question_id(s)
}

#[cfg(test)]
mod kind_tests {
    use super::*;

    fn kind_of(kind: &str, html: &str) -> String {
        let payload =
            json!({"questionGroups": [{"kind": kind, "questionIds": ["q1"], "bodyHtml": html}]});
        load_kinds(&payload)["q1"].as_str().unwrap().to_string()
    }

    #[test]
    fn generic_matching_groups_resolve_to_their_sub_type() {
        let cases = [
            ("<p>Choose the correct heading for each paragraph from the <b>list of headings</b> below.</p>", "matching_headings"),
            ("<p>Which paragraph contains the following information?</p>", "matching_information"),
            ("<p>Look at the following statements and the list of researchers below. Match each statement with the correct researcher, A&nbsp;-&nbsp;E.</p>", "matching_features"),
            ("<p>Complete each sentence with the correct ending, A-G, below.</p>", "matching_sentence_endings"),
            ("<p>Complete the summary using the list of words, A-K, below.</p>", "summary_completion"),
            ("<p>Classify the following statements as referring to</p>", "classification"),
            ("<h4>Questions 1-4</h4>", "matching"),
            ("", "matching"),
        ];
        for (html, expected) in cases {
            assert_eq!(kind_of("matching", html), expected, "{html}");
        }
        // Only the generic kind is reinterpreted; explicit kinds pass through.
        assert_eq!(
            kind_of("true_false_not_given", "<p>list of headings</p>"),
            "true_false_not_given"
        );
    }
}
