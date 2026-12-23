use ielts_db::{
    create_backup_package, import_backup, list_ai_configs,
    list_ai_configs_with_secret_availability, latest_version, migrate, open_connection, put_secret_ref,
    reconcile_default_ai_config_with_secret_availability, set_default_ai_config, upsert_ai_config,
    validate_backup, DbOpenOptions,
};
use ielts_db::backup::BACKUP_SCHEMA_VERSION;
use ielts_db::modes::endless::{
    create_endless_session, save_endless_passage_draft, CreateEndlessCommand,
    SaveEndlessPassageDraftCommand,
};
use ielts_domain::dto::{AiConfigDto, BackupPackage, BackupSqlValue};
use rusqlite::Connection;
use serde_json::json;
use sha2::{Digest, Sha256};
use tempfile::tempdir;

fn open_v2(path: impl Into<std::path::PathBuf>) -> Connection {
    let mut conn = open_connection(&DbOpenOptions::create(path.into())).unwrap();
    migrate(&mut conn).unwrap();
    conn
}

fn seed_complete_user_state(conn: &Connection) {
    conn.execute_batch(
        r#"
        INSERT INTO practice_assets (
          id, activity, source_kind, source_key, title, category, difficulty, frequency,
          content_ref, schema_version, fingerprint, pdf_only, metadata_json, created_at, updated_at
        ) VALUES
          ('asset-reading', 'reading', 'imported', 'reading:1', 'Reading One', 'P1', 'medium', 'high',
           'C:/fixtures/reading.json', 2, 'fp-reading', 0, '{"revision":2}', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
          ('asset-writing', 'writing', 'freeform', 'writing:1', 'Writing One', NULL, NULL, NULL,
           NULL, 2, 'fp-writing', 0, '{"taskType":"task2"}', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');

        INSERT INTO writing_topics (
          asset_id, task_type, title_json, image_path, is_official, created_at, updated_at
        ) VALUES (
          'asset-writing', 'task2', '{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Writing One"}]}]}',
          NULL, 0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'
        );

        INSERT INTO reading_suites (id, flow_mode, status, created_at, updated_at)
        VALUES ('suite-1', 'linear', 'active', '2026-01-01T00:00:00Z', '2026-01-01T00:00:01Z');

        INSERT INTO reading_timer_states (suite_id, state_json, updated_at)
        VALUES ('suite-1', '{"source":"suite","anchorMs":1000,"effectiveStartTimeMs":1024,"mode":"elapsed","pausedOffsetMs":0,"running":true}',
                '2026-01-01T00:00:01Z');

        INSERT INTO attempts (
          id, activity, asset_id, mode, suite_id, status, started_at, submitted_at, completed_at,
          duration_ms, score_value, score_scale, correct_count, question_count, title_snapshot,
          prompt_snapshot, content_text, schema_version, created_at, updated_at
        ) VALUES
          ('r1', 'reading', 'asset-reading', 'suite', 'suite-1', 'completed',
           '2026-01-01T00:00:00Z', '2026-01-01T00:10:00Z', '2026-01-01T00:10:00Z',
           600000, 1.0, 'ratio', 1.0, 1, 'Reading One', NULL, NULL, 2,
           '2026-01-01T00:00:00Z', '2026-01-01T00:10:00Z'),
          ('w1', 'writing', 'asset-writing', 'bank', NULL, 'completed',
           '2026-01-02T00:00:00Z', '2026-01-02T00:40:00Z', '2026-01-02T00:41:00Z',
           2400000, 7.0, 'band9', NULL, NULL, 'Writing One', 'Discuss both views', 'Essay body', 2,
           '2026-01-02T00:00:00Z', '2026-01-02T00:41:00Z'),
          ('m1', 'reading', 'asset-reading', 'memorize', NULL, 'active',
           '2026-01-03T00:00:00Z', NULL, NULL, 1200, NULL, NULL, NULL, 1, 'Memorize One', NULL, NULL, 2,
           '2026-01-03T00:00:00Z', '2026-01-03T00:00:01Z');

        INSERT INTO attempt_answers (
          attempt_id, question_id, answer_json, is_correct, weight, question_kind,
          change_count, visit_count, elapsed_ms, marked, answered_at
        ) VALUES ('r1', 'q1', '"A"', 1, 1.0, 'choice', 2, 3, 4567, 1, '2026-01-01T00:09:00Z');

        INSERT INTO attempt_annotations (
          id, attempt_id, asset_id, scope, question_id, kind, anchor_json, note_text, created_at, updated_at
        ) VALUES (
          'ann-1', 'r1', 'asset-reading', 'question', 'q1', 'note', '{"start":2,"end":4}',
          'why A?', '2026-01-01T00:05:00Z', '2026-01-01T00:06:00Z'
        );

        INSERT INTO writing_evaluations (
          id, attempt_id, status, stage, provider_id, model, rubric_version, prompt_version,
          result_json, degradation_json, error_json, started_at, completed_at, updated_at
        ) VALUES (
          'eval-1', 'w1', 'completed', 'done', 'openai', 'gpt-test', 'rubric-4', 'prompt-2',
          '{"overallBand":7.0,"feedback":"clear"}', '[]', NULL,
          '2026-01-02T00:40:00Z', '2026-01-02T00:41:00Z', '2026-01-02T00:41:00Z'
        );

        INSERT INTO writing_evaluations (
          id, attempt_id, status, stage, rubric_version, prompt_version, retry_of,
          started_at, completed_at, updated_at
        ) VALUES (
          'eval-0-retry', 'w1', 'completed', 'finalizing', 'rubric-4', 'prompt-2', 'eval-1',
          '2026-01-02T00:42:00Z', '2026-01-02T00:43:00Z', '2026-01-02T00:43:00Z'
        );

        INSERT INTO writing_drafts (
          attempt_id, content_text, prompt_snapshot, word_count, idempotency_key, updated_at
        ) VALUES ('w1', 'Essay body', 'Discuss both views', 2, 'draft-key-1', '2026-01-02T00:39:00Z');

        INSERT INTO attempt_idempotency (
          scope, idempotency_key, attempt_id, evaluation_id, response_json, created_at
        ) VALUES (
          'writing.submit', 'submit-key-1', 'w1', 'eval-1', '{"evaluationId":"eval-1"}', '2026-01-02T00:40:00Z'
        );

        INSERT INTO evaluation_events (
          evaluation_id, sequence, revision, event_type, stage, payload_json, created_at
        ) VALUES ('eval-1', 1, 1, 'progress', 'scored', '{"percent":80}', '2026-01-02T00:40:30Z');

        INSERT INTO reading_suite_items (suite_id, item_index, asset_id, attempt_id, status)
        VALUES ('suite-1', 0, 'asset-reading', 'r1', 'submitted');

        INSERT INTO endless_sessions (
          id, status, pool_policy_json, pool_json, current_asset_id, current_attempt_id,
          completed_asset_ids_json, created_at, updated_at
        ) VALUES (
          'endless-1', 'active', '{"frequency":"all"}', '["asset-reading"]',
          'asset-reading', 'r1', '["asset-reading"]', '2026-01-04T00:00:00Z', '2026-01-04T00:01:00Z'
        );

        INSERT INTO mode_idempotency (scope, idempotency_key, entity_id, response_json, created_at)
        VALUES
          ('memorize_submit', 'memorize-key-1', 'm1', '{"revealed":true}', '2026-01-03T00:01:00Z'),
          ('timer_pause', 'timer-key-1', 'suite-1', '{"elapsedMs":1234}', '2026-01-01T00:01:00Z');

        INSERT INTO coach_threads (
          id, attempt_id, asset_id, status, created_at, updated_at, kind, last_error_json
        ) VALUES (
          'thread-1', 'r1', 'asset-reading', 'active', '2026-01-05T00:00:00Z',
          '2026-01-05T00:01:00Z', 'chat', NULL
        );

        INSERT INTO coach_messages (
          id, thread_id, role, content, structured_payload, status, created_at, sequence
        ) VALUES
          ('message-1', 'thread-1', 'user', 'Why A?', '{"questionId":"q1"}', 'completed', '2026-01-05T00:00:10Z', 1),
          ('message-2', 'thread-1', 'assistant', 'Because the passage says so.', NULL, 'completed', '2026-01-05T00:00:20Z', 2);

        INSERT INTO agent_runs (
          id, provider_id, model, status, rounds, tool_call_count, result_json, error_json,
          created_at, updated_at, completed_at
        ) VALUES (
          'agent-run-1', 'openai-compatible', 'gpt-test', 'completed', 2, 1,
          '{"model":"gpt-test","hasContent":true}', NULL,
          '2026-01-05T01:00:00Z', '2026-01-05T01:00:02Z', '2026-01-05T01:00:02Z'
        );

        INSERT INTO agent_tool_calls (
          run_id, call_id, sequence, round_index, tool_name, status, arguments_json,
          result_json, error_json, started_at, completed_at
        ) VALUES (
          'agent-run-1', 'tool-call-1', 1, 1, 'read_file', 'succeeded',
          '{"path":"notes.txt"}', '{"path":"notes.txt","bytes":5,"sha256":"abc"}', NULL,
           '2026-01-05T01:00:01Z', '2026-01-05T01:00:01Z'
         );

        INSERT INTO explicit_user_preferences (
          user_id, preference_key, scope, value_json, status, source, created_at, updated_at
        ) VALUES (
          'local', 'teaching.show_answer_timing', 'global', '"conclusion_first"',
          'active', 'user', '2026-01-05T02:00:00Z', '2026-01-05T02:00:00Z'
        );

        INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,confidence,improvement_state,first_observed_at,last_observed_at,version,created_by,content_hash,created_at,updated_at) VALUES ('mem-fixture-1','local','strategy','activity:reading','strategy.reading.local_evidence','local evidence','Check local evidence before committing.','active','consolidated',0.8,'baseline','2026-01-05T02:00:00Z','2026-01-05T02:00:00Z',1,'system','memory-hash-1','2026-01-05T02:00:00Z','2026-01-05T02:00:00Z');

        INSERT INTO memory_evidence (
          memory_id, observation_id, source_fingerprint, projector_key, projector_version,
          evidence_role, event_ids_json, evidence_hash, created_at
        ) VALUES (
          'mem-fixture-1', 'obs-fixture-1', 'obs-fingerprint-1',
          'learning-observations-v1', 2, 'support', '["event-fixture-1"]',
          'evidence-hash-1', '2026-01-05T02:01:00Z'
        );

        INSERT INTO background_jobs (
          id, job_kind, user_id, status, priority, scheduled_at, locked_at, locked_by,
          heartbeat_at, attempts, max_attempts, dedupe_key, last_error, checkpoint_json,
          created_at, updated_at
        ) VALUES (
          'job-fixture-1', 'daily_journal', 'local', 'completed', 1,
          '2026-01-05T00:00:00Z', '2026-01-05T00:00:05Z', 'worker-1',
          '2026-01-05T00:00:30Z', 1, 3, 'daily_journal:local:2026-01-05', NULL, NULL,
          '2026-01-05T00:00:00Z', '2026-01-05T00:00:30Z'
        );

        INSERT INTO daily_journals (
          id, user_id, journal_date, version, status, facts_json, source_hash,
          rendered_markdown, superseded_by, created_at, updated_at
        ) VALUES (
          'djnl-fixture-1', 'local', '2026-01-05', 1, 'published',
          '{"attemptsCount":1}', 'source-hash-1', '# Daily Journal', NULL,
          '2026-01-05T00:00:30Z', '2026-01-05T00:00:30Z'
        );

        INSERT INTO dream_runs (
          id, user_id, journal_id, status, input_hash, output_hash, started_at,
          finished_at, error_json, attempts, created_at, updated_at
        ) VALUES (
          'drmrun-fixture-1', 'local', 'djnl-fixture-1', 'completed',
          'dream-input-1', 'dream-output-1', '2026-01-05T00:00:35Z',
          '2026-01-05T00:01:00Z', NULL, 1, '2026-01-05T00:00:35Z',
          '2026-01-05T00:01:00Z'
        );


        INSERT INTO memory_mutations (
          id, memory_id, operation, actor_type, actor_id, run_id,
          before_json, after_json, reason, created_at
        ) VALUES (
          'mmut-fixture-1', 'mem-fixture-1', 'promote',
          'dream', 'weekly_dream', 'drmrun-fixture-1', NULL,
          '{"status":"active","version":1}', 'fixture promotion', '2026-01-05T02:01:00Z'
        );

        INSERT INTO memory_relations (
          id, source_memory_id, target_memory_id, relation_kind, created_at
        ) VALUES (
          'mrel-fixture-1', 'mem-fixture-1', 'mem-fixture-1', 'supports_consolidation',
          '2026-01-05T00:02:00Z'
        );

        INSERT INTO memory_feedback (
          id, memory_id, feedback_kind, user_id, payload_json, created_at
        ) VALUES (
          'mfb-fixture-1', 'mem-fixture-1', 'accurate', 'local', '{"note":"seen"}',
          '2026-01-05T00:03:00Z'
        );











        INSERT INTO vocabulary_items (
          id, term, normalized_term, definition, phonetic, part_of_speech, example,
          source_asset_id, source_attempt_id, tags_json, created_at, updated_at
        ) VALUES (
          'vocab-1', 'Atlas', 'atlas', 'a book of maps', '/atlas/', 'noun', 'Open the atlas.',
          'asset-reading', 'r1', '["reading"]', '2026-01-06T00:00:00Z', '2026-01-06T00:00:00Z'
        );

        INSERT INTO vocabulary_review_state (
          item_id, ease_factor, interval_days, repetitions, due_at, last_reviewed_at, lapses
        ) VALUES ('vocab-1', 2.6, 3, 2, '2026-01-09T00:00:00Z', '2026-01-06T00:00:00Z', 1);

        INSERT INTO vocabulary_review_state (
          item_id, list_id, ease_factor, interval_days, repetitions, due_at, last_reviewed_at, lapses, legacy_box
        ) VALUES ('vocab-1', 'reading-highlights', 2.3, 4, 1, '2026-01-10T00:00:00Z', '2026-01-06T00:00:00Z', 2, 3);

        INSERT INTO vocabulary_list_metadata (list_id, item_id, metadata_json, updated_at)
        VALUES ('reading-highlights', 'vocab-1', '{"source":"Passage 1"}', '2026-01-06T00:00:00Z');

        INSERT INTO vocabulary_review_receipts (request_id, item_id, signature_json, review_json, created_at)
        VALUES ('3c614767-f1f6-498b-8b47-8728f9024d28', 'vocab-1', '["vocab-1","reading-highlights",3,[]]',
                '{"ease":2.3,"intervalDays":4,"repetitions":1,"lapses":2,"box":3}', '2026-01-06T00:00:00Z');

        INSERT INTO vocabulary_answer_log (
          id, item_id, list_id, session_id, answered_at, recognition, grade,
          spelling_answer, spelling_misses, skipped, cycle_type, intra_cycles, final
        ) VALUES (
          '8d1f3c6e-7a45-4a38-9d0e-2b6b0c6f5a11', 'vocab-1', 'reading-highlights', 'session-1',
          '2026-01-06T00:00:00Z', 2, 2, 'atlas', 0, 0, NULL, 0, 1
        );

        INSERT INTO dictionary_entries (
          term, normalized_term, definition, phonetic, part_of_speech, example, source_label, license, payload_json
        ) VALUES ('atlas', 'atlas', 'a book of maps', '/atlas/', 'noun', 'Open the atlas.', 'fixture', 'CC0', '{"rank":1}');

        INSERT INTO settings (namespace, key, value_json, updated_at)
        VALUES
          ('ui', 'theme', '"dark"', '2026-01-07T00:00:00Z'),
          ('ai', 'secretName', '"ai.config.primary"', '2026-01-07T00:00:01Z'),
          ('ai', 'config:primary', '{"id":"primary","hasSecret":false}', '2026-01-07T00:00:02Z');

        INSERT INTO agent_threads (
          id, user_id, thread_kind, title, summary, sequence, last_message_at,
          status, created_at, updated_at
        ) VALUES (
          'at-fixture-1', 'local', 'workspace', 'Plan my week', 'rolling summary',
          2, '2026-01-09T00:00:20Z', 'active', '2026-01-09T00:00:00Z', '2026-01-09T00:00:20Z'
        );

        INSERT INTO agent_messages (
          id, thread_id, role, sequence, content, payload_json, created_at
        ) VALUES
          ('am-fixture-1', 'at-fixture-1', 'user', 1, 'What should I practice?', NULL, '2026-01-09T00:00:10Z'),
          ('am-fixture-2', 'at-fixture-1', 'assistant', 2, 'Focus on matching headings.', '{"runId":"agent-run-1"}', '2026-01-09T00:00:20Z');

        INSERT INTO agent_checkpoints (id, thread_id, run_id, stage, payload_json, created_at)
        VALUES ('acp-fixture-1', 'at-fixture-1', 'agent-run-1', 'model_response', '{"ctx":"built"}', '2026-01-09T00:00:15Z');

        INSERT INTO study_plans (id, user_id, goal, available_minutes, target_date, created_at, updated_at)
        VALUES ('sp-fixture-1', 'local', 'improve reading', 30, '2026-02-01', '2026-01-09T00:00:00Z', '2026-01-09T00:00:00Z');

        INSERT INTO study_plan_items (id, plan_id, skill_probe, why_text, estimated_minutes, done, created_at)
        VALUES ('spi-fixture-1', 'sp-fixture-1', 'reading.matching_headings', 'heading weakness', 15, 0, '2026-01-09T00:00:01Z');

        INSERT INTO agent_action_approvals (
          id, thread_id, action_kind, payload_json, status, approved_by, created_at, decided_at
        ) VALUES (
          'aaa-fixture-1', 'at-fixture-1', 'bulk_archive', '{"scope":"reading"}', 'pending',
          NULL, '2026-01-09T00:00:30Z', NULL
        );

        INSERT INTO prompt_profiles (id, name, is_active, created_at, updated_at) VALUES
          ('pp-active', 'Active snapshot', 1, '2026-01-10T00:00:00Z', '2026-01-10T00:00:00Z'),
          ('pp-spare', NULL, 0, '2026-01-10T00:00:01Z', '2026-01-10T00:00:01Z');
        INSERT INTO prompt_profile_items (profile_id, point_id, body, updated_at) VALUES
          ('pp-active', 'writing.review', 'Be gentle on grammar.', '2026-01-10T00:00:02Z'),
          ('pp-active', 'coach.reading', 'Answer briefly.', '2026-01-10T00:00:03Z'),
          ('pp-spare', 'writing.lexical', 'Prefer academic words.', '2026-01-10T00:00:04Z');
        "#,
    )
    .unwrap();
    put_secret_ref(conn, "ai.config.primary", "kv:fixture:primary").unwrap();
}

fn rechecksum(package: &mut BackupPackage) {
    package.manifest.checksum_sha256.clear();
    let bytes = serde_json::to_vec(package).unwrap();
    package.manifest.checksum_sha256 = hex::encode(Sha256::digest(bytes));
}

#[test]
fn full_backup_roundtrip_preserves_every_user_truth_table() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("source.db"));
    seed_complete_user_state(&source);
    source
        .execute(
            "INSERT INTO reading_timer_states(attempt_id, state_json, updated_at)
             VALUES ('r1', ?1, '2026-07-17T00:00:00Z')",
            [json!({
                "source": "single",
                "anchorMs": 1_000,
                "effectiveStartTimeMs": 1_000,
                "mode": "elapsed",
                "pausedOffsetMs": 0,
                "pausedAtMs": 6_000,
                "running": false
            })
            .to_string()],
        )
        .unwrap();

    source
        .execute_batch(
            "INSERT INTO vocabulary_memory (item_id, stability, difficulty, interval_days, due_at, last_reviewed_at, last_grade, correct_count, lapses)
             VALUES ('vocab-1', 4.0, 5.0, 4, '2026-01-10T00:00:00Z', '2026-01-06T00:00:00Z', 2, 3, 1);
             INSERT INTO practice_review_ratings (asset_id, rated_day, grade, rated_at)
             VALUES ('asset-reading', '2026-01-06', 2, '2026-01-06T09:00:00Z');",
        )
        .unwrap();

    let package = create_backup_package(&source, "roundtrip-test").unwrap();
    for name in ["vocabulary_memory", "practice_review_ratings"] {
        let table = package.database.iter().find(|table| table.name == name).unwrap();
        assert_eq!(table.rows.len(), 1, "{name}");
    }
    assert_eq!(package.manifest.schema_version, ielts_db::backup::BACKUP_SCHEMA_VERSION);
    assert!(package.attempts.is_empty(), "attempts are carried once, in the database payload");
    assert_eq!(
        package.manifest.table_count as usize,
        package.database.len()
    );
    assert_eq!(package.manifest.secret_ref_count, 1);
    let serialized = serde_json::to_string(&package).unwrap();
    assert!(!serialized.contains("sk-plaintext-must-never-appear"));

    let target = open_v2(dir.path().join("target.db"));
    target
        .execute_batch(
            "INSERT INTO settings(namespace,key,value_json,updated_at)
             VALUES ('ui','sentinel','true','2026-01-01T00:00:00Z')",
        )
        .unwrap();
    let before_dry_run = create_backup_package(&target, "before-dry-run")
        .unwrap()
        .database;
    let dry_run = import_backup(&target, &package, true).unwrap();
    assert!(dry_run.ok, "{:?}", dry_run.errors);
    assert_eq!(dry_run.rows_imported, package.manifest.row_count);
    assert_eq!(
        create_backup_package(&target, "after-dry-run")
            .unwrap()
            .database,
        before_dry_run,
        "dry-run must leave the target byte-for-byte equivalent at the logical row level"
    );

    let restored = import_backup(&target, &package, false).unwrap();
    assert!(restored.ok, "{:?}", restored.errors);
    assert_eq!(restored.tables_imported, package.manifest.table_count);
    assert_eq!(restored.rows_imported, package.manifest.row_count);
    assert_eq!(
        target
            .query_row(
                "SELECT COUNT(*) FROM reading_timer_states WHERE attempt_id='r1'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
        1
    );

    for table in ["vocabulary_memory", "practice_review_ratings"] {
        let rows: i64 = target.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0)).unwrap();
        assert_eq!(rows, 1, "{table}");
    }

    let target_package = create_backup_package(&target, "after-restore").unwrap();
    assert_eq!(target_package.database, package.database);
    assert!(target_package.attempts.is_empty() && package.attempts.is_empty());
    assert_eq!(target_package.settings, package.settings);
    assert_eq!(target_package.secret_refs, package.secret_refs);

    assert_eq!(
        target
            .query_row(
                "SELECT answer_json FROM attempt_answers WHERE attempt_id='r1' AND question_id='q1'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap(),
        "\"A\""
    );
    assert_eq!(
        target
            .query_row(
                "SELECT note_text FROM attempt_annotations WHERE id='ann-1'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap(),
        "why A?"
    );
    let restored_evaluation: serde_json::Value = serde_json::from_str(
        &target
            .query_row(
                "SELECT result_json FROM writing_evaluations WHERE id='eval-1'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        restored_evaluation,
        json!({"overallBand": 7.0, "feedback": "clear"})
    );
    assert_eq!(
        target
            .query_row(
                "SELECT COUNT(*) FROM mode_idempotency WHERE scope IN ('memorize_submit','timer_pause')",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
        2
    );
    assert_eq!(
        target
            .query_row("SELECT COUNT(*) FROM coach_messages", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap(),
        2
    );
    assert_eq!(
        target
            .query_row(
                "SELECT thread_kind FROM agent_threads WHERE id='at-fixture-1'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap(),
        "workspace"
    );
    assert_eq!(
        target
            .query_row(
                "SELECT COUNT(*) FROM agent_messages WHERE thread_id='at-fixture-1'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
        2
    );
    assert_eq!(
        target
            .query_row(
                "SELECT action_kind FROM agent_action_approvals WHERE id='aaa-fixture-1'",
                [],
                |row| row.get::<_, String>(0),
            )
            .unwrap(),
        "bulk_archive"
    );
}

#[test]
fn failed_full_restore_rolls_back_without_polluting_target() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("source.db"));
    seed_complete_user_state(&source);
    let mut package = create_backup_package(&source, "rollback-test").unwrap();

    let attempts = package
        .database
        .iter_mut()
        .find(|table| table.name == "attempts")
        .unwrap();
    let status_index = attempts
        .columns
        .iter()
        .position(|column| column == "status")
        .unwrap();
    attempts.rows[0][status_index] = BackupSqlValue::Null;
    rechecksum(&mut package);

    let target = open_v2(dir.path().join("target.db"));
    target
        .execute_batch(
            "INSERT INTO settings(namespace,key,value_json,updated_at)
             VALUES ('ui','sentinel','\"keep\"','2026-01-01T00:00:00Z')",
        )
        .unwrap();
    let before = create_backup_package(&target, "before").unwrap().database;

    let report = import_backup(&target, &package, false).unwrap();
    assert!(!report.ok);
    assert!(!report.errors.is_empty());
    assert_eq!(
        create_backup_package(&target, "after").unwrap().database,
        before
    );
}

#[test]
fn backup_roundtrip_preserves_endless_attempt_owner() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("endless-source.db"));
    let path = dir.path().join("endless-passage.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&json!({
            "examId": "endless-passage",
            "category": "P1",
            "frequency": "high",
            "answerKey": { "q1": "TRUE" },
            "interactionModel": {},
            "questionGroups": []
        }))
        .unwrap(),
    )
    .unwrap();
    ielts_db::import_asset_payload_file(&source, &path).unwrap();
    let create = CreateEndlessCommand {
        pool_policy: None,
        seed: Some("backup-endless".into()),
        idempotency_key: Some("create-endless".into()),
    };
    let session = create_endless_session(&source, &create).unwrap();
    let asset_id = session.current_asset_id.clone().unwrap();
    let draft = save_endless_passage_draft(
        &source,
        &serde_json::from_value::<SaveEndlessPassageDraftCommand>(json!({
            "sessionId": session.id,
            "assetId": asset_id,
            "answers": { "q1": "TRUE" },
            "idempotencyKey": "save-endless"
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(draft.attempt.suite_id.as_deref(), Some(session.id.as_str()));

    let package = create_backup_package(&source, "endless-roundtrip").unwrap();
    let target = open_v2(dir.path().join("endless-target.db"));
    let report = import_backup(&target, &package, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    assert_eq!(
        create_endless_session(&target, &create).unwrap().id,
        session.id
    );
    let restored = ielts_db::get_open_reading_draft_with_timer(
        &target,
        &asset_id,
        None,
        Some(&session.id),
    )
    .unwrap()
    .unwrap();
    assert_eq!(restored.attempt, draft.attempt);
}

#[test]
fn backup_rejects_attempt_owner_from_the_wrong_mode() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("wrong-owner.db"));
    seed_complete_user_state(&source);
    for (mode, owner) in [
        ("endless", "suite-1"),
        ("suite", "endless-1"),
        ("endless", "missing-session"),
        ("single", "suite-1"),
    ] {
        source
            .execute(
                "UPDATE attempts SET mode = ?1, suite_id = ?2 WHERE id = 'r1'",
                [mode, owner],
            )
            .unwrap();
        let error = create_backup_package(&source, "wrong-owner").err();
        assert!(
            matches!(error, Some(ref error) if error.to_string().contains("attempts.suite_id")),
            "expected rejection of {mode}/{owner}, got {error:?}"
        );
    }
}

#[test]
fn backup_validates_mode_idempotency_entity_by_scope() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("mode-receipts.db"));
    seed_complete_user_state(&source);
    for (scope, entity, attempt_id, wrong_entity) in [
        ("suite.create", "suite-1", None, "endless-1"),
        ("suite.submit", "suite-1", Some("r1"), "r1"),
        ("endless.create", "endless-1", None, "suite-1"),
        ("endless.submit", "endless-1", Some("r1"), "r1"),
        ("memorize.create", "m1", Some("m1"), "suite-1"),
    ] {
        source
            .execute(
                "INSERT INTO mode_idempotency
                 (scope, idempotency_key, entity_id, attempt_id, created_at)
                 VALUES (?1, 'replay', ?2, ?3, '2026-01-01T00:00:00Z')",
                (scope, entity, attempt_id),
            )
            .unwrap();
        let mut package = create_backup_package(&source, "mode-receipts").unwrap();
        let receipts = package
            .database
            .iter_mut()
            .find(|table| table.name == "mode_idempotency")
            .unwrap();
        let scope_index = receipts.columns.iter().position(|column| column == "scope").unwrap();
        let entity_index = receipts
            .columns
            .iter()
            .position(|column| column == "entity_id")
            .unwrap();
        let row = receipts
            .rows
            .iter_mut()
            .find(|row| matches!(&row[scope_index], BackupSqlValue::Text(value) if value == scope))
            .unwrap();
        row[entity_index] = BackupSqlValue::Text(wrong_entity.into());
        rechecksum(&mut package);

        let error = validate_backup(&package).unwrap_err();
        assert!(
            error.to_string().contains("mode_idempotency.entity_id"),
            "{scope}: {error}"
        );
    }
}

