//! Native writing-history statistics must derive from completed evaluation rows,
//! never from a frontend page scan or an obsolete HTTP response shape.

use ielts_domain::domain::{Activity, AttemptMode, WritingTaskType};
use ielts_domain::dto::{
    HistoryExportFormat, SaveDraftCommand, SubmitAttemptCommand, WritingHistoryStatisticsQuery,
    WritingHistoryStatisticsRange, WritingScoreV4,
};
use tempfile::tempdir;

use ielts_db::{
    migrate, open_connection, save_writing_draft, start_evaluation, submit_writing_attempt,
    writing_history_statistics, DbOpenOptions, DeterministicProvider, StartEvaluationCommand,
};

fn open_db() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempdir().unwrap();
    let mut conn =
        open_connection(&DbOpenOptions::create(dir.path().join("history-stats.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn complete(conn: &rusqlite::Connection, id: &str, task_type: WritingTaskType, essay: &str, offline: bool) {
    save_writing_draft(
        conn,
        &SaveDraftCommand {
            duration_ms: None,
            attempt_id: id.into(),
            activity: Activity::Writing,
            mode: AttemptMode::Freeform,
            asset_id: None,
            content_text: Some(essay.into()),
            prompt_snapshot: Some("Discuss both views and give your opinion.".into()),
            chart_facts: None,
            task_type: Some(task_type),
            idempotency_key: format!("draft-{id}"),
        },
    )
    .unwrap();
    submit_writing_attempt(
        conn,
        &SubmitAttemptCommand {
            attempt_id: id.into(),
            idempotency_key: format!("submit-{id}"),
        },
    )
    .unwrap();
    let request = StartEvaluationCommand {
        attempt_id: id.into(),
        idempotency_key: format!("evaluate-{id}"),
        task_type: Some(match task_type {
            WritingTaskType::Task1 => "task1".into(),
            WritingTaskType::Task2 => "task2".into(),
        }),
        retry_of: None,
    };
    if offline {
        start_evaluation(conn, &request, &DeterministicProvider).unwrap();
        return;
    }
    let prepared = ielts_db::prepare_evaluation(conn, &request, "openai-compatible", "fixture-model").unwrap();
    let score = WritingScoreV4 {
        overall: 6.0, task_response: 6.0, coherence: 6.5, lexical: 5.5, grammar: 6.0,
    };
    ielts_db::finish_evaluation(conn, &prepared, Ok(score), None, Some(Default::default()), None, None).unwrap();
}

#[test]
fn statistics_return_native_criterion_totals_and_latest_snapshot() {
    let (_dir, conn) = open_db();
    complete(
        &conn,
        "stats-task1",
        WritingTaskType::Task1,
        &"Task 1 data overview. ".repeat(80),
        false,
    );
    complete(
        &conn,
        "stats-task2",
        WritingTaskType::Task2,
        &"Task 2 argument development. ".repeat(100),
        false,
    );

    let all = writing_history_statistics(
        &conn,
        &WritingHistoryStatisticsQuery {
            range: WritingHistoryStatisticsRange::All,
        },
    )
    .unwrap();
    assert_eq!(all.count, 2);
    assert!(all.latest.is_some());
    assert!(all.average.is_some());
    assert!(all
        .average
        .as_ref()
        .is_some_and(|score| score.task_response > 0.0 && score.grammar > 0.0));

    let task1 = writing_history_statistics(
        &conn,
        &WritingHistoryStatisticsQuery {
            range: WritingHistoryStatisticsRange::Task1,
        },
    )
    .unwrap();
    assert_eq!(task1.count, 1);
    assert_eq!(task1.latest.unwrap().task_type, WritingTaskType::Task1);

    let monthly = writing_history_statistics(
        &conn,
        &WritingHistoryStatisticsQuery {
            range: WritingHistoryStatisticsRange::Monthly,
        },
    )
    .unwrap();
    assert_eq!(monthly.count, 2);
}

#[test]
fn offline_estimates_remain_visible_but_do_not_enter_any_history_score_series() {
    let (_dir, conn) = open_db();
    complete(&conn, "model", WritingTaskType::Task2, &"word ".repeat(55), false);
    complete(&conn, "offline", WritingTaskType::Task2, &"word ".repeat(55), true);
    // Legacy rows may retain the provider only on the exact completion event.
    conn.execute(
        "UPDATE writing_evaluations SET provider_id=NULL,
            result_json=json_remove(result_json,'$.offlineWordCountEstimate')
         WHERE attempt_id='offline'",
        [],
    ).unwrap();
    let filters = serde_json::json!({"activity": "writing"});
    let page = ielts_db::list_history_records(&conn, &serde_json::from_value(filters.clone()).unwrap()).unwrap();
    assert_eq!(page.total, 2);
    let estimate = page.items.iter().find(|item| item.id == "offline").unwrap();
    assert_eq!(estimate.score_estimate, Some(true));
    assert_eq!(estimate.score_value, Some(8.0));
    assert_eq!(estimate.score_display, "8.0");
    assert_eq!(page.items.iter().find(|item| item.id=="model").unwrap().score_estimate, None);
    let detail = ielts_db::get_history_detail(&conn, "offline").unwrap();
    assert_eq!(detail.evaluation_provider.as_deref(), Some("deterministic"));
    assert_eq!(detail.summary.score_estimate, Some(true));
    assert_eq!(detail.attempt.score_value, Some(8.0));
    for format in [HistoryExportFormat::Csv, HistoryExportFormat::Markdown] {
        assert!(ielts_db::export_history(&conn, format, None).unwrap().body.contains("8.0 (offline estimate)"));
    }
    let stats = writing_history_statistics(
        &conn, &WritingHistoryStatisticsQuery { range: WritingHistoryStatisticsRange::All },
    ).unwrap();
    assert_eq!(stats.count, 1);
    assert_eq!(stats.average.unwrap().lexical, 5.5);
    let widget = |projection: &str| {
        let query = serde_json::json!({"projection": projection, "filters": filters});
        ielts_db::widget_metrics(&conn, serde_json::from_value(query).unwrap()).unwrap()
    };
    let summary = widget("summary");
    assert_eq!(summary[0]["count"], 2);
    assert_eq!(summary[0]["scored"], 1);
    assert_eq!(summary[0]["sum"], 6.0);
    let scores = widget("scores");
    assert_eq!(scores.as_array().unwrap().len(), 1);
    assert_eq!(scores[0]["value"], 6.0);
    assert_eq!(widget("stability")[0]["n"], 1);
    let hours = widget("hours");
    assert_eq!(hours.as_array().unwrap().len(), 1);
    assert_eq!(hours[0]["n"], 1);
    assert_eq!(hours[0]["value"], 6.0);
}

#[test]
fn synced_estimates_remain_excluded_without_transferring_provider_configuration() {
    use ielts_db::device_sync::{digest, export, prepare, Outcome};

    let (_source_dir, source) = open_db();
    let (_peer_dir, peer) = open_db();
    peer.execute("INSERT INTO sync_binding VALUES(1,'test',1)", []).unwrap();

    for (id, offline) in [("model", false), ("offline", true)] {
        complete(&source, id, WritingTaskType::Task2, &"word ".repeat(55), offline);
        let key = format!("a:{id}");
        let record = export(&source, &key).unwrap().unwrap();
        let revision = digest(&record).unwrap();
        for expected in [Outcome::Applied, Outcome::Settled] {
            let receive = prepare(&key, &revision, &record).unwrap();
            assert_eq!(receive(&peer, "test").unwrap(), expected);
        }
        let returned = export(&peer, &key).unwrap().unwrap();
        assert_eq!(digest(&returned).unwrap(), revision);
        let marker: Option<String> = peer.query_row(
            "SELECT json_type(e.result_json, '$.offlineWordCountEstimate')
               FROM writing_evaluations e JOIN learning_events ev ON ev.source_id=e.id
              WHERE e.attempt_id=?1 AND e.provider_id IS NULL AND e.model IS NULL
                AND ev.event_type='writing_evaluation_completed'
                AND json_type(ev.payload_json, '$.providerId') IS NULL
                AND json_type(ev.payload_json, '$.model') IS NULL",
            [id],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(marker.as_deref(), offline.then_some("true"));
        let detail = ielts_db::get_history_detail(&peer, id).unwrap();
        assert_eq!(detail.summary.score_estimate, offline.then_some(true));
    }

    let stats = writing_history_statistics(
        &peer, &WritingHistoryStatisticsQuery { range: WritingHistoryStatisticsRange::All },
    ).unwrap();
    assert_eq!(stats.count, 1);
    assert_eq!(stats.average.unwrap().lexical, 5.5);
    ielts_db::learning_observations_rebuild(&peer).unwrap();
    let excluded: i64 = peer.query_row(
        "SELECT COUNT(*) FROM learner_observations
          WHERE observation_type='writing.evaluation.overall_band' AND scope_key='offline'
            AND json_extract(payload_json,'$.isEstimate')=1 AND evidence_strength=0",
        [],
        |row| row.get(0),
    ).unwrap();
    assert_eq!(excluded, 1);

    // Pin both completions to one local day even when the test spans midnight.
    let now = chrono::Local::now();
    peer.execute(
        "UPDATE writing_evaluations SET completed_at=?1",
        [now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)],
    ).unwrap();
    let facts = ielts_db::build_daily_facts(&peer, "local", &now.date_naive().to_string()).unwrap();
    assert_eq!(facts.writing_eval_summary.completed, 2);
    assert_eq!(facts.writing_eval_summary.scored, Some(1));
    assert_eq!(facts.writing_eval_summary.average_band, Some(6.0));
}
