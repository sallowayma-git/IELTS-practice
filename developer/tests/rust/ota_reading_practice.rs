#[test]
fn same_version_repair_after_fallback_rebinds_download_only_history_across_restart() {
    for interrupted in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::app::state::test_support::test_db(temp.path());
        let store = ContentStore::new(temp.path().join("content"));
        let bundle = temp.path().join("bundle");
        let old = store.version_dir("reading", 2);
        let repair = old.with_file_name("2-repair-1");
        let app = Version::new(1, 0, 0);
        reading_fixture(&bundle, 1, &["a"]);
        reading_fixture_with_answer(&old, 2, &["a", "b"], "FALSE");
        seed_slot(&db, "reading", &old, ReadingPackImport::Startup).unwrap();
        store.activate("reading", 2, "verified").unwrap();
        let fingerprint = db.with_conn(|conn| {
            let fingerprint = ielts_db::get_practice_asset(conn, "b")?.fingerprint;
            conn.execute(
                "INSERT INTO attempts (id, activity, asset_id, mode, status, started_at,
                 schema_version, created_at, updated_at, submitted_asset_fingerprint)
                 VALUES ('history-b', 'reading', 'b', 'single', 'completed', 't', 2, 't', 't', ?1)",
                [&fingerprint],
            )?;
            Ok(fingerprint)
        }).unwrap();
        if interrupted {
            store.deactivate("reading").unwrap();
        } else {
            std::fs::write(old.join("manifest.json"), b"broken").unwrap();
        }
        seed_content_slot(&store, &db, "reading", &bundle, &app).unwrap();
        assert_eq!(store.resolve("reading", &bundle, &app).version, 1);
        let fallback = reading_rows(&db);
        assert_eq!(Path::new(&fallback[1].1), old.join("b.json"));
        assert!(old.join("b.json").is_file());
        reading_fixture_with_answer(&repair, 2, &["a", "b"], "FALSE");
        if interrupted {
            // Crash after marker publication, before SQLite can switch paths.
            store.activate_and_apply("reading", 2, "verified", &repair, || Ok(())).unwrap();
            assert_eq!(reading_rows(&db), fallback);
        } else {
            activate_prepared_pack(&store, &db, "reading", 2, "verified", &repair, &bundle).unwrap();
        }
        drop(db);
        let db = crate::app::state::test_support::test_db(temp.path());
        seed_content_slot(&store, &db, "reading", &bundle, &app).unwrap();
        assert_eq!(store.resolve("reading", &bundle, &app).dir, repair);
        assert!(!old.exists());
        db.with_conn(|conn| {
            let history: String = conn.query_row(
                "SELECT submitted_asset_fingerprint FROM attempts WHERE id = 'history-b'",
                [], |row| row.get(0),
            )?;
            let loaded = ielts_db::load_verified_reading_payload(conn, "b")?;
            assert_eq!(history, fingerprint);
            assert_eq!(loaded.asset.fingerprint, history);
            assert_eq!(Path::new(loaded.asset.content_ref.as_ref().unwrap()), repair.join("b.json"));
            assert_eq!(loaded.payload["answerKey"]["q1"], "FALSE");
            Ok(())
        }).unwrap();
    }
}

