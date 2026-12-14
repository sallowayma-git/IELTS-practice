use super::*;
use crate::writing::evaluation::{prepare_evaluation, StartEvaluationCommand};
use ielts_domain::dto::{SaveDraftCommand, SubmitAttemptCommand, UpsertWritingTopicCommand};

const CHART: &str = "data:image/png;base64,YQ==";
const ESSAY: &str = "This is the saved part of the essay.";

fn opening_time() -> DateTime<Utc> {
    "2026-11-30T15:00:00.000Z".parse().unwrap()
}

fn database() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    crate::migrate(&mut conn).unwrap();
    conn
}

fn topic(task: WritingTaskType) -> UpsertWritingTopicCommand {
    let task1 = task == WritingTaskType::Task1;
    UpsertWritingTopicCommand {
        id: Some(if task1 { "sim-task1" } else { "sim-task2" }.into()),
        task_type: task,
        category: "Travel".into(),
        difficulty: 3,
        title_json: serde_json::json!({"type":"doc","content":[
            {"type":"paragraph","content":[{"type":"text","text":"A question."}]},
            {"type":"paragraph","content":[{"type":"text","text":"Give your reasons."}]}
        ]})
        .to_string(),
        image_path: task1.then(|| CHART.into()),
        chart_facts: task1.then(|| "100 people".into()),
        is_official: None,
    }
}

fn start_command() -> StartWritingSimulation {
    StartWritingSimulation {
        request_id: "fixture-start".into(),
        task1_topic_id: "sim-task1".into(),
        task2_topic_id: "sim-task2".into(),
    }
}

fn start(conn: &Connection) -> WritingSimulationResponse {
    crate::upsert_writing_topic(conn, &topic(WritingTaskType::Task1)).unwrap();
    crate::upsert_writing_topic(conn, &topic(WritingTaskType::Task2)).unwrap();
    start_at(conn, &start_command(), opening_time).unwrap()
}

fn draft(expected_revision: u64, content: &str) -> WritingSimulationDraftChange {
    WritingSimulationDraftChange {
        expected_revision,
        content_text: content.into(),
    }
}

fn save(
    id: &str,
    task_type: WritingTaskType,
    expected_revision: u64,
    content: &str,
) -> SaveWritingSimulation {
    SaveWritingSimulation {
        simulation_id: id.into(),
        task_type,
        draft: draft(expected_revision, content),
    }
}

fn submit(
    id: &str,
    task1: WritingSimulationDraftChange,
    task2: WritingSimulationDraftChange,
) -> SubmitWritingSimulation {
    SubmitWritingSimulation {
        simulation_id: id.into(),
        final_drafts: Some(FinalWritingSimulationDrafts { task1, task2 }),
    }
}

fn evaluation(attempt_id: &str) -> StartEvaluationCommand {
    StartEvaluationCommand {
        attempt_id: attempt_id.into(),
        idempotency_key: format!("score-{attempt_id}"),
        task_type: None,
        retry_of: None,
    }
}