#[test]
fn backup_rejects_dangling_agent_tool_call_reference() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("agent-reference-source.db"));
    seed_complete_user_state(&source);
    let mut package = create_backup_package(&source, "agent-reference-source").unwrap();
    let calls = package
        .database
        .iter_mut()
        .find(|table| table.name == "agent_tool_calls")
        .unwrap();
    let run_id = calls
        .columns
        .iter()
        .position(|column| column == "run_id")
        .unwrap();
    calls.rows[0][run_id] = BackupSqlValue::Text("missing-run".into());
    rechecksum(&mut package);

    let error = validate_backup(&package).unwrap_err();
    assert!(error
        .to_string()
        .contains("dangling reference agent_tool_calls.run_id=missing-run"));
}

#[test]
fn backup_creation_refuses_plaintext_secret_even_if_sql_bypassed_settings_api() {
    let dir = tempdir().unwrap();
    let conn = open_v2(dir.path().join("secret-leak.db"));
    conn.execute(
        "INSERT INTO settings(namespace,key,value_json,updated_at) VALUES ('ai','api_key',?1,?2)",
        rusqlite::params![
            serde_json::to_string("sk-plaintext-must-never-appear").unwrap(),
            "2026-01-01T00:00:00Z"
        ],
    )
    .unwrap();

    let error = create_backup_package(&conn, "secret-policy-test").unwrap_err();
    assert!(error.to_string().contains("secret material"));
}