#[test]
fn live_update_keeps_single_draft_scorable_and_allows_retry_after_submission() {
    use serde_json::json;

    let temp = tempfile::tempdir().unwrap();
    let db = crate::app::state::test_support::test_db(temp.path());
    let store = ContentStore::new(temp.path().join("content"));
    let old = store.version_dir("reading", 1);
    let safe = store.version_dir("reading", 2);
    let changed = store.version_dir("reading", 3);
    reading_fixture(&old, 1, &["a"]);
    reading_fixture(&safe, 2, &["a"]);
    seed_slot(&db, "reading", &old, ReadingPackImport::Startup).unwrap();
    store.activate("reading", 1, "old").unwrap();
    let fingerprint = db
        .with_conn(|conn| Ok(ielts_db::get_practice_asset(conn, "a")?.fingerprint))
        .unwrap();
    let mut input = json!({
        "attemptId": "open-attempt", "assetId": "a", "assetFingerprint": fingerprint,
        "answers": {"q1": "TRUE"}, "idempotencyKey": "initial-draft"
    });
    db.with_conn(|conn| {
        ielts_db::save_reading_draft(conn, &serde_json::from_value(input.clone()).unwrap())?;
        let mut later = input.clone();
        later["attemptId"] = json!("later-empty");
        later["answers"] = json!({});
        later["idempotencyKey"] = json!("later-empty-draft");
        ielts_db::save_reading_draft(conn, &serde_json::from_value(later).unwrap())?;
        let selected = ielts_db::get_selected_open_reading_draft(conn, "a", None, None, Some("open-attempt"))?
            .expect("the link can select a specific draft");
        assert_eq!(selected.attempt.id, "open-attempt");
        assert_eq!(selected.attempt.answers[0].answer, json!("TRUE"));
        assert!(ielts_db::get_selected_open_reading_draft(conn, "a", Some("wrong-scope"), None, Some("open-attempt"))?.is_none());
        Ok(())
    })
    .unwrap();

    activate_prepared_pack(&store, &db, "reading", 2, "safe", &safe, &old).unwrap();
    reading_fixture_with_answer(&changed, 3, &["b", "a"], "FALSE");
    let before = reading_rows(&db);
    let blocked =
        activate_prepared_pack(&store, &db, "reading", 3, "changed", &changed, &safe).unwrap_err();
    assert!(blocked.to_string().contains("新版包含正在作答的阅读题"), "{blocked}");
    assert_eq!(serde_json::to_value(&blocked.reading_blockers).unwrap(), json!([{
        "assetId": "a", "title": "a", "mode": "single", "sessionId": null, "attemptId": "open-attempt"
    }]));
    assert_eq!(store.active_version("reading"), Some(2));
    assert_eq!(reading_rows(&db), before);

    input["idempotencyKey"] = json!("saved-again");
    db.with_conn(|conn| {
        ielts_db::save_reading_draft(conn, &serde_json::from_value(input.clone()).unwrap())
    })
    .unwrap();
    input["idempotencyKey"] = json!("single-submit");
    let submitted = db
        .with_conn(|conn| {
            ielts_db::submit_reading_attempt(conn, &serde_json::from_value(input).unwrap())
        })
        .unwrap();
    assert_eq!(submitted.attempt.answers[0].is_correct, Some(true));

    activate_prepared_pack(&store, &db, "reading", 3, "changed", &changed, &safe).unwrap();
    assert_eq!(store.active_version("reading"), Some(3));
    assert_eq!(reading_rows(&db).len(), 2);
}

