#[test]
fn lexical_ipc_reuses_cached_result_without_vault_or_provider_and_rejects_remote_origins() {
    use serde_json::json;

    let directory = tempfile::tempdir().unwrap();
    let attempt_id = "attempt-cached-lexical";
    let lexical = json!({"source":"bank_only","synonyms":[],"upgrades":[],"topics":[]});
    let db = test_db(directory.path());
    db.with_conn(|conn| {
        let stamp = "2026-01-01T00:00:00Z";
        conn.execute(
            "INSERT INTO attempts (id, activity, mode, status, started_at, schema_version,
                created_at, updated_at) VALUES (?1,'writing','freeform','completed',?2,1,?2,?2)",
            rusqlite::params![attempt_id, stamp],
        )?;
        let result = json!({
            "schemaVersion":5, "id":"cached-lexical-evaluation", "status":"completed", "stage":"finalizing",
            "score":{"overall":6,"taskResponse":6,"coherence":6,"lexical":6,"grammar":6},
            "lexical":lexical
        });
        conn.execute(
            "INSERT INTO writing_evaluations (id,attempt_id,status,stage,rubric_version,
                prompt_version,result_json,updated_at)
             VALUES ('cached-lexical-evaluation',?1,'completed','finalizing','rubric-v2',
                'builtin-rubric-v2',?2,?3)",
            rusqlite::params![attempt_id, result.to_string(), stamp],
        )?;
        Ok(())
    })
    .unwrap();
    let args = || InvokeBody::Json(json!({"attemptId": attempt_id}));
    let first = invoke_with_db("writing_generate_lexical", args(), "main", LOCAL_ORIGIN, db)
        .expect("cached local lexical analysis does not need AppVault");
    let second = invoke_with_db(
        "writing_generate_lexical",
        args(),
        "main",
        LOCAL_ORIGIN,
        test_db(directory.path()),
    )
    .expect("repeat cached local lexical analysis");
    assert_eq!(first["ok"], true);
    assert_eq!(first["data"], lexical);
    assert_eq!(second, first);

    for label in ["main", "idictation-product"] {
        let error = invoke_at(
            "writing_generate_lexical",
            args(),
            label,
            "https://www.idictation.cn/main/book",
        )
        .unwrap_err();
        assert!(error.contains("not allowed"), "{error}");
    }
}
