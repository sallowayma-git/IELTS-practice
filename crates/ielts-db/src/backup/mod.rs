//! Versioned, lossless backup / restore for the canonical SQLite store.
//! Ordinary backups contain opaque keychain references, never secret bytes.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{params, params_from_iter, Connection, Transaction};
use sha2::{Digest, Sha256};

use ielts_domain::dto::{
    BackupManifest, BackupPackage, BackupSqlValue, BackupTable, DataClassCounts,
    ImportBackupReport, RestoreDelta,
};

use crate::memory::redaction;
use crate::migrate::{
    canonical_tables, carry_rows_from, current_version, is_supported_version, latest_version,
    oldest_supported_version, STORAGE_TABLES,
};
use crate::safety::{check_integrity, with_delete_gate};
use crate::settings::{list_secret_refs, list_settings, NS_AI, NS_AI_SUB, NS_SECRET_REFS};
use crate::sqlite::{open_connection, DbError, DbOpenOptions, DbResult};

/// The format of a package taken from a database of the final structure: schema
/// 11 or newer with chart files and receipt pools. Later schemas only add
/// tables, which the database version already selects. Format 29 is every older
/// package (schemas 9, 10 and development builds of 11); it has neither and no
/// attachments. Attempts are carried once, in `database`; the top-level
/// `attempts` array is always empty. A package of any other format is
/// rejected. Older rows are carried forward during the restore.
pub const BACKUP_SCHEMA_VERSION: u32 = 30;
const LEGACY_FORMAT: u32 = 29;
/// The first schema a package of the current format can carry.
const STORAGE_SCHEMA: i64 = 11;
/// Settings namespace that describes this machine (e.g. the snapshot mirror
/// folder). It is neither exported nor restored: a backup from another PC must
/// not point this one at a folder it cannot reach, and a restore must not
/// erase this machine's own choice.
const LOCAL_ONLY_NAMESPACE: &str = "backup";
/// Tables of a latest-schema database that the logical backup deliberately does
/// not carry, with the reason. Every table must be in `CANONICAL_TABLES` or here;
/// `every_table_is_classified_for_backup` enforces it.
#[cfg(test)]
const BACKUP_EXCLUDED_TABLES: &[(&str, &str)] = &[
    ("sync_layout", "schema-owned marker of the sync table layout"),
    ("sync_binding", "local replica generation, invalidated by restore"),
    ("sync_changes", "local change index, rebuilt on pairing"),
    ("sync_grants", "trusted destinations learned directly from each peer"),
    ("sync_origins", "local peer authentication receipts, invalid after restore"),
    ("delete_gate", "schema-owned singleton; always created closed"),
    ("schema_migrations", "migration-owned bookkeeping"),
    ("skill_catalog", "versioned configuration seeded by migrations"),
    ("question_skill_map", "builtin mapping cache re-derived from learning events"),
    ("learner_observations", "class C projection of learning_events"),
    ("learner_observation_evidence", "class C projection of learning_events"),
    ("learning_projection_runs", "class C projection freshness markers"),
    ("learning_ledger_epoch", "class C change counter, trigger-maintained; a restore bumps it so projections go stale"),
    ("learner_skill_observations", "class C, learner_model_rebuild"),
    ("learner_skill_state", "class C, learner_model_rebuild"),
    ("llm_invocations", "class D operational log, pruned by age"),
    ("recall_fts", "class C search projection rebuilt by source-table triggers"),
    ("recall_fts_data", "SQLite shadow table owned by recall_fts"),
    ("recall_fts_idx", "SQLite shadow table owned by recall_fts"),
    ("recall_fts_content", "SQLite shadow table owned by recall_fts"),
    ("recall_fts_docsize", "SQLite shadow table owned by recall_fts"),
    ("recall_fts_config", "SQLite shadow table owned by recall_fts"),
];

// Parent tables precede their children, as a convention. Restore inserts in this
// order and clears in reverse order, but foreign keys are deferred
// (`PRAGMA defer_foreign_keys`) for the whole transaction and verified by
// `foreign_key_check` at the end, so the order is not load-bearing.
pub const CANONICAL_TABLES: &[&str] = &[
    "practice_assets",
    "writing_topics",
    "prompt_profiles",
    "prompt_profile_items",
    "reading_suites",
    "attempts",
    "writing_simulations",
    "attempt_answers",
    "attempt_annotations",
    "writing_evaluations",
    "writing_feedback_entries",
    "writing_drafts",
    "attempt_idempotency",
    "evaluation_events",
    "reading_suite_items",
    "remote_reading_suites",
    "remote_reading_suite_snapshots",
    "remote_reading_suite_parts",
    "endless_sessions",
    "reading_timer_states",
    "mode_idempotency",
    "coach_threads",
    "coach_messages",
    "coach_feedback",
    "coach_reask_links",
    "coach_strategy_assignments_v0",
    "agent_runs",
    "agent_tool_calls",
    // coach_strategy_assignments_v0.context_snapshot_id points here; without them a restore on a fresh
    // device failed the final foreign-key check.
    "agent_context_snapshots",
    "learning_events",
    "explicit_user_preferences",
    "memory_items",
    "memory_evidence",
    "daily_journals",
    "dream_runs",
    "memory_mutations",
    "background_jobs",
    "weekly_digests",
    "soul_revisions",
    "memory_relations",
    "memory_feedback",
    "agent_threads",
    "agent_messages",
    "agent_checkpoints",
    "study_plans",
    "study_plan_items",
    "checklist_lists",
    "checklist_tasks",
    "agent_action_approvals",
    "vocabulary_items",
    "vocabulary_review_state",
    "vocabulary_memory",
    "practice_review_ratings",
    "vocabulary_list_metadata",
    "vocabulary_review_receipts",
    "vocabulary_answer_log",
    "vocabulary_dictation_known",
    "vocabulary_dictation_dismissals",
    "vocabulary_books",
    "vocabulary_book_units",
    "vocabulary_book_entries",
    "dictionary_entries",
    "settings",
    "sync_revisions",
    "sync_schedules",
    "sync_focus",
    "receipt_pools",
    "chart_files",
    "authored_exams",
    "authored_versions",
    "practice_sets",
    "practice_set_items",
    "practice_set_sessions",
    "practice_set_session_items",
];

pub fn create_backup_package(conn: &Connection, app_version: &str) -> DbResult<BackupPackage> {
    // Read the tombstones and all dependent tables from one SQLite snapshot.
    // Also works on read-only restore points from older releases.
    let _read = conn.is_autocommit().then(|| conn.unchecked_transaction()).transpose()?;
    let database_schema_version = current_version(conn)?;
    require_supported_schema(database_schema_version)?;
    let attempt_count: u32 = conn.query_row("SELECT COUNT(*) FROM attempts", [], |row| row.get(0))?;
    let mut settings = list_settings(conn, None)?;
    settings.retain(|setting| setting.namespace != LOCAL_ONLY_NAMESPACE);
    let secret_refs = list_secret_refs(conn)?;
    let layout = if database_schema_version == 11 && crate::migrate::early_sync_preview(conn)? {
        10
    } else {
        database_schema_version
    };
    let format = if crate::charts::has_manifest(conn)? { BACKUP_SCHEMA_VERSION } else { LEGACY_FORMAT };
    let database = snapshot_database(conn, format, layout)?;
    let database_rows = database
        .iter()
        .map(|table| table.rows.len() as u64)
        .sum::<u64>();

    let mut package = BackupPackage {
        manifest: BackupManifest {
            schema_version: format,
            database_schema_version: database_schema_version as u32,
            created_at: chrono::Utc::now().to_rfc3339(),
            app_version: app_version.to_string(),
            includes_secrets: false,
            attempt_count,
            settings_count: settings.len() as u32,
            secret_ref_count: secret_refs.len() as u32,
            table_count: database.len() as u32,
            row_count: database_rows + secret_refs.len() as u64,
            checksum_sha256: String::new(),
        },
        attempts: Vec::new(),
        settings,
        secret_refs,
        database,
        chart_files: crate::charts::export(conn)?,
    };
    package.manifest.checksum_sha256 = checksum_package(&package)?;
    // Creating a file is already an export boundary. Refuse to return a
    // package that would fail the same integrity or secret-policy checks on
    // import.
    validate_backup(&package)?;
    Ok(package)
}

/// Serialize directly to a private sibling file. Only a complete, flushed
/// package that fits the Settings import limit can replace the destination.
pub fn write_backup_file(package: &BackupPackage, path: &Path) -> DbResult<()> {
    write_backup_with_limit(package, path, crate::safety::MAX_BACKUP_BYTES)
}

struct LimitedWriter<'a> {
    file: &'a mut std::fs::File,
    remaining: u64,
}

impl std::io::Write for LimitedWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            return Err(crate::safety::snapshot::restore_limit_error());
        }
        let written = std::io::Write::write(self.file, bytes)?;
        self.remaining -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        std::io::Write::flush(self.file)
    }
}

fn write_backup_with_limit(package: &BackupPackage, path: &Path, limit: u64) -> DbResult<()> {
    use std::io::{BufWriter, Write};

    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = BufWriter::new(LimitedWriter { file: temp.as_file_mut(), remaining: limit });
        serde_json::to_writer(&mut writer, package).map_err(std::io::Error::from)?;
        writer.flush()?;
    }
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn read_backup_file(path: &Path) -> DbResult<BackupPackage> {
    let file = std::fs::File::open(path)?;
    parse_backup_reader(std::io::BufReader::new(file))
}

/// Both the startup recovery picker and Settings accept shipped, indented
/// packages. Settings applies its byte cap to the file before calling this.
pub fn parse_backup_reader(mut reader: impl std::io::BufRead) -> DbResult<BackupPackage> {
    while reader.fill_buf()?.starts_with(b"\xef\xbb\xbf") {
        reader.consume(3);
    }
    serde_json::from_reader(reader).map_err(|e| DbError::Validation(format!("backup parse: {e}")))
}

/// A restore point is an exported package (`.json`) or a database snapshot of
/// any shipped schema; either way the same package comes out.
pub fn read_restore_point(path: &Path) -> DbResult<BackupPackage> {
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json")) {
        return read_backup_file(path);
    }
    let conn = open_connection(&DbOpenOptions::read_only(path))?;
    check_integrity(&conn)?;
    create_backup_package(&conn, "local SQLite snapshot")
}