include!("../../../developer/tests/rust/gemini_backup.rs");

#[test]
fn cross_device_restore_keeps_ai_reference_unavailable_until_key_is_reentered() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("source.db"));
    let config = AiConfigDto {
        id: "portable-openai".into(),
        config_name: "Portable OpenAI".into(),
        provider: "openai".into(),
        protocol: Default::default(),
        credential: Default::default(),
        base_url: "https://api.openai.com/v1".into(),
        default_model: "gpt-4o-mini".into(),
        is_default: false,
        is_enabled: true,
        has_secret: false,
    };
    upsert_ai_config(&source, &config).unwrap();
    put_secret_ref(
        &source,
        "ai.config.portable-openai.api_key",
        "keyring:source-device-only",
    )
    .unwrap();
    let configured = list_ai_configs(&source).unwrap().pop().unwrap();
    set_default_ai_config(&source, Some(&configured)).unwrap();
    let package = create_backup_package(&source, "cross-device").unwrap();

    let serialized = serde_json::to_string(&package).unwrap();
    assert!(
        !serialized.contains("sk-"),
        "backups never carry API key bytes"
    );
    assert!(serialized.contains("keyring:source-device-only"));

    let target = open_v2(dir.path().join("target.db"));
    let report = import_backup(&target, &package, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);

    // A different device has no matching OS-vault entry. The copied reference
    // remains metadata for same-device recovery, but cannot grant runtime use.
    assert!(
        reconcile_default_ai_config_with_secret_availability(&target, |_| false)
            .unwrap()
            .is_none()
    );
    let configs = list_ai_configs_with_secret_availability(&target, |_| false).unwrap();
    assert_eq!(configs.len(), 1);
    assert!(!configs[0].has_secret);
    assert!(!configs[0].is_default);
}