#[test]
fn startup_keeps_pending_suite_revisions_when_new_bundle_wins() {
    use serde_json::json;

    let temp = tempfile::tempdir().unwrap();
    let db = crate::app::state::test_support::test_db(temp.path());
    let store = ContentStore::new(temp.path().join("content"));
    let downloaded = store.version_dir("reading", 2);
    let bundled = temp.path().join("bundle");
    let ids = ["P1", "P2", "P3"];
    reading_fixture(&downloaded, 2, &ids);
    reading_fixture_with_answer(&bundled, 3, &["P1", "P2", "P3", "other"], "FALSE");
    seed_slot(&db, "reading", &downloaded, ReadingPackImport::Startup).unwrap();
    store.activate("reading", 2, "download").unwrap();
    let suite = db
        .with_conn(|conn| {
            let fingerprints: std::collections::BTreeMap<_, _> = ids
                .into_iter()
                .map(|id| Ok((id, ielts_db::get_practice_asset(conn, id)?.fingerprint)))
                .collect::<ielts_db::DbResult<_>>()?;
            ielts_db::start_suite(conn, &serde_json::from_value(json!({
            "flowMode": "simulation", "selectionMode": "custom", "idempotencyKey": "start-suite",
            "sequence": ids.map(|id| json!({"assetId": id})), "fingerprints": fingerprints
        })).unwrap())
        })
        .unwrap();

    let rejection = seed_slot(&db, "reading", &bundled, ReadingPackImport::Live).unwrap_err();
    let ielts_db::DbError::ReadingPackBlocked(blockers) = rejection else {
        panic!("unexpected rejection: {rejection}");
    };
    assert_eq!(blockers.iter().map(|item| item.asset_id.as_str()).collect::<Vec<_>>(), ids);
    assert!(blockers.iter().all(|item| {
        item.mode == "suite" && item.session_id.as_deref() == Some(suite.session_id.as_str())
    }));

    db.with_conn(|conn| {
        ielts_db::save_suite_passage_draft(
            conn,
            &serde_json::from_value(json!({
                "suiteId": suite.session_id, "assetId": "P1", "idempotencyKey": "first-suite-draft",
                "answers": {"q1": "TRUE"}
            }))
            .unwrap(),
        )
    })
    .unwrap();
    drop(db);

    let db = crate::app::state::test_support::test_db(temp.path());
    let app_version = Version::new(1, 0, 0);
    seed_content_slot(&store, &db, "reading", &bundled, &app_version).unwrap();
    let rows = reading_rows(&db);
    assert!(rows
        .iter()
        .take(3)
        .all(|(_, path)| Path::new(path).starts_with(&downloaded)));
    assert!(Path::new(&rows[3].1).starts_with(&bundled));

    for asset_id in ids {
        db.with_conn(|conn| ielts_db::save_suite_passage_draft(conn, &serde_json::from_value(json!({
            "suiteId": suite.session_id, "assetId": asset_id, "idempotencyKey": format!("suite-draft-{asset_id}"),
            "answers": {"q1": "TRUE"}
        })).unwrap())).unwrap();
    }
    let finished = db
        .with_conn(|conn| {
            ielts_db::submit_suite_all(
                conn,
                &ielts_db::SubmitSuiteCommand {
                    suite_id: suite.session_id,
                    idempotency_key: "submit-restored-suite".into(),
                },
            )
        })
        .unwrap();
    assert_eq!(finished.aggregate.submitted_passages, 3);
    assert_eq!(finished.aggregate.correct, 3.0);

    seed_content_slot(&store, &db, "reading", &bundled, &app_version).unwrap();
    assert!(reading_rows(&db)
        .iter()
        .all(|(_, path)| Path::new(path).starts_with(&bundled)));
}

