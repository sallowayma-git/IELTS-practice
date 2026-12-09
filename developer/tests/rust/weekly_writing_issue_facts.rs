fn weekly_test_annotation(kind: &str, polarity: &str, severity: &str) -> serde_json::Value {
    serde_json::json!({
        "id": 1, "quote": "A retry", "start": 0, "end": 7, "kind": kind,
        "polarity": polarity, "severity": severity, "note": "Revision note"
    })
}

fn update_weekly_test_annotations(
    conn: &rusqlite::Connection,
    id: &str,
    annotations: serde_json::Value,
) {
    let mut value = conn
        .query_row(
            "SELECT result_json FROM writing_evaluations WHERE id = ?1",
            [id],
            |row| row.get::<_, String>(0),
        )
        .map(|json| serde_json::from_str::<serde_json::Value>(&json).unwrap())
        .unwrap();
    value["feedback"] = serde_json::json!({"annotations": annotations});
    conn.execute(
        "UPDATE writing_evaluations SET result_json = ?1 WHERE id = ?2",
        [&value.to_string(), id],
    )
    .unwrap();
}