#[test]
fn old_format_package_is_rejected_without_touching_the_database() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("source.db"));
    seed_complete_user_state(&source);
    let target = open_v2(dir.path().join("target.db"));
    let before = create_backup_package(&target, "before").unwrap().database;
    for format in [0, 1, 22, 28, BACKUP_SCHEMA_VERSION + 1] {
        let mut package = create_backup_package(&source, "old-format").unwrap();
        package.manifest.schema_version = format;
        rechecksum(&mut package);
        assert!(validate_backup(&package).is_err());
        let report = import_backup(&target, &package, false).unwrap();
        assert!(!report.ok, "format {format} must be rejected");
        assert!(report.errors[0].contains(&format!("unsupported backup format {format}")));
        assert_eq!(create_backup_package(&target, "after").unwrap().database, before);
    }
}

#[test]
fn mismatched_database_schema_is_rejected_without_touching_the_database() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("source.db"));
    seed_complete_user_state(&source);
    let target = open_v2(dir.path().join("target.db"));
    let before = create_backup_package(&target, "before").unwrap().database;
    for (version, expected_error) in [
        (0, "unsupported backup database schema"),
        (1, "unsupported backup database schema"),
        (latest_version() as u32 + 1, "unsupported backup database schema"),
    ] {
        let mut package = create_backup_package(&source, "schema").unwrap();
        package.manifest.database_schema_version = version;
        rechecksum(&mut package);
        let report = import_backup(&target, &package, false).unwrap();
        assert!(!report.ok, "database schema {version} must be rejected");
        assert!(report.errors[0].contains(expected_error), "{:?}", report.errors);
        assert_eq!(create_backup_package(&target, "after").unwrap().database, before);
    }
}

