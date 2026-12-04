fn assert_chart_snapshot_added(conn: &Connection, mut expected: Vec<String>) {
    let prompt_snapshot = expected.iter().position(|name| name == "prompt_snapshot").unwrap();
    expected.insert(prompt_snapshot + 1, "chart_facts_snapshot".into());
    assert_eq!(column_names(conn, "attempts"), expected);
    let not_null: bool = conn.query_row(
        "SELECT \"notnull\" FROM pragma_table_info('attempts') WHERE name = 'chart_facts_snapshot'",
        [],
        |row| row.get(0),
    ).unwrap();
    assert!(!not_null);
    let populated: i64 = conn.query_row(
        "SELECT COUNT(*) FROM attempts WHERE chart_facts_snapshot IS NOT NULL",
        [],
        |row| row.get(0),
    ).unwrap();
    assert_eq!(populated, 0);
}
