fn assert_chart_snapshot_added(conn: &Connection, mut expected: Vec<String>) {
    let prompt_snapshot = expected
        .iter()
        .position(|name| name == "prompt_snapshot")
        .unwrap();
    expected.splice(
        prompt_snapshot + 1..prompt_snapshot + 1,
        ["chart_facts_snapshot".into(), "chart_image_snapshot".into()],
    );
    assert_eq!(column_names(conn, "attempts"), expected);
    for column in ["chart_facts_snapshot", "chart_image_snapshot"] {
        let not_null: bool = conn
            .query_row(
                r#"SELECT "notnull" FROM pragma_table_info('attempts') WHERE name = ?1"#,
                [column],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!not_null, "{column} must be nullable");
    }
    let populated: i64 = conn.query_row(
        "SELECT COUNT(*) FROM attempts WHERE chart_facts_snapshot IS NOT NULL OR chart_image_snapshot IS NOT NULL",
        [],
        |row| row.get(0),
    ).unwrap();
    assert_eq!(populated, 0);
}