fn require_supported_schema(version: i64) -> DbResult<()> {
    if !is_supported_version(version) {
        return Err(DbError::Validation(format!(
            "unsupported backup database schema {version}; this build reads schema {} to {}",
            oldest_supported_version(),
            latest_version()
        )));
    }
    Ok(())
}

/// Validate format, counts, checksum, JSON payloads, secret policy and logical
/// references without touching the target database.
pub fn validate_backup(package: &BackupPackage) -> DbResult<Vec<String>> {
    let format = package.manifest.schema_version;
    if format != BACKUP_SCHEMA_VERSION && format != LEGACY_FORMAT {
        return Err(DbError::Validation(format!(
            "unsupported backup format {format}; this build reads formats {LEGACY_FORMAT} and {BACKUP_SCHEMA_VERSION}"
        )));
    }
    let version = i64::from(package.manifest.database_schema_version);
    require_supported_schema(version)?;
    if format == BACKUP_SCHEMA_VERSION && version < STORAGE_SCHEMA {
        return Err(DbError::Validation(format!(
            "backup format {format} carries database schema {STORAGE_SCHEMA} or newer, not {version}"
        )));
    }
    if package.manifest.includes_secrets {
        return Err(DbError::Validation(
            "backup claims includes_secrets=true; refuse ordinary import".into(),
        ));
    }
    verify_checksum(package)?;
    validate_secret_policy(package)?;

    validate_snapshot_counts(package)?;
    let tables = table_map(package)?;
    validate_json_cells(&tables)?;
    if let Some(files) = tables.get("chart_files") {
        let hashes = text_set(files, "digest")?;
        if hashes.len() != package.chart_files.len() || !package.chart_files.keys().all(|k| hashes.contains(k)) {
            return Err(DbError::Validation("chart manifest mismatch".into()));
        }
    } else if !package.chart_files.is_empty() {
        return Err(DbError::Validation(format!("attachments require backup format {BACKUP_SCHEMA_VERSION}")));
    }
    validate_chart_image_snapshots(tables["attempts"], package)?;
    let topics = tables["writing_topics"];
    if let Some(i) = topics.columns.iter().position(|s| s == "image_path") {
        for row in &topics.rows {
            if let BackupSqlValue::Text(value) = &row[i] {
                if value.starts_with(crate::charts::PREFIX) {
                    validate_file_reference(package, value)?;
                }
            }
        }
    }
    validate_logical_references(&tables)?;
    validate_redundant_views(package, &tables)?;
    Ok(Vec::new())
}

pub fn import_backup(
    conn: &Connection,
    package: &BackupPackage,
    dry_run: bool,
) -> DbResult<ImportBackupReport> {
    import_backup_with_reading_check(conn, package, dry_run, None)
}

/// A Settings confirmation also covers the availability of the original
/// questions. Files outside SQLite can change without a data_version bump.
pub fn import_backup_with_reading_check(
    conn: &Connection,
    package: &BackupPackage,
    dry_run: bool,
    expected_unavailable: Option<&[String]>,
) -> DbResult<ImportBackupReport> {
    let mut report = empty_report(dry_run);
    match validate_backup(package) {
        Ok(warnings) => report.warnings = warnings,
        Err(error) => {
            report.ok = false;
            report.errors.push(error.to_string());
            return Ok(report);
        }
    }

    if let Err(error) = validate_target_schema(conn, package) {
        report.ok = false;
        report.errors.push(error.to_string());
        return Ok(report);
    }
    report.delta = Some(RestoreDelta {
        current: data_class_counts_in_db(conn)?,
        incoming: data_class_counts_of_package(package),
    });

    // Dry-run executes the exact restore against the real schema, then drops
    // the transaction. This verifies CHECK/UNIQUE/FK constraints without
    // leaving any persistent mutation.
    let tx = conn.unchecked_transaction()?;
    let tables = table_map(package)?;
    let local = local_reading_paths(&tx, tables["practice_assets"])?;
    report.unavailable_reading_assets = local.iter()
        .filter(|(_, path)| path.is_none()).map(|(id, _)| id.clone()).collect();
    if expected_unavailable.is_some_and(|expected| expected != report.unavailable_reading_assets.as_slice()) {
        report.ok = false;
        report.errors.push("Local reading files changed. Preview the backup again.".into());
        return Ok(report);
    }
    match restore_snapshot(&tx, package, &tables, local)
        .and_then(|()| crate::charts::install(&tx, &package.chart_files, dry_run))
    {
        Ok(()) => {
            // Report the package payload, including rows skipped for local settings.
            report.attempt_imported = package.manifest.attempt_count;
            report.settings_imported = package.manifest.settings_count;
            report.secret_refs_imported = package.manifest.secret_ref_count;
            report.tables_imported = package.manifest.table_count;
            report.rows_imported = package.manifest.row_count;
            if dry_run {
                drop(tx);
            } else {
                tx.commit()?;
            }
        }
        Err(error) => {
            drop(tx);
            report.ok = false;
            report.errors.push(error.to_string());
        }
    }
    Ok(report)
}

/// Per-class record counts of the live database, for the restore preview.
fn data_class_counts_in_db(conn: &Connection) -> DbResult<DataClassCounts> {
    let count = |table: &str| -> DbResult<u32> {
        Ok(
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })?,
        )
    };
    Ok(DataClassCounts {
        attempts: count("attempts")?,
        essays: count("writing_evaluations")?,
        coach_messages: count("coach_messages")?,
        memories: count("memory_items")?,
    })
}

fn data_class_counts_of_package(package: &BackupPackage) -> DataClassCounts {
    let rows = |table: &str| {
        package
            .database
            .iter()
            .find(|candidate| candidate.name == table)
            .map_or(0, |candidate| candidate.rows.len() as u32)
    };
    DataClassCounts {
        attempts: rows("attempts"),
        essays: rows("writing_evaluations"),
        coach_messages: rows("coach_messages"),
        memories: rows("memory_items"),
    }
}

fn empty_report(dry_run: bool) -> ImportBackupReport {
    ImportBackupReport {
        dry_run,
        ok: true,
        attempt_imported: 0,
        settings_imported: 0,
        secret_refs_imported: 0,
        tables_imported: 0,
        rows_imported: 0,
        errors: Vec::new(),
        delta: None,
        unavailable_reading_assets: Vec::new(),
        warnings: Vec::new(),
    }
}

/// Tables a package of `format` carries for a database of `version`.
fn package_tables(format: u32, version: i64) -> impl Iterator<Item = &'static str> {
    canonical_tables(version)
        .filter(move |table| format == BACKUP_SCHEMA_VERSION || !STORAGE_TABLES.contains(table))
}

fn snapshot_database(conn: &Connection, format: u32, version: i64) -> DbResult<Vec<BackupTable>> {
    let deleted = redaction::deleted_ids(conn)?;
    let mut out = Vec::with_capacity(CANONICAL_TABLES.len());
    for table in package_tables(format, version) {
        let columns = table_columns(conn, table)?;
        let projection = columns
            .iter()
            .map(|column| quote_identifier(column))
            .collect::<Vec<_>>()
            .join(", ");
        let predicate = if table == "settings" {
            " WHERE namespace NOT IN ('secret_refs', 'backup')"
        } else {
            ""
        };
        let sql = format!(
            "SELECT {projection} FROM {}{predicate}",
            quote_identifier(table)
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            let mut values = Vec::with_capacity(columns.len());
            for index in 0..columns.len() {
                values.push(sql_value_from_ref(row.get_ref(index)?));
            }
            Ok(values)
        })?;
        let mut values = Vec::new();
        for row in rows {
            values.push(row?);
        }
        let mut snapshot = BackupTable {
            name: table.to_string(),
            columns,
            rows: values,
        };
        if table == "sync_revisions" {
            redact_backup_table(conn, &mut snapshot, &redaction::archive_deletions(conn)?)?;
        } else {
            redact_backup_table(conn, &mut snapshot, &deleted)?;
        }
        // Sort after filtering: the checksum and restore comparison must
        // reflect exactly the values that leave this machine.
        snapshot.rows.sort_by_cached_key(|row| serde_json::to_string(row).unwrap_or_default());
        out.push(snapshot);
    }
    Ok(out)
}

fn redact_backup_table(conn: &Connection, table: &mut BackupTable, deleted: &BTreeSet<String>) -> DbResult<()> {
    if deleted.is_empty() {
        return Ok(());
    }
    let Some(rule) = redaction::PROJECTIONS.iter().find(|rule| rule.table == table.name) else {
        return Ok(());
    };
    let field = column_index(table, rule.field)?;
    let hash = rule.hash.map(|name| column_index(table, name)).transpose()?;
    let state = (rule.table == "sync_revisions").then(|| column_index(table, "state")).transpose()?;
    let scope = match rule.table {
        "agent_context_snapshots" => Some((column_index(table, "scope")?, "coach:")),
        "sync_revisions" => Some((column_index(table, "object_key")?, "v:aiWeekly:")),
        _ => None,
    };
    for row in &mut table.rows {
        if scope.is_some_and(|(i, prefix)| !matches!(&row[i], BackupSqlValue::Text(s) if s.starts_with(prefix))) {
            continue;
        }
        let BackupSqlValue::Text(raw) = &row[field] else { continue };
        let Some((text, checksum)) = rule.redact(raw, deleted)? else { continue };
        row[field] = BackupSqlValue::Text(text);
        if let (Some(state), Some((key, _))) = (state, scope) {
            let BackupSqlValue::Text(object) = &row[key] else { continue };
            if matches!(&row[state], BackupSqlValue::Text(s) if s == "head") && redaction::remote_weekly(conn, object)? {
                row[state] = BackupSqlValue::Text("archive".into());
            }
        }
        if let (Some(i), Some(checksum)) = (hash, checksum) {
            row[i] = BackupSqlValue::Text(checksum);
        }
    }
    Ok(())
}

fn table_columns(conn: &Connection, table: &str) -> DbResult<Vec<String>> {
    let sql = format!("PRAGMA table_info({})", quote_identifier(table));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let mut columns = Vec::new();
    for row in rows {
        columns.push(row?);
    }
    if columns.is_empty() {
        return Err(DbError::Validation(format!(
            "canonical backup table is missing: {table}"
        )));
    }
    Ok(columns)
}