#[test]
fn every_canonical_table_is_exported_and_restored() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("source.db"));
    seed_complete_user_state(&source);
    let package = create_backup_package(&source, "tables").unwrap();
    let names: Vec<&str> = package.database.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ielts_db::backup::CANONICAL_TABLES);
    let target = open_v2(dir.path().join("target.db"));
    assert!(import_backup(&target, &package, false).unwrap().ok);
    assert_eq!(create_backup_package(&target, "again").unwrap().database, package.database);
}

fn restored_profile_rows(conn: &Connection) -> (Vec<(String, bool)>, i64) {
    let mut stmt = conn.prepare("SELECT id, is_active FROM prompt_profiles ORDER BY id").unwrap();
    let profiles = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let items = conn.query_row("SELECT COUNT(*) FROM prompt_profile_items", [], |row| row.get(0)).unwrap();
    (profiles, items)
}

#[test]
fn prompt_profiles_survive_restore() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("source.db"));
    seed_complete_user_state(&source);
    let package = create_backup_package(&source, "profiles").unwrap();
    let target = open_v2(dir.path().join("target.db"));
    assert!(import_backup(&target, &package, false).unwrap().ok);
    let (profiles, items) = restored_profile_rows(&target);
    assert_eq!(profiles, vec![("pp-active".to_string(), true), ("pp-spare".to_string(), false)]);
    assert_eq!(items, 3);
}