#[test]
fn overwritten_bundle_keeps_legacy_single_and_suite_answers_out_of_new_scores() {
    use serde_json::json;

    let temp = tempfile::tempdir().unwrap();
    let db = crate::app::state::test_support::test_db(temp.path());
    let bundle = temp.path().join("bundle");
    let ids = ["P1", "P2", "P3"];
    reading_fixture(&bundle, 1, &ids);
    seed_slot(&db, "reading", &bundle, ReadingPackImport::Startup).unwrap();
    let mut single = json!({
        "attemptId": "legacy-single", "assetId": "P1", "answers": {"q1": "TRUE"},
        "idempotencyKey": "legacy-single-save"
    });
    let suite_id = db.with_conn(|conn| {
        ielts_db::save_reading_draft(conn, &serde_json::from_value(single.clone()).unwrap())?;
        let suite = ielts_db::create_suite_session(conn, &serde_json::from_value(json!({
            "sequence": ids.map(|id| json!({"assetId": id}))
        })).unwrap())?;
        ielts_db::save_suite_passage_draft(conn, &serde_json::from_value(json!({
            "suiteId": suite.session_id, "assetId": "P1", "idempotencyKey": "legacy-suite-save",
            "answers": {"q1": "TRUE"}
        })).unwrap())?;
        conn.execute("UPDATE attempts SET submitted_asset_fingerprint = NULL WHERE status = 'draft'", [])?;
        Ok(suite.session_id)
    }).unwrap();

    reading_fixture_with_answer(&bundle, 2, &ids, "FALSE");
    seed_slot(&db, "reading", &bundle, ReadingPackImport::Startup).unwrap();
    db.with_conn(|conn| {
        let current = ielts_db::get_practice_asset(conn, "P1")?.fingerprint;
        let open = ielts_db::get_open_reading_draft_with_timer(conn, "P1", None, None)?.unwrap();
        assert!(open.asset_version_unavailable);
        assert_eq!(open.attempt.answers[0].answer, json!("TRUE"));
        single["assetFingerprint"] = json!(current);
        single["idempotencyKey"] = json!("invalid-rebind");
        assert!(ielts_db::submit_reading_attempt(conn, &serde_json::from_value(single.clone()).unwrap()).is_err());
        assert!(ielts_db::save_reading_draft(conn, &serde_json::from_value(single.clone()).unwrap()).is_err());
        assert!(ielts_db::patch_reading_answer(conn, "legacy-single", "q1", &json!("FALSE"), false).is_err());

        let suite = ielts_db::get_suite_session(conn, &suite_id)?;
        assert!(suite.sequence[0].asset_version_unavailable);
        let draft = ielts_db::get_open_reading_draft_with_timer(conn, "P1", Some(&suite_id), None)?.unwrap();
        assert!(draft.asset_version_unavailable);
        assert_eq!(draft.attempt.answers[0].answer, json!("TRUE"));
        assert!(ielts_db::submit_suite_passage(conn, &serde_json::from_value(json!({
            "suiteId": suite_id, "assetId": "P1", "assetFingerprint": current,
            "idempotencyKey": "invalid-legacy-suite", "answers": {"q1": "TRUE"}
        })).unwrap()).is_err());

        single["attemptId"] = json!("new-attempt");
        single["answers"]["q1"] = json!("FALSE");
        ielts_db::save_reading_draft(conn, &serde_json::from_value(single.clone()).unwrap())?;
        let open = ielts_db::get_open_reading_draft_with_timer(conn, "P1", None, None)?.unwrap();
        assert!(!open.asset_version_unavailable);
        assert_eq!(open.previous_version_attempt.unwrap().answers[0].answer, json!("TRUE"));
        let submitted = ielts_db::submit_reading_attempt(conn, &serde_json::from_value(single.clone()).unwrap())?;
        assert_eq!(submitted.attempt.answers[0].is_correct, Some(true));
        Ok(())
    }).unwrap();
}

