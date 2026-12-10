use super::*;
use crate::backup::{checksum_package, import_backup, validate_backup};
use ielts_domain::dto::BackupSqlValue;

fn base_export() -> BackupPackage {
    // Synthetic records materialized with the 689d8e47 baseline and schema-2
    // chart SQL, serialized according to the format-28 exporter at that commit.
    serde_json::from_str(include_str!(
        "../fixtures/backup-format-28-schema-2.synthetic.json"
    ))
    .unwrap()
}

fn current_database() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    initialize_schema(&mut conn).unwrap();
    conn
}

#[test]
fn base_export_restores_into_the_single_current_baseline() {
    let old = base_export();
    assert_eq!(old.manifest.schema_version, 28);
    assert_eq!(old.manifest.database_schema_version, 2);
    let conn = current_database();
    let before = create_backup_package(&conn, "test").unwrap().database;

    let preview = import_backup(&conn, &old, true).unwrap();
    assert!(preview.ok, "{:?}", preview.errors);
    let incoming = preview.delta.unwrap().incoming;
    assert_eq!(
        (incoming.attempts, incoming.essays, incoming.coach_messages),
        (2, 1, 1)
    );
    assert_eq!(
        create_backup_package(&conn, "test").unwrap().database,
        before
    );

    let restored = import_backup(&conn, &old, false).unwrap();
    assert!(restored.ok, "{:?}", restored.errors);
    let exported = create_backup_package(&conn, "test").unwrap();
    assert_eq!(exported.manifest.schema_version, 29);
    assert_eq!(
        exported.manifest.database_schema_version as i64,
        crate::latest_version()
    );
    for table in old
        .database
        .iter()
        .filter(|table| table.name != "writing_prompts")
    {
        assert_eq!(
            exported
                .database
                .iter()
                .find(|current| current.name == table.name),
            Some(table)
        );
    }
    assert_eq!(
        crate::prompt_profile_item_get(&conn, WRITING_TASK1_SCORING).unwrap(),
        "Check chart details."
    );
    assert_eq!(
        crate::prompt_profile_item_get(&conn, WRITING_TASK2_SCORING).unwrap(),
        "Explain linked evidence."
    );
    let archive: String = conn.query_row(
        "SELECT i.body FROM prompt_profile_items i JOIN prompt_profiles p ON i.profile_id = p.id
         WHERE p.is_active = 0 AND i.point_id = ?1",
        [WRITING_TASK2_SCORING], |row| row.get(0),
    ).unwrap();
    assert_eq!(archive, "Keep my archived prompt.");
}

#[test]
fn legacy_backup_validation_leaves_the_target_untouched() {
    let conn = current_database();
    let before = create_backup_package(&conn, "test").unwrap().database;
    let mut old = base_export();
    old.manifest.row_count += 1;
    assert!(validate_backup(&old)
        .unwrap_err()
        .to_string()
        .contains("checksum mismatch"));
    assert!(!import_backup(&conn, &old, false).unwrap().ok);
    assert_eq!(
        create_backup_package(&conn, "test").unwrap().database,
        before
    );

    let mut old = base_export();
    let prompts = old
        .database
        .iter_mut()
        .find(|table| table.name == "writing_prompts")
        .unwrap();
    prompts.rows[2][4] = BackupSqlValue::Integer(1);
    old.manifest.checksum_sha256 = checksum_package(&old).unwrap();
    assert!(!import_backup(&conn, &old, false).unwrap().ok);
    assert_eq!(
        create_backup_package(&conn, "test").unwrap().database,
        before
    );
}

#[test]
fn inactive_legacy_guidance_stays_archived_after_a_new_save() {
    let mut old = base_export();
    let prompts = old
        .database
        .iter_mut()
        .find(|table| table.name == "writing_prompts")
        .unwrap();
    for row in &mut prompts.rows {
        row[4] = BackupSqlValue::Integer(0);
    }
    prompts.rows[1][3] = BackupSqlValue::Text("证".repeat(8_001));
    old.manifest.checksum_sha256 = checksum_package(&old).unwrap();
    let conn = current_database();
    let restored = import_backup(&conn, &old, false).unwrap();
    assert!(restored.ok, "{:?}", restored.errors);
    crate::prompt_profile_item_save(&conn, WRITING_TASK1_SCORING, "New guidance.").unwrap();
    assert!(crate::prompt_profile_item_get(&conn, WRITING_TASK2_SCORING)
        .unwrap()
        .is_empty());
    let archived: String = conn.query_row(
        "SELECT body FROM prompt_profile_items WHERE profile_id = 'legacy-writing:prompt:current-2'",
        [], |row| row.get(0),
    ).unwrap();
    assert_eq!(archived, "证".repeat(8_001));
    create_backup_package(&conn, "test").unwrap();
}