fn mutate_profiles_package(source: &Connection, edit: impl FnOnce(&mut BackupPackage)) -> BackupPackage {
    let mut package = create_backup_package(source, "profiles-bad").unwrap();
    edit(&mut package);
    rechecksum(&mut package);
    package
}

fn assert_rejected_untouched(target: &Connection, package: &BackupPackage, needle: &str) {
    let before = create_backup_package(target, "before").unwrap().database;
    let report = import_backup(target, package, false).unwrap();
    assert!(!report.ok, "package must be rejected");
    assert!(report.errors.iter().any(|error| error.contains(needle)), "{:?}", report.errors);
    assert_eq!(create_backup_package(target, "after").unwrap().database, before);
}

#[test]
fn restore_rejects_two_active_prompt_profiles_and_bad_items() {
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("source.db"));
    seed_complete_user_state(&source);
    let target = open_v2(dir.path().join("target.db"));

    let two_active = mutate_profiles_package(&source, |package| {
        let table = package.database.iter_mut().find(|t| t.name == "prompt_profiles").unwrap();
        let active = table.columns.iter().position(|c| c == "is_active").unwrap();
        for row in &mut table.rows {
            row[active] = BackupSqlValue::Integer(1);
        }
    });
    assert_rejected_untouched(&target, &two_active, "more than one active prompt profile");

    let item_edit = |column: &'static str, value: BackupSqlValue| {
        mutate_profiles_package(&source, move |package| {
            let table = package.database.iter_mut().find(|t| t.name == "prompt_profile_items").unwrap();
            let at = table.columns.iter().position(|c| c == column).unwrap();
            table.rows[0][at] = value;
        })
    };
    assert_rejected_untouched(&target, &item_edit("point_id", BackupSqlValue::Text("nope.point".into())), "unknown prompt point");
    let too_long = BackupSqlValue::Text("x".repeat(9000));
    assert_rejected_untouched(&target, &item_edit("body", too_long), "exceeds its length limit");
}

/// A database exactly as releases 0.1.0 to 0.1.2 created it.
fn open_v9(path: impl Into<std::path::PathBuf>) -> Connection {
    let conn = open_connection(&DbOpenOptions::create(path.into())).unwrap();
    conn.execute_batch(include_str!("../migrations/0001_baseline.sql")).unwrap();
    conn.execute_batch(
        "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, name TEXT NOT NULL, applied_at TEXT NOT NULL);
         INSERT INTO schema_migrations VALUES (9, 'baseline', '2026-12-12T00:00:00Z');",
    )
    .unwrap();
    conn
}