fn sql_value_from_ref(value: ValueRef<'_>) -> BackupSqlValue {
    match value {
        ValueRef::Null => BackupSqlValue::Null,
        ValueRef::Integer(value) => BackupSqlValue::Integer(value),
        ValueRef::Real(value) => BackupSqlValue::Real(value),
        ValueRef::Text(value) => BackupSqlValue::Text(String::from_utf8_lossy(value).into_owned()),
        ValueRef::Blob(value) => BackupSqlValue::Blob(value.to_vec()),
    }
}

fn sql_value(value: &BackupSqlValue) -> SqlValue {
    match value {
        BackupSqlValue::Null => SqlValue::Null,
        BackupSqlValue::Integer(value) => SqlValue::Integer(*value),
        BackupSqlValue::Real(value) => SqlValue::Real(*value),
        BackupSqlValue::Text(value) => SqlValue::Text(value.clone()),
        BackupSqlValue::Blob(value) => SqlValue::Blob(value.clone()),
    }
}


// Only translate the preview column name after verifying the original checksum.
// Both the schema comparison and the INSERT use this exact projection.
fn restore_columns(table: &BackupTable) -> impl Iterator<Item = &str> {
    table.columns.iter().map(move |column| match (table.name.as_str(), column.as_str()) {
        ("practice_set_sessions", "completed_at") => "ended_at",
        (_, name) => name,
    })
}

fn validate_target_schema(conn: &Connection, package: &BackupPackage) -> DbResult<()> {
    let target_version = current_version(conn)?;
    if target_version != latest_version() {
        return Err(DbError::Validation(format!(
            "backup database schema {} does not match target schema {}",
            package.manifest.database_schema_version, target_version
        )));
    }
    for table in &package.database {
        let expected = table_columns(conn, &table.name)?;
        if restore_columns(table).ne(expected.iter().map(String::as_str)) {
            return Err(DbError::Validation(format!(
                "backup table {} columns do not match target schema",
                table.name
            )));
        }
    }
    Ok(())
}

fn local_reading_paths(conn: &Connection, table: &BackupTable) -> DbResult<Vec<(String, Option<String>)>> {
    let id = column_index(table, "id")?;
    let activity = column_index(table, "activity")?;
    let source = column_index(table, "source_kind")?;
    let key = column_index(table, "source_key")?;
    let fingerprint = column_index(table, "fingerprint")?;
    let pdf = column_index(table, "pdf_only")?;
    let mut installed = crate::reading::InstalledReadingFiles::open(conn)?;
    let mut local = Vec::new();
    for row in &table.rows {
        if !matches!(&row[activity], BackupSqlValue::Text(value) if value == "reading")
            || !matches!(&row[source], BackupSqlValue::Text(value) if value == "builtin")
        {
            continue;
        }
        let BackupSqlValue::Text(id) = &row[id] else {
            return Err(DbError::Validation("builtin reading id must be text".into()));
        };
        let path = match (&row[key], &row[fingerprint], &row[pdf]) {
            (BackupSqlValue::Text(key), BackupSqlValue::Text(fp), BackupSqlValue::Integer(0)) =>
                installed.verified_path(id, key, fp)?,
            _ => None,
        };
        local.push((id.clone(), path));
    }
    Ok(local)
}

fn restore_snapshot(
    tx: &Transaction<'_>,
    package: &BackupPackage,
    tables: &HashMap<&str, &BackupTable>,
    local: Vec<(String, Option<String>)>,
) -> DbResult<()> {
    // Defer foreign keys for the duration of this restore: the check happens
    // once, in `assert_no_foreign_key_violations` at the end, when the
    // transaction is internally consistent, instead of mid-load.
    //
    // `defer_foreign_keys` is used rather than `foreign_keys` because the latter
    // is a documented no-op inside a transaction. SQLite also resets this flag
    // automatically when the transaction ends, so it cannot leak to later work on
    // this connection.
    tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
    // A replacement must never look like a series of local edits to a peer.
    tx.execute_batch("DELETE FROM sync_binding; DELETE FROM sync_changes; DELETE FROM sync_origins; DELETE FROM sync_grants;")?;

    let version = i64::from(package.manifest.database_schema_version);
    let legacy = package.manifest.schema_version == LEGACY_FORMAT;
    // A restore replaces the user's raw data: the only place these deletes run,
    // and it is an explicit user action (Settings -> restore).
    with_delete_gate(tx, || {
        for table in CANONICAL_TABLES.iter().rev() {
            if *table == "settings" {
                clear_restored_settings(tx)?;
            } else {
                tx.execute(&format!("DELETE FROM {}", quote_identifier(table)), [])?;
            }
        }
        Ok(())
    })?;
    for table_name in package_tables(package.manifest.schema_version, backup_layout(package)) {
        // table_map guarantees every canonical table of this version is present.
        let table = tables[table_name];
        if table_name == "settings" {
            restore_settings(tx, table)?;
            continue;
        }
        let columns = restore_columns(table)
            .map(quote_identifier)
            .collect::<Vec<_>>()
            .join(", ");
        let placeholders = (1..=table.columns.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO {} ({columns}) VALUES ({placeholders})",
            quote_identifier(table_name)
        );
        let mut stmt = tx.prepare(&sql)?;
        for row in &table.rows {
            let values = row.iter().map(sql_value).collect::<Vec<_>>();
            stmt.execute(params_from_iter(values))?;
        }
    }
    // Never read paths supplied by a foreign installation. A missing version
    // keeps its original index identity but cannot open a different file.
    let mut bind = tx.prepare("UPDATE practice_assets SET content_ref = ?2 WHERE id = ?1")?;
    for (id, path) in local {
        bind.execute(params![id, path])?;
    }
    // Authored payloads travel in `authored_versions`; the file copy is written
    // again on this machine (`authoring::rewrite_files`).
    tx.execute(
        "UPDATE practice_assets SET content_ref = NULL WHERE id IN (SELECT asset_id FROM authored_versions)",
        [],
    )?;
    carry_rows_from(tx, version)?;
    // Verify the original package before restoring. Older packages may
    // contain now-forgotten copies, even when their source was tombstoned.
    redaction::redact_existing(tx)?;
    // What a backup agreed with other devices is no base for anything now:
    // the pairing is gone. Copies, markers and AI archives stay. A waiting
    // draft may be the only copy of a change and stays too; the pairing can
    // be rebuilt, that draft cannot. Format 29 named words by local id.
    tx.execute(
        "DELETE FROM sync_revisions WHERE object_key NOT LIKE 'v:ai%'
         AND (state IN ('head','prior','seen') OR (state='pending' AND ?1))",
        [legacy],
    )?;
    if legacy {
        tx.execute("DELETE FROM sync_revisions WHERE state='kept' AND (object_key LIKE 'v:word%' OR object_key LIKE 'v:schedule:%' OR object_key LIKE 'v:note:%vocabulary%')", [])?;
    }
    // References are stored separately in the package. A local refId can still
    // resolve to the current key even when a backup has an older one for that name.
    let local_ref_ids: HashSet<_> = list_secret_refs(tx)?
        .into_iter()
        .map(|reference| reference.ref_id)
        .collect();
    for secret in &package.secret_refs {
        // A refId already present on this device must not acquire another name.
        if local_ref_ids.contains(&secret.ref_id) {
            continue;
        }
        let value_json = serde_json::to_string(&serde_json::json!({
            "refId": secret.ref_id,
            "name": secret.name,
        }))
        .map_err(|error| DbError::Message(error.to_string()))?;
        tx.execute(
            "INSERT INTO settings(namespace, key, value_json, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(namespace, key) DO NOTHING",
            params![NS_SECRET_REFS, secret.name, value_json, secret.updated_at],
        )?;
    }
    // Rebuild the derived learning-observation projection before validating.
    // It is intentionally not carried in the snapshot, so it must be
    // regenerated from the restored `learning_events` while this transaction is
    // still open -- after commit would be too late for the deferred check below.
    crate::learning_observations::learning_observations_rebuild_in_transaction(tx)?;
    // The frozen settings triggers know only the legacy single reason.
    // Wait for both the entries and their labels, including renamed presets.
    crate::mistake_book::index_reasons(tx, None)?;
    assert_no_foreign_key_violations(tx)?;
    Ok(())
}

fn clear_restored_settings(tx: &Transaction<'_>) -> DbResult<()> {
    // Keep settings tied to local credentials. An API key and the config that
    // supplies its endpoint and protocol must survive together.
    // The default selection and its runtime mirror still follow the backup.
    tx.execute(
        "DELETE FROM settings
         WHERE namespace NOT IN (?1, ?2)
           AND NOT (namespace = ?3 AND substr(key, 1, 8) = 'account:')
           AND NOT EXISTS (
               SELECT 1 FROM settings AS local_ref
               WHERE settings.namespace = ?4 AND substr(settings.key, 1, 7) = 'config:'
                 AND (json_type(settings.value_json, '$.credential') IS NULL
                     OR json_extract(settings.value_json, '$.credential.kind') = 'api_key')
                 AND local_ref.namespace = ?2
                 AND local_ref.key = 'ai.config.' || json_extract(settings.value_json, '$.id') || '.api_key'
           )
           AND NOT EXISTS (
               SELECT 1 FROM settings AS account
               WHERE account.namespace = ?3 AND substr(account.key, 1, 8) = 'account:'
                 AND (
                     (settings.namespace = ?3 AND settings.key IN (
                         'models:' || substr(account.key, 9), 'reasoning:' || substr(account.key, 9)
                     ))
                     OR (settings.namespace = ?4 AND substr(settings.key, 1, 7) = 'config:'
                         AND json_extract(settings.value_json, '$.credential.kind') = 'subscription'
                         AND account.key = 'account:' || json_extract(settings.value_json, '$.credential.accountId')
                         AND json_extract(account.value_json, '$.id') = json_extract(settings.value_json, '$.credential.accountId')
                         AND json_extract(account.value_json, '$.plugin_id') = json_extract(settings.value_json, '$.credential.pluginId'))
                 )
           )",
        params![LOCAL_ONLY_NAMESPACE, NS_SECRET_REFS, NS_AI_SUB, NS_AI],
    )?;
    Ok(())
}