#[test]
fn fixes_pair_prompt_and_chart_at_start_and_keeps_single_write_out() {
    let conn = database();
    let simulation = start(&conn);
    let first = simulation.task1.unwrap();
    let second = simulation.task2.unwrap();
    let original = first.content.as_ref().unwrap();
    assert_eq!(original.prompt_text, "A question.\n\nGive your reasons.");
    assert_eq!(
        original.chart_image.as_ref().and_then(Option::as_deref),
        Some(CHART)
    );
    assert_eq!(original.chart_facts.as_deref(), Some("100 people"));

    let now = || opening_time() + Duration::minutes(1);
    let duplicate = start_at(&conn, &start_command(), now).unwrap();
    assert_eq!(duplicate.id, simulation.id);
    assert_eq!(duplicate.deadline_at, simulation.deadline_at);
    assert_eq!(duplicate.task2.unwrap().attempt_id, second.attempt_id);
    let mut swapped = start_command();
    swapped.request_id = "wrong-pair".into();
    swapped.task1_topic_id = swapped.task2_topic_id.clone();
    assert!(start_at(&conn, &swapped, now).is_err());
    let count: u32 = conn
        .query_row("SELECT COUNT(*) FROM attempts", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 2);

    let mut edited = topic(WritingTaskType::Task1);
    edited.category = "Science".into();
    edited.chart_facts = Some("An edited chart".into());
    edited.image_path = None;
    crate::upsert_writing_topic(&conn, &edited).unwrap();
    let saved = save_at(
        &conn,
        &save(&simulation.id, WritingTaskType::Task1, 0, ESSAY),
        now,
    )
    .unwrap();
    let wire_save = serde_json::to_value(&saved).unwrap();
    assert!(wire_save["task1"].get("chartImage").is_none());
    assert_eq!(saved.task1.unwrap().revision, 1);

    let ordinary_save = SaveDraftCommand {
        duration_ms: None,
        attempt_id: first.attempt_id.clone(),
        activity: Activity::Writing,
        mode: AttemptMode::Bank,
        asset_id: Some(first.topic_id.clone()),
        content_text: Some("Changed outside simulation".into()),
        prompt_snapshot: None,
        chart_facts: None,
        task_type: Some(WritingTaskType::Task1),
        idempotency_key: "old-single-save".into(),
    };
    assert!(crate::save_writing_draft(&conn, &ordinary_save).is_err());
    assert!(crate::submit_writing_attempt(
        &conn,
        &SubmitAttemptCommand {
            attempt_id: first.attempt_id.clone(),
            idempotency_key: "old-single-submit".into(),
        }
    )
    .is_err());
    assert!(prepare_evaluation(&conn, &evaluation(&first.attempt_id), "local", "stable").is_err());

    let finished = submit_at(
        &conn,
        &submit(&simulation.id, draft(1, ESSAY), draft(0, "")),
        now,
    )
    .unwrap();
    assert_eq!(finished.submitted_by.as_deref(), Some("manual"));
    assert_eq!(finished.task2.unwrap().status, "unanswered");
    let task = finished.task1.unwrap();
    assert_eq!(task.status, "submitted");
    assert_eq!(
        task.content
            .unwrap()
            .chart_image
            .as_ref()
            .and_then(Option::as_deref),
        Some(CHART)
    );
    let prepared =
        prepare_evaluation(&conn, &evaluation(&first.attempt_id), "local", "stable").unwrap();
    assert_eq!(prepared.essay, ESSAY);
    assert_eq!(
        prepared.prompt.as_deref(),
        Some(original.prompt_text.as_str())
    );
    assert_eq!(prepared.chart_facts.as_deref(), Some("100 people"));
    assert_eq!(prepared.topic_category.as_deref(), Some("Travel"));
    assert!(prepare_evaluation(&conn, &evaluation(&second.attempt_id), "local", "stable").is_err());
}