fn seed_v9_daily_plans(conn: &Connection) {
    conn.execute_batch(
        r#"INSERT INTO study_plans (id, user_id, goal, available_minutes, created_at, updated_at) VALUES
          ('daily:2026-12-12', 'local', 'x', 45, '2026-12-12T01:00:00Z', '2026-12-12T09:00:00Z'),
          ('daily:2026-12-13', 'local', 'x', 15, '2026-12-13T01:00:00Z', '2026-12-13T01:00:00Z');
        INSERT INTO study_plan_items (id, plan_id, skill_probe, why_text, estimated_minutes, done, created_at) VALUES
          ('probe', 'daily:2026-12-12', '{"skillKey":"reading.tfng","probeKind":"novel_item","avoidAssetIds":["a"],"reasonCodes":[]}', 'why', 15, 0, '2026-12-12T01:00:00Z'),
          ('words', 'daily:2026-12-12', 'dictation', '听写一组', 10, 1, '2026-12-12T02:00:00Z'),
          ('chore', 'daily:2026-12-12', 'manual', '整理错题', 20, 0, '2026-12-12T03:00:00Z'),
          ('essay', 'daily:2026-12-13', 'writing', '写一篇', 15, 0, '2026-12-13T01:00:00Z');"#,
    )
    .unwrap();
}