fn restore_settings(tx: &Transaction<'_>, table: &BackupTable) -> DbResult<()> {
    // Check incoming configs before adding any package credentials. Existing
    // local bindings stay with their original configs, including orphaned refs.
    let mut stmt = tx.prepare(
        "INSERT INTO settings (namespace, key, value_json, updated_at)
         SELECT ?1, ?2, ?3, ?4
         WHERE ?1 != ?5
           AND NOT EXISTS (
               SELECT 1 FROM settings AS local_ref
               WHERE ?1 = ?6 AND substr(?2, 1, 7) = 'config:'
                 AND (json_type(?3, '$.credential') IS NULL
                     OR json_extract(?3, '$.credential.kind') = 'api_key')
                 AND local_ref.namespace = ?7
                 AND local_ref.key = 'ai.config.' || json_extract(?3, '$.id') || '.api_key'
           )
           AND NOT EXISTS (
               SELECT 1 FROM settings AS account
               WHERE ?1 = ?6 AND substr(?2, 1, 7) = 'config:'
                 AND json_extract(?3, '$.credential.kind') = 'subscription'
                 AND account.namespace = ?8
                 AND account.key = 'account:' || json_extract(?3, '$.credential.accountId')
                 AND json_extract(account.value_json, '$.id') = json_extract(?3, '$.credential.accountId')
                 AND json_extract(account.value_json, '$.plugin_id') = json_extract(?3, '$.credential.pluginId')
           )
         ON CONFLICT(namespace, key) DO NOTHING",
    )?;
    // validate_target_schema requires these columns in this order.
    let (ai_rows, other_rows): (Vec<_>, Vec<_>) = table.rows.iter().partition(|row| {
        matches!(&row[0], BackupSqlValue::Text(namespace) if namespace == NS_AI)
    });
    for row in ai_rows.into_iter().chain(other_rows) {
        stmt.execute(params![
            sql_value(&row[0]),
            sql_value(&row[1]),
            sql_value(&row[2]),
            sql_value(&row[3]),
            LOCAL_ONLY_NAMESPACE,
            NS_AI,
            NS_SECRET_REFS,
            NS_AI_SUB,
        ])?;
    }
    Ok(())
}

fn assert_no_foreign_key_violations(conn: &Connection) -> DbResult<()> {
    let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let table: String = row.get(0)?;
        let parent: String = row.get(2)?;
        return Err(DbError::Validation(format!(
            "foreign key violation after restore: {table} -> {parent}"
        )));
    }
    Ok(())
}

// Early development backups marked 11 contained precisely the v10 tables.
// Never accept a partial set of revision tables.
fn backup_layout(package: &BackupPackage) -> i64 {
    let version = i64::from(package.manifest.database_schema_version);
    let early = !package.database.iter().any(|t| t.name.starts_with("sync_"));
    if version == 11 && package.manifest.schema_version == LEGACY_FORMAT && early { 10 } else { version }
}

fn table_map(package: &BackupPackage) -> DbResult<HashMap<&str, &BackupTable>> {
    let format = package.manifest.schema_version;
    let version = backup_layout(package);
    let mut out = HashMap::new();
    for table in &package.database {
        if !package_tables(format, version).any(|name| name == table.name) {
            return Err(DbError::Validation(format!(
                "backup contains unsupported table: {}",
                table.name
            )));
        }
        if table.columns.is_empty() {
            return Err(DbError::Validation(format!(
                "backup table {} has no columns",
                table.name
            )));
        }
        let unique_columns = table.columns.iter().collect::<HashSet<_>>();
        if unique_columns.len() != table.columns.len() {
            return Err(DbError::Validation(format!(
                "backup table {} contains duplicate columns",
                table.name
            )));
        }
        if table
            .rows
            .iter()
            .any(|row| row.len() != table.columns.len())
        {
            return Err(DbError::Validation(format!(
                "backup table {} contains a row with the wrong width",
                table.name
            )));
        }
        if out.insert(table.name.as_str(), table).is_some() {
            return Err(DbError::Validation(format!(
                "backup contains duplicate table: {}",
                table.name
            )));
        }
    }
    for required in package_tables(format, version) {
        if !out.contains_key(required) {
            return Err(DbError::Validation(format!(
                "backup is incomplete; missing canonical table: {required}"
            )));
        }
    }
    Ok(out)
}

fn validate_snapshot_counts(package: &BackupPackage) -> DbResult<()> {
    if package.manifest.table_count != package.database.len() as u32 {
        return Err(DbError::Validation(format!(
            "manifest table_count {} != payload {}",
            package.manifest.table_count,
            package.database.len()
        )));
    }
    let row_count = package
        .database
        .iter()
        .map(|table| table.rows.len() as u64)
        .sum::<u64>()
        + package.secret_refs.len() as u64;
    if package.manifest.row_count != row_count {
        return Err(DbError::Validation(format!(
            "manifest row_count {} != payload {}",
            package.manifest.row_count, row_count
        )));
    }
    if !package.attempts.is_empty() {
        return Err(DbError::Validation(
            "backups carry attempts only in the database payload".into(),
        ));
    }
    let attempt_count = package
        .database
        .iter()
        .find(|table| table.name == "attempts")
        .map_or(0, |table| table.rows.len());
    if package.manifest.attempt_count as usize != attempt_count
        || package.manifest.settings_count != package.settings.len() as u32
        || package.manifest.secret_ref_count != package.secret_refs.len() as u32
    {
        return Err(DbError::Validation(
            "manifest summary counts do not match payload".into(),
        ));
    }
    Ok(())
}

fn validate_redundant_views(
    package: &BackupPackage,
    tables: &HashMap<&str, &BackupTable>,
) -> DbResult<()> {
    let setting_keys = composite_text_set(tables["settings"], "namespace", "key")?;
    let summary_setting_keys = package
        .settings
        .iter()
        .map(|setting| (setting.namespace.clone(), setting.key.clone()))
        .collect::<HashSet<_>>();
    if setting_keys != summary_setting_keys {
        return Err(DbError::Validation(
            "settings summary does not match canonical settings table".into(),
        ));
    }
    Ok(())
}

