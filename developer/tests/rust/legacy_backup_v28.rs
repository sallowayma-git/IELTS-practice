use super::*;
use crate::backup::{build_backup_package, checksum_package, import_backup, validate_backup};
use ielts_domain::{WRITING_TASK1_SCORING, WRITING_TASK2_SCORING};

fn legacy_export(schema: i64, has_chart_image: bool) -> BackupPackage {
    let mut source = Connection::open_in_memory().unwrap();
    migrate_through(&mut source, schema).unwrap();
    if schema == 2 && !has_chart_image {
        source.execute_batch("ALTER TABLE attempts DROP COLUMN chart_image_snapshot").unwrap();
    }
    source.execute_batch(r#"
        INSERT INTO attempts (id, activity, mode, status, started_at, content_text,
                              schema_version, created_at, updated_at, task_type)
        VALUES ('essay', 'writing', 'freeform', 'completed', '2026-11-01', 'An existing essay.',
                2, '2026-11-01', '2026-11-02', 'task2');
        INSERT INTO writing_evaluations (id, attempt_id, status, stage, rubric_version,
                                         prompt_version, result_json, updated_at)
        VALUES ('score', 'essay', 'completed', 'finalizing', 'rubric', 'old-scoring', '{}', '2026-11-02');
        INSERT INTO coach_threads (id, attempt_id, status, created_at, updated_at)
        VALUES ('coach', 'essay', 'active', '2026-11-01', '2026-11-02');
        INSERT INTO coach_messages (id, thread_id, role, content, status, created_at, sequence)
        VALUES ('reply', 'coach', 'assistant', 'Keep this evidence.', 'completed', '2026-11-02', 1);
        INSERT INTO vocabulary_items (id, term, normalized_term, source_attempt_id, created_at, updated_at)
        VALUES ('word', 'evidence', 'evidence', 'essay', '2026-11-01', '2026-11-02');
        INSERT INTO vocabulary_review_state (item_id, list_id, repetitions, due_at)
        VALUES ('word', 'reading', 4, '2026-12-01');
        INSERT INTO settings (namespace, key, value_json, updated_at)
        VALUES ('app', 'locale', '"zh-CN"', '2026-11-02');
        INSERT INTO writing_prompts (id, task_type, version, body, is_active, created_at, updated_at)
        VALUES ('current-1', 'task1', 'old-1', 'Check chart details.', 1, '2026-11-01', '2026-11-02'),
               ('retired', 'task2', 'retired-2', 'Keep my archived prompt.', 0, '2026-11-01', '2026-11-02');
    "#).unwrap();
    source.execute(
        "INSERT INTO writing_prompts (id, task_type, version, body, is_active, created_at, updated_at)
         VALUES ('current-2', 'task2', 'old-2', ?1, 1, '2026-11-01', '2026-11-02')",
        ["保".repeat(8_100)],
    ).unwrap();
    if schema == 2 {
        source.execute("UPDATE attempts SET chart_facts_snapshot = 'Snapshot' WHERE id = 'essay'", []).unwrap();
    }
    // The base revision used this schema, allowlist and exporter/checksum
    // algorithm. Serialize the complete package as the base release did.
    let export = build_backup_package(&source, "base-release", FORMAT, TABLES).unwrap();
    serde_json::from_slice(&serde_json::to_vec_pretty(&export).unwrap()).unwrap()
}

#[test]
fn real_schema_two_export_restores_to_current_and_can_be_exported_again() {
    let export = legacy_export(2, true);
    assert_eq!((export.manifest.schema_version, export.manifest.database_schema_version), (28, 2));
    assert!(export.database.iter().any(|table| table.name == "writing_prompts" && table.rows.len() == 3));

    let mut target = Connection::open_in_memory().unwrap();
    migrate(&mut target).unwrap();
    let before = create_backup_package(&target, "before").unwrap().database;
    let preview = import_backup(&target, &export, true).unwrap();
    assert!(preview.ok, "{:?}", preview.errors);
    assert_eq!(preview.delta.unwrap().incoming.coach_messages, 1);
    assert_eq!(create_backup_package(&target, "preview").unwrap().database, before);

    let applied = import_backup(&target, &export, false).unwrap();
    assert!(applied.ok, "{:?}", applied.errors);
    let reexport = create_backup_package(&target, "current").unwrap();
    for old_table in export.database.iter().filter(|table| table.name != "writing_prompts") {
        assert_eq!(reexport.database.iter().find(|table| table.name == old_table.name), Some(old_table));
    }
    assert_eq!(crate::prompt_profile_item_get(&target, WRITING_TASK1_SCORING).unwrap(), "Check chart details.");
    assert_eq!(crate::prompt_profile_item_get(&target, WRITING_TASK2_SCORING).unwrap(), "保".repeat(8_100));
    let archived: String = target.query_row(
        "SELECT body FROM prompt_profile_items JOIN prompt_profiles ON id = profile_id WHERE is_active = 0",
        [], |row| row.get(0)
    ).unwrap();
    assert_eq!(archived, "Keep my archived prompt.");
}

#[test]
fn historical_chart_layouts_remain_importable() {
    for schema in [1, 2] {
        let export = legacy_export(schema, false);
        let mut target = Connection::open_in_memory().unwrap();
        migrate(&mut target).unwrap();
        let applied = import_backup(&target, &export, false).unwrap();
        assert!(applied.ok, "schema {schema}: {:?}", applied.errors);
        let (facts, image): (Option<String>, Option<String>) = target.query_row(
            "SELECT chart_facts_snapshot, chart_image_snapshot FROM attempts WHERE id = 'essay'",
            [], |row| Ok((row.get(0)?, row.get(1)?))
        ).unwrap();
        assert_eq!(facts.as_deref(), (schema == 2).then_some("Snapshot"));
        assert_eq!(image, None);
    }
}

#[test]
fn malformed_original_export_is_rejected_before_touching_the_target() {
    use ielts_domain::dto::BackupSqlValue;

    let export = legacy_export(2, true);
    let mut target = Connection::open_in_memory().unwrap();
    migrate(&mut target).unwrap();
    let before = create_backup_package(&target, "before").unwrap().database;
    let check = |package: &BackupPackage, reason: &str| {
        let error = validate_backup(package).unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
        let report = import_backup(&target, package, false).unwrap();
        assert!(!report.ok);
        assert_eq!(create_backup_package(&target, "after").unwrap().database, before);
    };

    let mut broken = export.clone();
    broken.manifest.row_count += 1;
    check(&broken, "checksum mismatch");

    let mut wrong_version = export.clone();
    wrong_version.manifest.database_schema_version = crate::latest_version() as u32;
    wrong_version.manifest.checksum_sha256 = checksum_package(&wrong_version).unwrap();
    check(&wrong_version, "unsupported backup database schema");

    let mut malformed = export.clone();
    let settings = malformed.database.iter_mut().find(|table| table.name == "settings").unwrap();
    settings.rows[0].clear();
    malformed.manifest.checksum_sha256 = checksum_package(&malformed).unwrap();
    check(&malformed, "wrong width");

    let mut credential = export.clone();
    let settings = credential.database.iter_mut().find(|table| table.name == "settings").unwrap();
    settings.rows[0][2] = BackupSqlValue::Text(r#""sk-original-fixture""#.into());
    credential.manifest.checksum_sha256 = checksum_package(&credential).unwrap();
    check(&credential, "plaintext secret material");
}