/// Every row of every v9 table, so an upgrade can be compared cell by cell.
fn dump(conn: &Connection, tables: &[String]) -> Vec<(String, Vec<String>)> {
    tables
        .iter()
        .map(|table| {
            let mut stmt = conn.prepare(&format!("SELECT * FROM \"{table}\"")).unwrap();
            let width = stmt.column_count();
            let mut rows = stmt
                .query_map([], |row| {
                    (0..width)
                        .map(|index| row.get_ref(index).map(|value| format!("{value:?}")))
                        .collect::<Result<Vec<_>, _>>()
                        .map(|cells| cells.join("|"))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            rows.sort();
            (table.clone(), rows)
        })
        .collect()
}

fn table_names(conn: &Connection) -> Vec<String> {
    conn.prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name <> 'schema_migrations' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

type CarriedTask = (String, String, String, Option<String>, String, String, bool);

fn carried_tasks(conn: &Connection) -> Vec<CarriedTask> {
    conn.prepare("SELECT id, list_id, title, due_date, origin, status, armed_at IS NOT NULL FROM checklist_tasks ORDER BY created_at")
        .unwrap()
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn expected_tasks() -> Vec<CarriedTask> {
    let task = |id: &str, list: &str, title: &str, day: &str, origin: &str, status: &str, armed| {
        (id.into(), list.into(), title.into(), Some(day.into()), origin.into(), status.into(), armed)
    };
    vec![
        task("probe", "reading", "", "2026-12-12", "rule", "open", true),
        task("words", "vocabulary", "听写一组", "2026-12-12", "user", "done", true),
        task("chore", "inbox", "整理错题", "2026-12-12", "user", "open", false),
        task("essay", "writing", "写一篇", "2026-12-13", "user", "open",
            ielts_db::local_day::local_day_of(&chrono::Utc::now()).as_str() <= "2026-12-13"),
    ]
}

#[test]
fn v9_upgrade_and_restore_recover_same_day_receipts_beyond_the_live_lookback() {
    let dir = tempdir().unwrap();
    let mut source = open_v9(dir.path().join("v9.db"));
    let today = chrono::Local::now().date_naive();
    for (offset, id) in [(35, "old"), (2, "missed"), (1, "recent")] {
        let date = (today - chrono::Duration::days(offset)).to_string();
        let (start, _) = ielts_db::local_day::day_bounds(&date).unwrap();
        let plan = format!("daily:{date}");
        source.execute(
            "INSERT INTO study_plans(id,user_id,goal,available_minutes,created_at,updated_at)
             VALUES(?1,'local','plan',15,?2,?2)",
            [&plan, &start],
        ).unwrap();
        source.execute(
            "INSERT INTO study_plan_items(id,plan_id,skill_probe,why_text,estimated_minutes,created_at)
             VALUES(?1,?2,'writing','essay',15,?3)",
            [id, &plan, &start],
        ).unwrap();
        if id == "missed" {
            continue;
        }
        let at = (chrono::DateTime::parse_from_rfc3339(&start).unwrap() + chrono::Duration::hours(2)).to_rfc3339();
        source.execute(
            "INSERT INTO attempts(id,activity,mode,status,started_at,submitted_at,content_text,schema_version,created_at,updated_at)
             VALUES(?1,'writing','practice','submitted',?2,?3,'essay',1,?2,?3)",
            [id, &start, &at],
        ).unwrap();
    }
    let backup = create_backup_package(&source, "0.1.2").unwrap();
    let restored = open_v2(dir.path().join("restored.db"));
    assert!(import_backup(&restored, &backup, false).unwrap().ok);
    migrate(&mut source).unwrap();
    for conn in [&source, &restored] {
        let check = || conn.query_row(
            "SELECT count(*) FROM checklist_tasks t JOIN attempts a ON a.id=t.receipt_id
             WHERE t.id=a.id AND t.status='done' AND t.closed_at=a.submitted_at",
            [], |row| row.get::<_, usize>(0),
        ).unwrap();
        assert_eq!(check(), 2);
        ielts_db::checklist::apply(conn, ielts_db::checklist::Action::Read).unwrap();
        assert_eq!(check(), 2);
        let missed: bool = conn.query_row(
            "SELECT status='open' AND receipt_id IS NULL AND armed_at IS NULL FROM checklist_tasks WHERE id='missed'",
            [], |row| row.get(0),
        ).unwrap();
        assert!(missed);
    }
}

#[test]
fn upgrading_a_shipped_database_keeps_every_row_and_carries_daily_tasks() {
    let dir = tempdir().unwrap();
    let mut conn = open_v9(dir.path().join("v9.db"));
    seed_complete_user_state(&conn);
    seed_v9_daily_plans(&conn);
    let tables = table_names(&conn);
    let before = dump(&conn, &tables);
    assert_eq!(ielts_db::schema_state(&conn).unwrap(), ielts_db::SchemaState::Upgradable(9));

    assert_eq!(migrate(&mut conn).unwrap(), [10, 11, 12]);
    assert_eq!(carried_tasks(&conn), expected_tasks());
    let seeded = ielts_db::get_setting(&conn, "checklist", "seeded_day").unwrap().unwrap();
    assert_eq!(seeded.value, serde_json::json!("2026-12-13"));
    // That marker is the only row the upgrade adds to a shipped table.
    conn.execute("DELETE FROM settings WHERE namespace = 'checklist'", []).unwrap();
    for ((table, old), (_, new)) in before.iter().zip(dump(&conn, &tables)) {
        assert_eq!(*old, new, "{table}");
    }

    assert!(migrate(&mut conn).unwrap().is_empty());
    assert_eq!(carried_tasks(&conn).len(), 4);
}

#[test]
fn a_failed_upgrade_leaves_the_shipped_database_as_it_was() {
    let dir = tempdir().unwrap();
    let mut conn = open_v9(dir.path().join("v9.db"));
    seed_complete_user_state(&conn);
    seed_v9_daily_plans(&conn);
    // Collides halfway through the step, after its first table exists.
    conn.execute_batch("CREATE TABLE checklist_tasks (id TEXT);").unwrap();
    let tables = table_names(&conn);
    let before = dump(&conn, &tables);
    assert!(migrate(&mut conn).is_err());
    assert_eq!(ielts_db::current_version(&conn).unwrap(), 9);
    assert_eq!(table_names(&conn), tables);
    assert_eq!(dump(&conn, &tables), before);

    conn.execute_batch("DROP TABLE checklist_tasks;").unwrap();
    assert_eq!(migrate(&mut conn).unwrap(), [10, 11, 12]);
    assert_eq!(carried_tasks(&conn), expected_tasks());
}

#[test]
fn a_backup_made_by_a_shipped_release_restores_into_this_build() {
    let dir = tempdir().unwrap();
    let source = open_v9(dir.path().join("v9.db"));
    seed_complete_user_state(&source);
    seed_v9_daily_plans(&source);
    let package = create_backup_package(&source, "0.1.2").unwrap();
    assert_eq!(package.manifest.database_schema_version, 9);
    assert!(package.database.iter().all(|table| !table.name.starts_with("checklist_")));

    let target = open_v2(dir.path().join("target.db"));
    let dry_run = import_backup(&target, &package, true).unwrap();
    assert!(dry_run.ok, "{:?}", dry_run.errors);
    assert!(carried_tasks(&target).is_empty());
    for _ in 0..2 {
        let report = import_backup(&target, &package, false).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        assert_eq!(carried_tasks(&target), expected_tasks());
    }
    let restored = create_backup_package(&target, "now").unwrap();
    for table in package.database.iter().filter(|table| table.name != "settings") {
        assert_eq!(restored.database.iter().find(|t| t.name == table.name), Some(table), "{}", table.name);
    }
    let again = open_v2(dir.path().join("again.db"));
    assert!(import_backup(&again, &restored, false).unwrap().ok);
    assert_eq!(create_backup_package(&again, "now").unwrap().database, restored.database);
}

/// Version 9 scheduled each word once per list, with SM-2 numbers.
fn seed_v9_reviews(conn: &Connection) {
    conn.execute_batch(
        "INSERT INTO vocabulary_items (id, term, normalized_term, created_at, updated_at) VALUES
           ('w-lists', 'lists', 'lists', '2026-01-01', '2026-01-01'),
           ('w-nodue', 'nodue', 'nodue', '2026-01-01', '2026-01-01'),
           ('w-new', 'new', 'new', '2026-01-01', '2026-01-01'),
           ('w-long', 'long', 'long', '2026-01-01', '2026-01-01'),
           ('w-lapsed', 'lapsed', 'lapsed', '2026-01-01', '2026-01-01');
         INSERT INTO vocabulary_review_state (item_id, list_id, ease_factor, interval_days, repetitions, correct_count, lapses, due_at, last_reviewed_at) VALUES
           ('w-lists', '', 2.5, 3, 2, 2, 5, '2026-01-04T00:00:00Z', '2026-01-01T00:00:00Z'),
           ('w-lists', 'core', 2.0, 8, 1, 4, 1, '2026-01-13T00:00:00Z', '2026-01-05T00:00:00Z'),
           ('w-nodue', '', 2.5, 2, 1, 1, 0, NULL, '2026-02-01T00:00:00Z'),
           ('w-new', '', NULL, 1, 0, 0, 0, NULL, NULL),
           ('w-long', '', 3.0, 459, 6, 6, 0, '2027-04-01T00:00:00Z', '2026-01-02T00:00:00Z'),
           ('w-lapsed', '', 2.5, 1, 0, 0, 2, '2026-01-03T00:00:00Z', '2026-01-02T00:00:00Z');",
    )
    .unwrap();
}

type CarriedMemory = (String, i64, String, String, i64, i64, i64);

fn carried_memory(conn: &Connection) -> Vec<CarriedMemory> {
    conn.prepare("SELECT item_id, interval_days, due_at, last_reviewed_at, correct_count, lapses, last_grade FROM vocabulary_memory ORDER BY item_id")
        .unwrap()
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The latest review of a word in any list, its most lapses, and no row for a word never reviewed.
fn expected_memory() -> Vec<CarriedMemory> {
    let word = |id: &str, interval, due: &str, last: &str, correct, lapses, grade| {
        (id.into(), interval, due.into(), last.into(), correct, lapses, grade)
    };
    vec![
        word("w-lapsed", 1, "2026-01-03T00:00:00Z", "2026-01-02T00:00:00Z", 0, 2, 0),
        word("w-lists", 8, "2026-01-13T00:00:00Z", "2026-01-05T00:00:00Z", 4, 5, 2),
        word("w-long", 459, "2027-04-01T00:00:00Z", "2026-01-02T00:00:00Z", 6, 0, 2),
        word("w-nodue", 2, "2026-02-01T00:00:00Z", "2026-02-01T00:00:00Z", 1, 0, 2),
    ]
}

#[test]
fn upgrading_folds_a_words_lists_into_one_memory_and_leaves_the_old_rows() {
    let dir = tempdir().unwrap();
    let mut conn = open_v9(dir.path().join("v9.db"));
    seed_v9_reviews(&conn);
    let tables = table_names(&conn);
    let before = dump(&conn, &tables);

    assert_eq!(migrate(&mut conn).unwrap(), [10, 11, 12]);
    assert_eq!(carried_memory(&conn), expected_memory());
    conn.execute("DELETE FROM settings WHERE namespace = 'checklist'", []).unwrap();
    for ((table, old), (_, new)) in before.iter().zip(dump(&conn, &tables)) {
        assert_eq!(*old, new, "{table}");
    }
}

#[test]
fn a_shipped_backup_restores_to_the_same_word_memory_as_an_upgrade() {
    let dir = tempdir().unwrap();
    let mut source = open_v9(dir.path().join("v9.db"));
    seed_v9_reviews(&source);
    let package = create_backup_package(&source, "0.1.2").unwrap();
    assert!(package.database.iter().all(|table| table.name != "vocabulary_memory"));

    let target = open_v2(dir.path().join("target.db"));
    let report = import_backup(&target, &package, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    migrate(&mut source).unwrap();
    assert_eq!(carried_memory(&target), expected_memory());
    assert_eq!(carried_memory(&source), carried_memory(&target));
}
