#[test]
fn chart_migration_preserves_baseline_attempts() {
    let mut existing = fresh();
    assert_eq!(apply_pending(&mut existing, &MIGRATIONS[..1]).unwrap(), [1]);
    existing.execute(
        "INSERT INTO attempts
         (id, activity, mode, status, started_at, content_text, schema_version, created_at, updated_at)
         VALUES ('chart-baseline', 'writing', 'freeform', 'draft', '2026-11-01',
                 'Existing essay', 1, '2026-11-01', '2026-11-01')",
        [],
    ).unwrap();
    assert_eq!(migrate(&mut existing).unwrap(), (2..=latest_version()).collect::<Vec<_>>());
    for conn in [&existing] {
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
