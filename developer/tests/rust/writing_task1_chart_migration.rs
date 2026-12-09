#[test]
fn chart_migration_preserves_baseline_attempts_and_backups() {
    let mut existing = fresh();
    assert_eq!(apply_pending(&mut existing, &MIGRATIONS[..1]).unwrap(), [1]);
    existing.execute(
        "INSERT INTO attempts
         (id, activity, mode, status, started_at, content_text, schema_version, created_at, updated_at)
         VALUES ('chart-baseline', 'writing', 'freeform', 'draft', '2026-11-01',
                 'Existing essay', 1, '2026-11-01', '2026-11-01')",
        [],
    ).unwrap();
    let backup = crate::backup::create_backup_package(&existing, "baseline").unwrap();
    assert_eq!(backup.manifest.database_schema_version, 1);
    assert_eq!(migrate(&mut existing).unwrap(), [2]);

    let mut restored = fresh();
    migrate(&mut restored).unwrap();
    let report = crate::backup::import_backup(&restored, &backup, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    for conn in [&existing, &restored] {
        let row: (String, Option<String>, Option<String>) = conn.query_row(
            "SELECT content_text, chart_facts_snapshot, chart_image_snapshot
             FROM attempts WHERE id = 'chart-baseline'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(row, ("Existing essay".into(), None, None));
        let nullable: bool = conn.query_row(
            r#"SELECT "notnull" = 0 FROM pragma_table_info('writing_topics') WHERE name = 'chart_facts'"#,
            [],
            |row| row.get(0),
        ).unwrap();
        assert!(nullable);
    }
}