#[test]
fn timeout_uses_original_deadline_and_ignores_late_upload_of_both_bodies() {
    let conn = database();
    let simulation = start(&conn);
    let last_minute = || opening_time() + Duration::minutes(59);
    let deadline = || opening_time() + Duration::hours(1);
    let stored = save_at(
        &conn,
        &save(&simulation.id, WritingTaskType::Task1, 0, ESSAY),
        last_minute,
    )
    .unwrap();
    assert_eq!(stored.task1.unwrap().revision, 1);
    let final_drafts = submit(
        &simulation.id,
        draft(1, "Too late"),
        draft(0, "Late second essay"),
    );
    let at_deadline = submit_at(&conn, &final_drafts, deadline).unwrap();
    assert_eq!(
        at_deadline.submitted_at.as_deref(),
        Some(simulation.deadline_at.as_str())
    );
    assert_eq!(at_deadline.submitted_by.as_deref(), Some("timeout"));
    assert_eq!(
        at_deadline.task1.unwrap().content.unwrap().content_text,
        ESSAY
    );
    assert_eq!(at_deadline.task2.unwrap().status, "unanswered");
    let after_restart = || opening_time() + Duration::days(2);
    let after = save_at(
        &conn,
        &save(&simulation.id, WritingTaskType::Task2, 0, "Late edit"),
        after_restart,
    )
    .unwrap();
    assert_eq!(after.submitted_at, at_deadline.submitted_at);
    assert!(after
        .task2
        .unwrap()
        .content
        .unwrap()
        .content_text
        .is_empty());
    let times: u32 = conn
        .query_row(
            "SELECT COUNT(*) FROM attempts WHERE submitted_at=?1",
            [&simulation.deadline_at],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(times, 2);
    let page = list_at(&conn, 20, 0, after_restart).unwrap();
    assert_eq!(page.total, 1);
    assert!(page.items[0].task1.as_ref().unwrap().content.is_none());
}

#[test]
fn manual_submission_rolls_back_both_on_conflict_and_accepts_exact_replay() {
    let conn = database();
    let simulation = start(&conn);
    let now = || opening_time() + Duration::minutes(30);
    let second = save(&simulation.id, WritingTaskType::Task2, 0, "Saved second");
    save_at(&conn, &second, now).unwrap();
    assert_eq!(
        save_at(&conn, &second, now)
            .unwrap()
            .task2
            .unwrap()
            .revision,
        1
    );

    let stale = submit(
        &simulation.id,
        draft(0, "First content"),
        draft(0, "Stale second"),
    );
    assert!(matches!(
        submit_at(&conn, &stale, now),
        Err(DbError::WritingSimulationRevisionConflict)
    ));
    let open = observe(
        &conn,
        &simulation.id,
        now,
        Payload::Detail,
        |_, _, _| Ok(()),
    )
    .unwrap();
    assert!(open.submitted_at.is_none());
    let first = open.task1.unwrap();
    assert_eq!(first.revision, 0);
    assert!(first.content.unwrap().content_text.is_empty());

    let exact = submit(
        &simulation.id,
        draft(0, "First content"),
        draft(1, "Latest second"),
    );
    let sealed = submit_at(&conn, &exact, now).unwrap();
    assert_eq!(sealed.task1.unwrap().revision, 1);
    assert_eq!(sealed.task2.unwrap().revision, 2);
    let replay = submit_at(&conn, &exact, || opening_time() + Duration::days(1)).unwrap();
    assert_eq!(replay.submitted_at, sealed.submitted_at);
    assert_eq!(
        replay.task2.unwrap().content.unwrap().content_text,
        "Latest second"
    );
}

#[test]
fn backup_restores_same_active_deadline() {
    let conn = database();
    let simulation = start(&conn);
    let now = || opening_time() + Duration::minutes(17);
    save_at(
        &conn,
        &save(&simulation.id, WritingTaskType::Task1, 0, ESSAY),
        now,
    )
    .unwrap();
    let simulation_package = crate::create_backup_package(&conn, "fixture").unwrap();
    assert_eq!(simulation_package.manifest.database_schema_version, u32::try_from(crate::latest_version()).unwrap());
    let restored = database();
    let report = crate::import_backup(&restored, &simulation_package, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    let open = observe(
        &restored,
        &simulation.id,
        now,
        Payload::Detail,
        |_, _, _| Ok(()),
    )
    .unwrap();
    assert_eq!(open.deadline_at, simulation.deadline_at);
    assert_eq!(open.task1.unwrap().content.unwrap().content_text, ESSAY);
    let expired = list_at(&restored, 20, 0, || opening_time() + Duration::hours(2)).unwrap();
    assert_eq!(
        expired.items[0].submitted_at.as_deref(),
        Some(simulation.deadline_at.as_str())
    );
}

#[test]
fn protects_open_attempts_and_preserves_sibling_on_history_deletion() {
    let conn = database();
    let simulation = start(&conn);
    let attempt_id = simulation.task1.unwrap().attempt_id;
    assert!(crate::delete_attempt(&conn, &attempt_id).is_err());
    let now = || opening_time() + Duration::minutes(10);
    let done = submit_at(
        &conn,
        &submit(&simulation.id, draft(0, "First"), draft(0, "Second")),
        now,
    )
    .unwrap();
    conn.execute(
        "UPDATE attempts SET status='completed',completed_at=submitted_at WHERE id=?1",
        [&attempt_id],
    )
    .unwrap();
    assert_eq!(
        crate::delete_history_attempts(&conn, &[attempt_id]).unwrap(),
        1
    );
    let remaining = observe(
        &conn,
        &simulation.id,
        now,
        Payload::Detail,
        |_, _, _| Ok(()),
    )
    .unwrap();
    assert!(remaining.task1.is_none());
    let remaining_id = remaining.task2.unwrap().attempt_id;
    assert_eq!(remaining_id, done.task2.unwrap().attempt_id);
    conn.execute(
        "UPDATE attempts SET status='completed',completed_at=submitted_at WHERE id=?1",
        [&remaining_id],
    )
    .unwrap();
    assert_eq!(
        crate::delete_history_attempts(&conn, &[remaining_id]).unwrap(),
        1
    );
    assert_eq!(list_at(&conn, 20, 0, now).unwrap().total, 0);
}