fn validate_json_cells(tables: &HashMap<&str, &BackupTable>) -> DbResult<()> {
    for table in tables.values() {
        for (column_index, column) in table.columns.iter().enumerate() {
            let is_json = column.ends_with("_json") || column == "structured_payload";
            if !is_json {
                continue;
            }
            for (row_index, row) in table.rows.iter().enumerate() {
                if let BackupSqlValue::Text(raw) = &row[column_index] {
                    let value =
                        serde_json::from_str::<serde_json::Value>(raw).map_err(|error| {
                            DbError::Validation(format!(
                                "invalid JSON in {}.{} row {}: {}",
                                table.name, column, row_index, error
                            ))
                        })?;
                    reject_json_secret_material(
                        &value,
                        &format!("{}.{} row {}", table.name, column, row_index),
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn validate_file_reference(package: &BackupPackage, value: &str) -> DbResult<()> {
    let (_, hash) = crate::charts::reference(value)?;
    if !package.chart_files.contains_key(hash) {
        return Err(DbError::Validation("missing chart attachment".into()));
    }
    Ok(())
}

fn validate_chart_image_snapshots(attempts: &BackupTable, package: &BackupPackage) -> DbResult<()> {
    let Some(column) = attempts.columns.iter().position(|name| name == "chart_image_snapshot") else {
        return Ok(());
    };
    for (index, row) in attempts.rows.iter().enumerate() {
        let validation = match &row[column] {
            BackupSqlValue::Null => Ok(()),
            BackupSqlValue::Text(value) if value.starts_with(crate::charts::PREFIX) => validate_file_reference(package,value),
            BackupSqlValue::Text(value) => crate::writing::topics::validate_inline_chart_image(value),
            _ => Err(DbError::Validation("expected inline chart image text or NULL".into())),
        };
        validation.map_err(|error| DbError::Validation(format!(
            "invalid attempts.chart_image_snapshot row {index}: {error}"
        )))?;
    }
    Ok(())
}

fn validate_logical_references(tables: &HashMap<&str, &BackupTable>) -> DbResult<()> {
    let assets = text_set(tables["practice_assets"], "id")?;
    let suites = text_set(tables["reading_suites"], "id")?;
    let endless = text_set(tables["endless_sessions"], "id")?;
    let attempts = text_set(tables["attempts"], "id")?;
    let evaluations = text_set(tables["writing_evaluations"], "id")?;
    let runs = text_set(tables["dream_runs"], "id")?;
    let agent_runs = text_set(tables["agent_runs"], "id")?;
    let threads = text_set(tables["coach_threads"], "id")?;
    let vocab = text_set(tables["vocabulary_items"], "id")?;
    let journal_ids = text_set(tables["daily_journals"], "id")?;

    require_refs(tables["weekly_digests"], "run_id", &runs)?;
    let revisions = tables["soul_revisions"];
    require_optional_refs(revisions, "run_id", &runs)?;
    require_optional_refs(revisions, "reverts_id", &text_set(revisions, "id")?)?;
    require_refs(tables["writing_topics"], "asset_id", &assets)?;
    require_optional_refs(tables["attempts"], "asset_id", &assets)?;
    validate_attempt_owner_refs(tables["attempts"], &suites, &endless)?;
    require_refs(tables["attempt_answers"], "attempt_id", &attempts)?;
    require_optional_refs(tables["attempt_annotations"], "attempt_id", &attempts)?;
    require_refs(tables["attempt_annotations"], "asset_id", &assets)?;
    for table in [
        "writing_evaluations",
        "writing_drafts",
        "attempt_idempotency",
    ] {
        require_refs(tables[table], "attempt_id", &attempts)?;
    }
    let entries = tables["writing_feedback_entries"];
    require_refs(entries, "attempt_id", &attempts)?;
    validate_writing_feedback_entries(entries, tables["attempts"])?;
    validate_writing_simulations(
        tables["writing_simulations"],
        tables["attempts"],
        tables["writing_drafts"],
    )?;
    require_optional_refs(tables["attempt_idempotency"], "evaluation_id", &evaluations)?;
    require_refs(tables["evaluation_events"], "evaluation_id", &evaluations)?;
    require_optional_refs(tables["writing_evaluations"], "retry_of", &evaluations)?;
    require_refs(tables["reading_suite_items"], "suite_id", &suites)?;
    require_refs(tables["reading_suite_items"], "asset_id", &assets)?;
    require_optional_refs(tables["reading_suite_items"], "attempt_id", &attempts)?;
    let remote_parts = tables["remote_reading_suite_parts"];
    let remote_suites = text_set(tables["remote_reading_suites"], "id")?;
    let snapshots = text_set(tables["remote_reading_suite_snapshots"], "id")?;
    require_refs(remote_parts, "suite_id", &remote_suites)?;
    require_optional_refs(remote_parts, "snapshot_id", &snapshots)?;
    require_optional_refs(tables["endless_sessions"], "current_asset_id", &assets)?;
    require_optional_refs(tables["endless_sessions"], "current_attempt_id", &attempts)?;
    let timers = tables["reading_timer_states"];
    let owner_columns = ["attempt_id", "endless_id", "suite_id"];
    require_optional_refs(timers, owner_columns[0], &attempts)?;
    require_optional_refs(timers, owner_columns[1], &endless)?;
    require_optional_refs(timers, owner_columns[2], &suites)?;
    let owner_indices = [
        column_index(timers, owner_columns[0])?,
        column_index(timers, owner_columns[1])?,
        column_index(timers, owner_columns[2])?,
    ];
    for row in &timers.rows {
        if owner_indices.iter().filter(|&&i| matches!(&row[i], BackupSqlValue::Text(_))).count() != 1 {
            return Err(DbError::Validation("reading timer must have exactly one owner".into()));
        }
    }
    require_optional_refs(tables["coach_threads"], "attempt_id", &attempts)?;
    require_optional_refs(tables["coach_threads"], "asset_id", &assets)?;
    require_refs(tables["coach_messages"], "thread_id", &threads)?;
    require_refs(tables["agent_tool_calls"], "run_id", &agent_runs)?;
    validate_memory_references(tables, &runs)?;
    require_optional_refs(tables["vocabulary_items"], "source_asset_id", &assets)?;
    require_optional_refs(tables["vocabulary_items"], "source_attempt_id", &attempts)?;
    validate_mode_idempotency_refs(tables["mode_idempotency"], &attempts, &suites, &endless)?;
    require_refs(tables["vocabulary_review_state"], "item_id", &vocab)?;
    if let Some(memory) = tables.get("vocabulary_memory") {
        require_refs(memory, "item_id", &vocab)?;
        require_refs(tables["practice_review_ratings"], "asset_id", &assets)?;
    }
    require_refs(tables["vocabulary_list_metadata"], "item_id", &vocab)?;
    require_refs(tables["vocabulary_review_receipts"], "item_id", &vocab)?;
    require_refs(tables["vocabulary_answer_log"], "item_id", &vocab)?;
    require_refs(tables["vocabulary_dictation_known"], "item_id", &vocab)?;
    require_refs(tables["vocabulary_dictation_dismissals"], "item_id", &vocab)?;
    let units = text_set(tables["vocabulary_book_units"], "id")?;
    require_refs(
        tables["vocabulary_book_units"],
        "book_id",
        &text_set(tables["vocabulary_books"], "id")?,
    )?;
    require_refs(tables["vocabulary_book_entries"], "unit_id", &units)?;
    require_refs(tables["vocabulary_book_entries"], "item_id", &vocab)?;
    // agent_checkpoints.run_id references agent_runs but is optional and may
    // predate the run row, so it is not validated here.
    let agent_thread_ids = text_set(tables["agent_threads"], "id")?;
    require_refs(tables["agent_messages"], "thread_id", &agent_thread_ids)?;
    require_refs(tables["agent_checkpoints"], "thread_id", &agent_thread_ids)?;
    require_optional_refs(tables["agent_action_approvals"], "thread_id", &agent_thread_ids)?;
    let plan_ids = text_set(tables["study_plans"], "id")?;
    require_refs(tables["study_plan_items"], "plan_id", &plan_ids)?;
    if let Some(tasks) = tables.get("checklist_tasks") {
        let lists = text_set(tables["checklist_lists"], "id")?;
        require_refs(tasks, "list_id", &lists)?;
        require_optional_refs(tasks, "parent_id", &text_set(tasks, "id")?)?;
    }
    let message_ids = text_set(tables["coach_messages"], "id")?;
    require_refs(tables["coach_feedback"], "coach_message_id", &message_ids)?;
    let reask = tables["coach_reask_links"];
    require_refs(reask, "parent_assistant_message_id", &message_ids)?;
    require_refs(reask, "new_user_message_id", &message_ids)?;
    require_refs(tables["coach_strategy_assignments_v0"], "coach_message_id", &message_ids)?;
    // superseded_by is a self-reference.
    let journals = tables["daily_journals"];
    require_optional_refs(journals, "superseded_by", &journal_ids)?;
    require_refs(tables["dream_runs"], "journal_id", &journal_ids)?;
    validate_practice_set_references(tables, &assets, &attempts)?;
    validate_prompt_profiles(tables["prompt_profiles"], tables["prompt_profile_items"])
}

/// Absent from packages older than schema 12.
fn validate_practice_set_references(
    tables: &HashMap<&str, &BackupTable>,
    assets: &HashSet<String>,
    attempts: &HashSet<String>,
) -> DbResult<()> {
    let Some(exams) = tables.get("authored_exams") else {
        return Ok(());
    };
    let versions = tables["authored_versions"];
    require_refs(versions, "exam_id", &text_set(exams, "id")?)?;
    require_refs(versions, "asset_id", assets)?;
    let sets = text_set(tables["practice_sets"], "id")?;
    let members = tables["practice_set_items"];
    require_refs(members, "set_id", &sets)?;
    require_refs(members, "asset_id", assets)?;
    let runs = tables["practice_set_sessions"];
    require_refs(runs, "set_id", &sets)?;
    let items = tables["practice_set_session_items"];
    require_refs(items, "session_id", &text_set(runs, "id")?)?;
    require_refs(items, "asset_id", assets)?;
    require_optional_refs(items, "attempt_id", attempts)
}

/// At most one active profile; every item belongs to a profile, names a catalog
/// point and fits that point's length limit.
fn validate_prompt_profiles(profiles: &BackupTable, items: &BackupTable) -> DbResult<()> {
    let active = column_index(profiles, "is_active")?;
    let active_count = profiles
        .rows
        .iter()
        .filter(|row| matches!(&row[active], BackupSqlValue::Integer(1)))
        .count();
    if active_count > 1 {
        return Err(DbError::Validation("backup has more than one active prompt profile".into()));
    }
    require_refs(items, "profile_id", &text_set(profiles, "id")?)?;
    let point_col = column_index(items, "point_id")?;
    let body_col = column_index(items, "body")?;
    for row in &items.rows {
        let (BackupSqlValue::Text(point_id), BackupSqlValue::Text(body)) = (&row[point_col], &row[body_col]) else {
            return Err(DbError::Validation("invalid prompt profile item fields".into()));
        };
        let point = ielts_domain::prompt_point(point_id)
            .ok_or_else(|| DbError::Validation(format!("unknown prompt point {point_id}")))?;
        if body.chars().count() > point.max_chars as usize {
            return Err(DbError::Validation(format!("prompt profile item {point_id} exceeds its length limit")));
        }
    }
    Ok(())
}

fn validate_writing_feedback_entries(entries: &BackupTable, attempts: &BackupTable) -> DbResult<()> {
    let attempt_id = column_index(attempts, "id")?;
    let activity = column_index(attempts, "activity")?;
    let content = column_index(attempts, "content_text")?;
    let originals: HashMap<&str, &str> = attempts.rows.iter().filter_map(|row| {
        match (&row[attempt_id], &row[activity], &row[content]) {
            (BackupSqlValue::Text(id), BackupSqlValue::Text(activity), BackupSqlValue::Text(content))
                if activity == "writing" && !content.trim().is_empty() => Some((id.as_str(), content.as_str())),
            _ => None,
        }
    }).collect();
    let id = column_index(entries, "id")?;
    let attempt_id = column_index(entries, "attempt_id")?;
    let kind = column_index(entries, "kind")?;
    let body = column_index(entries, "body")?;
    let start = column_index(entries, "anchor_start")?;
    let end = column_index(entries, "anchor_end")?;
    let revision = column_index(entries, "revision")?;
    for row in &entries.rows {
        let (BackupSqlValue::Text(id), BackupSqlValue::Text(attempt_id), BackupSqlValue::Text(kind),
            BackupSqlValue::Text(body)) = (&row[id], &row[attempt_id], &row[kind], &row[body])
        else {
            return Err(DbError::Validation("invalid writing feedback entry fields".into()));
        };
        let original = originals.get(attempt_id.as_str())
            .ok_or_else(|| DbError::Validation("writing feedback entry has no original essay".into()))?;
        if !matches!(&row[revision], BackupSqlValue::Integer(value) if (1..=i64::from(u32::MAX)).contains(value)) {
            return Err(DbError::Validation("invalid writing feedback entry revision".into()));
        }
        let offsets = match (&row[start], &row[end]) {
            (BackupSqlValue::Integer(start), BackupSqlValue::Integer(end)) => {
                Some((u32::try_from(*start), u32::try_from(*end)))
            }
            (BackupSqlValue::Null, BackupSqlValue::Null) => None,
            _ => return Err(DbError::Validation("invalid writing feedback anchor".into())),
        };
        let offsets = offsets.map(|(start, end)| {
            start.and_then(|start| end.map(|end| (start, end)))
        }).transpose().map_err(|_| DbError::Validation("invalid writing feedback offsets".into()))?;
        crate::writing::feedback_entries::validate_saved_feedback_entry(original, id, kind, body, offsets)?;
    }
    Ok(())
}

fn validate_writing_simulations(
    simulations: &BackupTable,
    attempts: &BackupTable,
    drafts: &BackupTable,
) -> DbResult<()> {
    let attempt_id = column_index(attempts, "id")?;
    let activity = column_index(attempts, "activity")?;
    let attempt_mode = column_index(attempts, "mode")?;
    let task_type = column_index(attempts, "task_type")?;
    let asset_id = column_index(attempts, "asset_id")?;
    let attempt_submitted = column_index(attempts, "submitted_at")?;
    let attempt_status = column_index(attempts, "status")?;
    let attempt_content = column_index(attempts, "content_text")?;
    let attempt_rows: HashMap<&str, &[BackupSqlValue]> = attempts
        .rows
        .iter()
        .filter_map(|row| match &row[attempt_id] {
            BackupSqlValue::Text(id) => Some((id.as_str(), row.as_slice())),
            _ => None,
        })
        .collect();
    let draft_attempt_id = column_index(drafts, "attempt_id")?;
    let draft_content = column_index(drafts, "content_text")?;
    let draft_rows: HashMap<&str, &BackupSqlValue> = drafts
        .rows
        .iter()
        .filter_map(|row| match &row[draft_attempt_id] {
            BackupSqlValue::Text(id) => Some((id.as_str(), &row[draft_content])),
            _ => None,
        })
        .collect();
    let started = column_index(simulations, "started_at")?;
    let deadline = column_index(simulations, "deadline_at")?;
    let submitted = column_index(simulations, "submitted_at")?;
    let submitted_by = column_index(simulations, "submitted_by")?;
    let slots = [
        (
            "task1",
            column_index(simulations, "task1_attempt_id")?,
            column_index(simulations, "task1_topic_id")?,
        ),
        (
            "task2",
            column_index(simulations, "task2_attempt_id")?,
            column_index(simulations, "task2_topic_id")?,
        ),
    ];
    let invalid = || {
        DbError::Validation(
            "backup writing simulation has invalid time or attempt ownership".into(),
        )
    };
    let mut seen = HashSet::new();
    for row in &simulations.rows {
        let (BackupSqlValue::Text(start_text), BackupSqlValue::Text(deadline_text)) =
            (&row[started], &row[deadline])
        else {
            return Err(invalid());
        };
        let start = parse_simulation_backup_timestamp(start_text)?;
        let finish = parse_simulation_backup_timestamp(deadline_text)?;
        if start.checked_add_signed(chrono::Duration::hours(1)) != Some(finish) {
            return Err(invalid());
        }
        let frozen = match (&row[submitted], &row[submitted_by]) {
            (BackupSqlValue::Null, BackupSqlValue::Null) => false,
            (BackupSqlValue::Text(end_text), BackupSqlValue::Text(reason)) => {
                let end = parse_simulation_backup_timestamp(end_text)?;
                if !(reason == "timeout" && end == finish
                    || reason == "manual" && end >= start && end < finish)
                {
                    return Err(invalid());
                }
                true
            }
            _ => return Err(invalid()),
        };
        let mut present = 0;
        for (task, child, topic) in slots {
            let id = match &row[child] {
                BackupSqlValue::Text(id) => id,
                BackupSqlValue::Null if frozen => continue,
                _ => return Err(invalid()),
            };
            let attempt = attempt_rows.get(id.as_str()).ok_or_else(invalid)?;
            let draft_body = draft_rows.get(id.as_str()).ok_or_else(invalid)?;
            let is_open = matches!(&attempt[attempt_status], BackupSqlValue::Text(status)
                if status == "draft" || status == "active");
            if !seen.insert(id.as_str())
                || !matches!(&attempt[activity], BackupSqlValue::Text(value) if value == "writing")
                || !matches!(&attempt[attempt_mode], BackupSqlValue::Text(value) if value == "bank")
                || !matches!(&attempt[task_type], BackupSqlValue::Text(value) if value == task)
                || !matches!(&row[topic], BackupSqlValue::Text(value) if !value.is_empty())
                || (!matches!(&attempt[asset_id], BackupSqlValue::Null)
                    && attempt[asset_id] != row[topic])
                || attempt[attempt_submitted] != row[submitted]
                || (&attempt[attempt_content] != *draft_body
                    && !(is_open && matches!(&attempt[attempt_content], BackupSqlValue::Null)))
                || is_open == frozen
            {
                return Err(invalid());
            }
            present += 1;
        }
        if present == 0 {
            return Err(invalid());
        }
    }
    Ok(())
}

fn parse_simulation_backup_timestamp(text: &str) -> DbResult<chrono::DateTime<chrono::Utc>> {
    let utc = chrono::DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|time| time.with_timezone(&chrono::Utc))
        .filter(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true) == text);
    utc.ok_or_else(|| DbError::Validation("backup writing simulation timestamp is invalid".into()))
}

fn validate_memory_references(
    tables: &HashMap<&str, &BackupTable>,
    dream_runs: &HashSet<String>,
) -> DbResult<()> {
    let items = tables["memory_items"];
    let mutations = tables["memory_mutations"];
    let memory_ids = text_set(items, "id")?;
    require_optional_refs(items, "supersedes_id", &memory_ids)?;
    require_refs(tables["memory_evidence"], "memory_id", &memory_ids)?;
    require_optional_refs(mutations, "memory_id", &memory_ids)?;
    require_optional_refs(mutations, "run_id", dream_runs)?;
    Ok(())
}

fn require_refs(table: &BackupTable, column: &str, valid: &HashSet<String>) -> DbResult<()> {
    let index = column_index(table, column)?;
    for row in &table.rows {
        match &row[index] {
            BackupSqlValue::Text(value) if valid.contains(value) => {}
            BackupSqlValue::Text(value) => {
                return Err(DbError::Validation(format!(
                    "dangling reference {}.{}={value}",
                    table.name, column
                )))
            }
            _ => {
                return Err(DbError::Validation(format!(
                    "required text reference {}.{} is missing",
                    table.name, column
                )))
            }
        }
    }
    Ok(())
}

fn require_optional_refs(
    table: &BackupTable,
    column: &str,
    valid: &HashSet<String>,
) -> DbResult<()> {
    let index = column_index(table, column)?;
    for row in &table.rows {
        match &row[index] {
            BackupSqlValue::Null => {}
            BackupSqlValue::Text(value) if valid.contains(value) => {}
            BackupSqlValue::Text(value) => {
                return Err(DbError::Validation(format!(
                    "dangling reference {}.{}={value}",
                    table.name, column
                )))
            }
            _ => {
                return Err(DbError::Validation(format!(
                    "optional text reference {}.{} has invalid type",
                    table.name, column
                )))
            }
        }
    }
    Ok(())
}

fn validate_attempt_owner_refs(
    table: &BackupTable,
    suites: &HashSet<String>,
    endless_sessions: &HashSet<String>,
) -> DbResult<()> {
    let mode_index = column_index(table, "mode")?;
    let owner_index = column_index(table, "suite_id")?;
    for row in &table.rows {
        let BackupSqlValue::Text(mode) = &row[mode_index] else {
            return Err(DbError::Validation("attempts.mode must be text".into()));
        };
        let owner = match &row[owner_index] {
            BackupSqlValue::Null => continue,
            BackupSqlValue::Text(owner) => owner,
            _ => {
                return Err(DbError::Validation(
                    "optional text reference attempts.suite_id has invalid type".into(),
                ));
            }
        };
        let valid = match mode.as_str() {
            "suite" => suites.contains(owner),
            "endless" => endless_sessions.contains(owner),
            _ => false,
        };
        if !valid {
            return Err(DbError::Validation(format!(
                "dangling reference attempts.suite_id={owner} for mode {mode}"
            )));
        }
    }
    Ok(())
}

fn validate_mode_idempotency_refs(
    table: &BackupTable,
    attempts: &HashSet<String>,
    suites: &HashSet<String>,
    endless_sessions: &HashSet<String>,
) -> DbResult<()> {
    require_optional_refs(table, "attempt_id", attempts)?;
    let scope_index = column_index(table, "scope")?;
    let entity_index = column_index(table, "entity_id")?;
    for row in &table.rows {
        let (BackupSqlValue::Text(scope), BackupSqlValue::Text(entity)) =
            (&row[scope_index], &row[entity_index])
        else {
            return Err(DbError::Validation(
                "mode_idempotency.scope and entity_id must be text".into(),
            ));
        };
        let owners = match scope.as_str() {
            "suite.create" | "suite.submit" => suites,
            "endless.create" | "endless.submit" => endless_sessions,
            "memorize.create" => attempts,
            // Preserve receipts whose scope has no defined reference contract.
            _ => continue,
        };
        if !owners.contains(entity) {
            return Err(DbError::Validation(format!(
                "dangling reference mode_idempotency.entity_id={entity} for scope {scope}"
            )));
        }
    }
    Ok(())
}

fn text_set(table: &BackupTable, column: &str) -> DbResult<HashSet<String>> {
    let index = column_index(table, column)?;
    let mut values = HashSet::new();
    for row in &table.rows {
        let BackupSqlValue::Text(value) = &row[index] else {
            return Err(DbError::Validation(format!(
                "{}.{} must contain text values",
                table.name, column
            )));
        };
        if !values.insert(value.clone()) {
            return Err(DbError::Validation(format!(
                "duplicate logical id in {}.{}: {}",
                table.name, column, value
            )));
        }
    }
    Ok(values)
}

fn composite_text_set(
    table: &BackupTable,
    first: &str,
    second: &str,
) -> DbResult<HashSet<(String, String)>> {
    let first_index = column_index(table, first)?;
    let second_index = column_index(table, second)?;
    let mut values = HashSet::new();
    for row in &table.rows {
        let (BackupSqlValue::Text(first_value), BackupSqlValue::Text(second_value)) =
            (&row[first_index], &row[second_index])
        else {
            return Err(DbError::Validation(format!(
                "{}.{} and {} must contain text values",
                table.name, first, second
            )));
        };
        values.insert((first_value.clone(), second_value.clone()));
    }
    Ok(values)
}

fn column_index(table: &BackupTable, column: &str) -> DbResult<usize> {
    table
        .columns
        .iter()
        .position(|candidate| candidate == column)
        .ok_or_else(|| {
            DbError::Validation(format!(
                "backup table {} is missing column {column}",
                table.name
            ))
        })
}

fn validate_secret_policy(package: &BackupPackage) -> DbResult<()> {
    for setting in &package.settings {
        reject_secret_setting(&setting.namespace, &setting.key, &setting.value)?;
    }
    if let Some(table) = package
        .database
        .iter()
        .find(|table| table.name == "settings")
    {
        let namespace_index = column_index(table, "namespace")?;
        let key_index = column_index(table, "key")?;
        let value_index = column_index(table, "value_json")?;
        let mut keys = HashSet::new();
        for row in &table.rows {
            let (
                BackupSqlValue::Text(namespace),
                BackupSqlValue::Text(key),
                BackupSqlValue::Text(value_json),
            ) = (&row[namespace_index], &row[key_index], &row[value_index])
            else {
                return Err(DbError::Validation(
                    "backup settings row has invalid SQLite types".into(),
                ));
            };
            if namespace == "secret_refs" {
                return Err(DbError::Validation(
                    "secret references must not be duplicated in the raw settings snapshot".into(),
                ));
            }
            if namespace != LOCAL_ONLY_NAMESPACE && !keys.insert((namespace, key)) {
                return Err(DbError::Validation(format!("duplicate backup setting: {namespace}.{key}")));
            }
            let value = serde_json::from_str(value_json).map_err(|error| {
                DbError::Validation(format!("settings JSON for {namespace}.{key}: {error}"))
            })?;
            reject_secret_setting(namespace, key, &value)?;
        }
    }
    for (table_name, columns) in [
        ("memory_items", &["content"][..]),
        ("memory_mutations", &["reason"][..]),
    ] {
        let Some(table) = package
            .database
            .iter()
            .find(|table| table.name == table_name)
        else {
            continue;
        };
        for column in columns {
            let index = column_index(table, column)?;
            for row in &table.rows {
                if let BackupSqlValue::Text(value) = &row[index] {
                    if looks_like_secret_text(value) {
                        return Err(DbError::Validation(format!(
                            "backup {table_name}.{column} appears to contain plaintext secret material"
                        )));
                    }
                }
            }
        }
    }
    let mut secret_names = HashSet::new();
    for secret in &package.secret_refs {
        if secret.name.trim().is_empty() || secret.ref_id.trim().is_empty() {
            return Err(DbError::Validation(
                "secret reference name/ref_id must not be empty".into(),
            ));
        }
        if looks_like_secret_text(&secret.ref_id) {
            return Err(DbError::Validation(format!(
                "secret reference {} appears to contain plaintext secret material",
                secret.name
            )));
        }
        if !secret_names.insert(&secret.name) {
            return Err(DbError::Validation(format!("duplicate backup secret reference: {}", secret.name)));
        }
    }
    Ok(())
}

fn reject_secret_setting(namespace: &str, key: &str, value: &serde_json::Value) -> DbResult<()> {
    if namespace == crate::NS_AI_SUB && crate::settings::looks_like_secret_payload(namespace, key, value) {
        return Err(DbError::Validation("backup subscription settings contain credential material".into()));
    }
    let key_lower = key.to_ascii_lowercase();
    let known_reference_metadata = key_lower == "secretname" || key_lower == "hassecret";
    let sensitive_key = sensitive_field_name(&key_lower);
    if sensitive_key && !known_reference_metadata {
        return Err(DbError::Validation(format!(
            "backup setting looks like secret material: {namespace}.{key}"
        )));
    }
    if value.as_str().is_some_and(looks_like_secret_text) {
        return Err(DbError::Validation(format!(
            "backup setting contains plaintext secret material: {namespace}.{key}"
        )));
    }
    Ok(())
}

fn reject_json_secret_material(value: &serde_json::Value, location: &str) -> DbResult<()> {
    match value {
        serde_json::Value::Object(object) => {
            for (key, child) in object {
                let key_lower = key.to_ascii_lowercase();
                let metadata_only = key_lower == "secretname" || key_lower == "hassecret";
                if sensitive_field_name(&key_lower) && !metadata_only && !child.is_null() {
                    return Err(DbError::Validation(format!(
                        "backup JSON contains secret-bearing field {key} at {location}"
                    )));
                }
                reject_json_secret_material(child, location)?;
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                reject_json_secret_material(child, location)?;
            }
        }
        serde_json::Value::String(text) if looks_like_secret_text(text) => {
            return Err(DbError::Validation(format!(
                "backup JSON contains plaintext secret material at {location}"
            )))
        }
        _ => {}
    }
    Ok(())
}

fn sensitive_field_name(key_lower: &str) -> bool {
    key_lower.contains("api_key")
        || key_lower.contains("apikey")
        || key_lower.contains("password")
        || key_lower == "secret"
        || key_lower == "token"
        || key_lower == "accesstoken"
        || key_lower == "access_token"
        || key_lower == "authtoken"
        || key_lower == "auth_token"
}

fn looks_like_secret_text(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.starts_with("sk-")
        || trimmed.starts_with("sk_")
        || trimmed.starts_with("AIza")
        || trimmed.starts_with("xoxb-")
        || trimmed.starts_with("xoxp-")
        || trimmed.to_ascii_lowercase().starts_with("bearer ")
}

fn verify_checksum(package: &BackupPackage) -> DbResult<()> {
    if package.manifest.checksum_sha256.is_empty() {
        return Err(DbError::Validation(
            "checksum_sha256 is required".into(),
        ));
    }
    let expected = checksum_package(package)?;
    if package.manifest.checksum_sha256 != expected {
        return Err(DbError::Validation(format!(
            "checksum mismatch: manifest {} computed {}",
            package.manifest.checksum_sha256, expected
        )));
    }
    Ok(())
}

fn checksum_package(package: &BackupPackage) -> DbResult<String> {
    use serde::ser::{SerializeMap, Serializer};

    // Hash the exact format-29/30 JSON representation with an empty checksum.
    // Borrow the large tables and attachments instead of cloning the package.
    let BackupPackage { manifest, attempts, settings, secret_refs, database, chart_files } = package;
    let mut manifest = manifest.clone();
    manifest.checksum_sha256.clear();
    let mut hash = Sha256::new();
    let mut serializer = serde_json::Serializer::new(&mut hash);
    let mut map = serializer.serialize_map(None)?;
    map.serialize_entry("manifest", &manifest)?;
    if !attempts.is_empty() {
        map.serialize_entry("attempts", attempts)?;
    }
    map.serialize_entry("settings", settings)?;
    map.serialize_entry("secretRefs", secret_refs)?;
    if !database.is_empty() {
        map.serialize_entry("database", database)?;
    }
    if !chart_files.is_empty() {
        map.serialize_entry("chartFiles", chart_files)?;
    }
    map.end()?;
    Ok(hex::encode(hash.finalize()))
}

fn quote_identifier(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}


#[cfg(test)]
mod classification_tests {
    use super::*;
    use crate::settings::{
        ai_secret_name, ai_secret_ref_for_config, get_ai_config, get_setting, list_ai_configs,
        put_secret_ref, reconcile_default_ai_config_with_secret_availability, set_default_ai_config,
        upsert_ai_config, upsert_setting,
    };
    use ielts_domain::dto::{AiConfigDto, CredentialSource, SettingEntry};
    use serde_json::json;

    fn latest_schema_tables() -> Vec<String> {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
            .unwrap();
        let rows = stmt.query_map([], |row| row.get::<_, String>(0)).unwrap();
        rows.map(|row| row.unwrap()).collect()
    }

    #[test]
    fn every_table_is_classified_for_backup() {
        let backed_up = CANONICAL_TABLES;
        let excluded: Vec<&str> = BACKUP_EXCLUDED_TABLES.iter().map(|(t, _)| *t).collect();
        let tables = latest_schema_tables();
        let hint = "add the new table to CANONICAL_TABLES (user data) or BACKUP_EXCLUDED_TABLES with a reason";
        for table in &tables {
            let (a, b) = (backed_up.contains(&table.as_str()), excluded.contains(&table.as_str()));
            assert!(a || b, "table `{table}` is unclassified for backup: {hint}");
            assert!(!(a && b), "table `{table}` is both backed up and excluded: remove it from one");
        }
        for table in backed_up.iter().chain(excluded.iter()) {
            assert!(tables.iter().any(|t| t == table), "stale backup entry `{table}` is not in the latest schema: remove it");
        }
    }

    fn migrated_db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        conn
    }

    #[test]
    fn streaming_checksum_matches_the_shipped_serializer() {
        let mut package = create_backup_package(&migrated_db(), "test").unwrap();
        for attached in [false, true] {
            if attached {
                package.chart_files.insert("image".into(), "A+/=".into());
            }
            let mut legacy = package.clone();
            legacy.manifest.checksum_sha256.clear();
            let expected = hex::encode(Sha256::digest(serde_json::to_vec(&legacy).unwrap()));
            assert_eq!(checksum_package(&package).unwrap(), expected);
        }
    }

    #[test]
    fn export_checks_the_exact_serialized_size_before_replacing_an_existing_file() {
        let conn = migrated_db();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("backup.json");
        upsert_setting(&conn, "ui", "large-value", &json!("x".repeat(18_000))).unwrap();
        let package = create_backup_package(&conn, "旧版").unwrap();
        let encoded = serde_json::to_vec(&package).unwrap();
        let length = encoded.len() as u64;
        std::fs::write(&path, b"keep this backup").unwrap();
        let error = write_backup_with_limit(&package, &path, length - 1).unwrap_err();
        assert!(crate::safety::snapshot::is_restore_limit(&error));
        assert_eq!(std::fs::read(&path).unwrap(), b"keep this backup");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
        for limit in [length, length + 1] {
            write_backup_with_limit(&package, &path, limit).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), encoded);
            assert_eq!(read_backup_file(&path).unwrap(), package);
        }
    }

    fn db_with_mirror_setting() -> Connection {
        let conn = migrated_db();
        upsert_setting(&conn, "backup", "mirror_dir", &serde_json::json!("D:/mirror")).unwrap();
        conn
    }

    fn has_mirror_setting(conn: &Connection) -> bool {
        list_settings(conn, Some("backup")).unwrap().iter().any(|s| s.key == "mirror_dir")
    }

    #[test]
    fn export_never_carries_the_backup_namespace() {
        let conn = db_with_mirror_setting();
        let package = create_backup_package(&conn, "test").unwrap();
        assert!(package.settings.iter().all(|s| s.namespace != "backup"));
        let table = package.database.iter().find(|t| t.name == "settings").unwrap();
        let index = table.columns.iter().position(|c| c == "namespace").unwrap();
        assert!(table.rows.iter().all(|row| !matches!(&row[index], BackupSqlValue::Text(ns) if ns == "backup")));
    }

    #[test]
    fn restore_ignores_a_backup_namespace_setting_and_keeps_the_local_one() {
        let source = db_with_mirror_setting();
        let mut package = create_backup_package(&source, "test").unwrap();
        // Craft a package that does carry the foreign setting, consistently.
        let foreign = SettingEntry {
            namespace: "backup".into(),
            key: "mirror_dir".into(),
            value: serde_json::json!("E:/elsewhere"),
            updated_at: "2026-01-01T00:00:00Z".into(),
        };
        let table = package.database.iter_mut().find(|t| t.name == "settings").unwrap();
        let row = table
            .columns
            .iter()
            .map(|column| match column.as_str() {
                "namespace" => BackupSqlValue::Text("backup".into()),
                "key" => BackupSqlValue::Text("mirror_dir".into()),
                "value_json" => BackupSqlValue::Text("\"E:/elsewhere\"".into()),
                "updated_at" => BackupSqlValue::Text(foreign.updated_at.clone()),
                _ => BackupSqlValue::Null,
            })
            .collect();
        table.rows.push(row);
        package.settings.push(foreign);
        package.manifest.settings_count += 1;
        package.manifest.row_count += 1;
        package.manifest.checksum_sha256 = checksum_package(&package).unwrap();

        let mut target = Connection::open_in_memory().unwrap();
        crate::migrate(&mut target).unwrap();
        let report = import_backup(&target, &package, false).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        assert!(!has_mirror_setting(&target));

        let local = db_with_mirror_setting();
        let report = import_backup(&local, &package, false).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        let kept = list_settings(&local, Some("backup")).unwrap();
        assert_eq!(kept[0].value, serde_json::json!("D:/mirror"));
    }

    fn config(id: &str, credential: CredentialSource, base_url: &str) -> AiConfigDto {
        AiConfigDto {
            id: id.into(),
            config_name: id.into(),
            provider: "custom".into(),
            protocol: Default::default(),
            credential,
            base_url: base_url.into(),
            default_model: "test-model".into(),
            is_default: false,
            is_enabled: true,
            has_secret: false,
        }
    }

    fn subscription(account_id: &str, plugin_id: &str) -> CredentialSource {
        CredentialSource::Subscription { account_id: account_id.into(), plugin_id: plugin_id.into() }
    }

    fn save_account(conn: &Connection, id: &str, email: &str) -> SettingEntry {
        upsert_setting(conn, NS_AI_SUB, &format!("account:{id}"), &json!({
            "id": id, "plugin_id": "codex", "email": email, "plan": "plus",
            "chatgpt_account_id": id, "created_at": "2026-01-01T00:00:00Z",
            "last_refresh": "2026-01-01T00:00:00Z", "status": "active"
        })).unwrap()
    }

    #[test]
    fn restore_of_package_without_credentials_keeps_local_account_and_key() {
        let source = migrated_db();
        upsert_setting(&source, "ui", "theme", &json!("from-package")).unwrap();
        let package = create_backup_package(&source, "before-login").unwrap();
        assert!(package.secret_refs.is_empty());

        let target = migrated_db();
        let account = save_account(&target, "local-account", "local@example.test");
        let linked = config("local-config", subscription("local-account", "codex"), "https://local.test");
        let unrelated = config("unrelated", subscription("local-account", "other"), "https://local.test");
        let api = config("local-api", CredentialSource::ApiKey, "https://local.test");
        for config in [&linked, &unrelated, &api] {
            upsert_ai_config(&target, config).unwrap();
        }
        let reference = put_secret_ref(&target, &ai_secret_name(&api.id), "kv:local:current").unwrap();
        upsert_setting(&target, NS_AI, "timeoutSeconds", &json!(90)).unwrap();

        let report = import_backup(&target, &package, false).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        assert_eq!(report.secret_refs_imported, 0);
        assert_eq!(get_setting(&target, NS_AI_SUB, &account.key).unwrap(), Some(account));
        assert_eq!(get_ai_config(&target, &linked.id).unwrap(), Some(linked));
        assert_eq!(get_ai_config(&target, &api.id).unwrap(), Some(api.clone()));
        assert_eq!(ai_secret_ref_for_config(&target, &api.id).unwrap(), Some(reference));
        assert!(get_ai_config(&target, &unrelated.id).unwrap().is_none());
        assert!(get_setting(&target, NS_AI, "timeoutSeconds").unwrap().is_none());
        assert_eq!(get_setting(&target, "ui", "theme").unwrap().unwrap().value, json!("from-package"));
    }

    #[test]
    fn restore_keeps_local_credential_bindings_and_restores_the_rest_of_the_package() {
        let source = migrated_db();
        let target = migrated_db();
        let local_account = save_account(&target, "shared-account", "local@example.test");
        save_account(&source, "shared-account", "from-backup@example.test");
        let foreign_account = save_account(&source, "foreign-account", "foreign@example.test");
        let cache_key = "models:shared-account";
        let local_models = upsert_setting(&target, NS_AI_SUB, cache_key, &json!(["local"])).unwrap();
        upsert_setting(&source, NS_AI_SUB, cache_key, &json!(["old"])).unwrap();
        let linked_local = config("shared-config", subscription("shared-account", "codex"), "https://local.test");
        let linked_incoming = config("shared-config", subscription("shared-account", "codex"), "https://old.test");
        let borrowed_subscription = config("borrowed-subscription", subscription("shared-account", "codex"), "https://old.test");
        let linked_foreign = config("foreign-config", subscription("foreign-account", "codex"), "https://foreign.test");

        let api_incoming = config("shared-api", CredentialSource::ApiKey, "https://old.test");
        let mut api_local = config("shared-api", CredentialSource::ApiKey, "https://local.test");
        api_local.protocol = ielts_domain::dto::WireProtocol::OpenAiResponses;
        let portable = config("portable", CredentialSource::ApiKey, "https://portable.test");
        let orphan = config("orphan", CredentialSource::ApiKey, "https://old.test");
        let alias = config("alias", CredentialSource::ApiKey, "https://old.test");
        for config in [&linked_incoming, &borrowed_subscription, &linked_foreign, &api_incoming, &portable, &orphan, &alias] {
            upsert_ai_config(&source, config).unwrap();
        }
        for config in [&linked_local, &api_local] {
            upsert_ai_config(&target, config).unwrap();
        }
        let current_ref = put_secret_ref(&target, &ai_secret_name(&api_local.id), "kv:shared:current").unwrap();
        let orphan_ref = put_secret_ref(&target, &ai_secret_name(&orphan.id), "kv:orphan:current").unwrap();
        put_secret_ref(&source, &ai_secret_name(&api_incoming.id), "kv:shared:old").unwrap();
        put_secret_ref(&source, &ai_secret_name(&alias.id), &current_ref.ref_id).unwrap();
        let portable_ref = put_secret_ref(&source, &ai_secret_name(&portable.id), "kv:portable:backup").unwrap();
        let incoming_default = list_ai_configs(&source).unwrap().into_iter()
            .find(|config| config.id == portable.id).unwrap();
        set_default_ai_config(&source, Some(&incoming_default)).unwrap();
        let local_default = list_ai_configs(&target).unwrap().into_iter()
            .find(|config| config.id == linked_local.id).unwrap();
        set_default_ai_config(&target, Some(&local_default)).unwrap();
        let mut package = create_backup_package(&source, "with-credentials").unwrap();
        package.database.iter_mut().find(|table| table.name == "settings").unwrap().rows.reverse();
        package.manifest.checksum_sha256 = checksum_package(&package).unwrap();

        let before = create_backup_package(&target, "before").unwrap();
        let preview = import_backup(&target, &package, true).unwrap();
        assert!(preview.ok, "{:?}", preview.errors);
        assert_eq!(preview.secret_refs_imported, 3);
        let after_preview = create_backup_package(&target, "after-preview").unwrap();
        assert_eq!(after_preview.database, before.database);
        assert_eq!(after_preview.secret_refs, before.secret_refs);

        let report = import_backup(&target, &package, false).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        assert_eq!(report.secret_refs_imported, preview.secret_refs_imported);
        assert_eq!(get_setting(&target, NS_AI_SUB, &local_account.key).unwrap(), Some(local_account));
        assert_eq!(get_setting(&target, NS_AI_SUB, &foreign_account.key).unwrap(), Some(foreign_account));
        assert_eq!(get_setting(&target, NS_AI_SUB, cache_key).unwrap(), Some(local_models));
        assert_eq!(get_ai_config(&target, &linked_local.id).unwrap(), Some(linked_local));
        assert!(get_ai_config(&target, &borrowed_subscription.id).unwrap().is_none());
        assert_eq!(get_ai_config(&target, &linked_foreign.id).unwrap(), Some(linked_foreign));
        assert_eq!(get_ai_config(&target, &api_local.id).unwrap(), Some(api_local.clone()));
        assert_eq!(ai_secret_ref_for_config(&target, &api_local.id).unwrap(), Some(current_ref.clone()));
        assert!(get_ai_config(&target, &orphan.id).unwrap().is_none());
        assert_eq!(ai_secret_ref_for_config(&target, &orphan.id).unwrap(), Some(orphan_ref));
        assert_eq!(get_ai_config(&target, &alias.id).unwrap(), Some(alias.clone()));
        assert!(ai_secret_ref_for_config(&target, &alias.id).unwrap().is_none());
        assert_eq!(get_ai_config(&target, &portable.id).unwrap(), Some(portable.clone()));
        assert_eq!(ai_secret_ref_for_config(&target, &portable.id).unwrap(), Some(portable_ref.clone()));

        let default = reconcile_default_ai_config_with_secret_availability(&target, |reference| {
            reference.ref_id == current_ref.ref_id || reference.ref_id == portable_ref.ref_id
        }).unwrap().unwrap();
        assert_eq!(default.id, portable.id);
    }

    #[test]
    fn restore_cannot_default_to_a_foreign_config_bound_to_a_local_subscription() {
        let source = migrated_db();
        let target = migrated_db();
        save_account(&source, "shared-account", "backup@example.test");
        save_account(&target, "shared-account", "local@example.test");
        let borrowed = config("borrowed-default", subscription("shared-account", "codex"), "https://backup.test");
        let local = config("local-config", subscription("shared-account", "codex"), "https://local.test");
        upsert_ai_config(&source, &borrowed).unwrap();
        upsert_ai_config(&target, &local).unwrap();
        let source_default = list_ai_configs(&source).unwrap().pop().unwrap();
        set_default_ai_config(&source, Some(&source_default)).unwrap();
        let package = create_backup_package(&source, "with-borrowed-default").unwrap();

        let report = import_backup(&target, &package, false).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        assert!(get_ai_config(&target, &borrowed.id).unwrap().is_none());
        let selected = reconcile_default_ai_config_with_secret_availability(&target, |_| false)
            .unwrap().unwrap();
        assert_eq!(selected.id, local.id);
    }
}