#[test]
fn empty_endless_drafts_allow_updates_and_saved_answers_are_resumable_and_endable() {
    use serde_json::json;

    let temp = tempfile::tempdir().unwrap();
    let db = crate::app::state::test_support::test_db(temp.path());
    let old = temp.path().join("old");
    let updated = temp.path().join("updated");
    let changed = temp.path().join("changed");
    reading_fixture(&old, 1, &["a"]);
    reading_fixture_with_answer(&updated, 2, &["a"], "FALSE");
    reading_fixture(&changed, 3, &["a"]);
    seed_slot(&db, "reading", &old, ReadingPackImport::Startup).unwrap();
    let create = |conn: &_| ielts_db::create_endless_session(conn, &serde_json::from_value(json!({})).unwrap());
    db.with_conn(|conn| {
        create(conn)?;
        let marked_only = create(conn)?;
        ielts_db::save_endless_passage_draft(conn, &serde_json::from_value(json!({
            "sessionId": marked_only.id, "assetId": "a", "answers": {"q1": ["", "\u{3000}\u{00a0}"]},
            "markedQuestions": ["q1"], "idempotencyKey": "marked-only"
        })).unwrap())?;
        assert!(ielts_db::list_active_endless_sessions(conn)?.is_empty());
        Ok(())
    }).unwrap();
    seed_slot(&db, "reading", &updated, ReadingPackImport::Live).unwrap();

    let (first, second) = db.with_conn(|conn| {
        let first = create(conn)?;
        let second = create(conn)?;
        for session in [&first, &second] {
            ielts_db::save_endless_passage_draft(conn, &serde_json::from_value(json!({
                "sessionId": session.id, "assetId": "a", "answers": {"q1": "FALSE"},
                "idempotencyKey": session.id
            })).unwrap())?;
        }
        assert_eq!(ielts_db::list_active_endless_sessions(conn)?.len(), 2);
        let open = ielts_db::get_open_reading_draft_with_timer(conn, "a", None, Some(&second.id))?.unwrap();
        assert!(!open.asset_version_unavailable);
        assert_eq!(open.attempt.answers[0].answer, json!("FALSE"));
        Ok((first.id, second.id))
    }).unwrap();
    assert!(seed_slot(&db, "reading", &changed, ReadingPackImport::Live).is_err());
    db.with_conn(|conn| ielts_db::cancel_endless(conn, &first)).unwrap();
    assert!(seed_slot(&db, "reading", &changed, ReadingPackImport::Live).is_err());
    db.with_conn(|conn| {
        assert_eq!(ielts_db::list_active_endless_sessions(conn)?[0].id, second);
        ielts_db::cancel_endless(conn, &second)?;
        let saved = ielts_db::get_open_reading_draft_with_timer(conn, "a", None, Some(&second))?.unwrap();
        assert_eq!(saved.attempt.answers[0].answer, json!("FALSE"));
        Ok(())
    }).unwrap();
    seed_slot(&db, "reading", &changed, ReadingPackImport::Live).unwrap();
}


#[test]
fn empty_single_drafts_allow_updates_and_clearing_marked_drafts_releases_the_pack() {
    use serde_json::json;

    let temp = tempfile::tempdir().unwrap();
    let db = crate::app::state::test_support::test_db(temp.path());
    let old = temp.path().join("old");
    let updated = temp.path().join("updated");
    let changed = temp.path().join("changed");
    reading_fixture(&old, 1, &["a"]);
    reading_fixture_with_answer(&updated, 2, &["a"], "FALSE");
    reading_fixture(&changed, 3, &["a"]);
    seed_slot(&db, "reading", &old, ReadingPackImport::Startup).unwrap();
    db.with_conn(|conn| {
        for (id, answers) in [
            ("timer-only", json!({})),
            ("placeholders", json!({"q1": ["", "　", null, {"left": " "}]})),
        ] {
            ielts_db::save_reading_draft(conn, &serde_json::from_value(json!({
                "attemptId": id, "assetId": "a", "idempotencyKey": id, "answers": answers,
            })).unwrap())?;
        }
        conn.execute("UPDATE attempts SET status = 'active' WHERE id = 'placeholders'", [])?;
        Ok(())
    }).unwrap();
    seed_slot(&db, "reading", &updated, ReadingPackImport::Live).unwrap();

    let mut marked = json!({
        "attemptId": "marked", "assetId": "a", "idempotencyKey": "mark-question",
        "answers": {}, "markedQuestions": ["q1"]
    });
    db.with_conn(|conn| {
        ielts_db::save_reading_draft(conn, &serde_json::from_value(marked.clone()).unwrap())?;
        Ok(())
    }).unwrap();
    let rejection = seed_slot(&db, "reading", &changed, ReadingPackImport::Live).unwrap_err();
    let ielts_db::DbError::ReadingPackBlocked(blockers) = rejection else {
        panic!("unexpected rejection: {rejection}");
    };
    assert_eq!(blockers.len(), 1);
    assert_eq!(blockers[0].attempt_id.as_deref(), Some("marked"));

    marked["markedQuestions"] = json!([]);
    marked["idempotencyKey"] = json!("clear-question");
    db.with_conn(|conn| {
        ielts_db::save_reading_draft(conn, &serde_json::from_value(marked).unwrap())?;
        Ok(())
    }).unwrap();
    seed_slot(&db, "reading", &changed, ReadingPackImport::Live).unwrap();
}
