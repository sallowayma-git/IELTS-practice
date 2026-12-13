//! Writing task type is an attempt fact, not a frontend display default.

use ielts_db::{
    list_history, migrate, open_connection, save_writing_draft, start_evaluation,
    submit_writing_attempt, DbOpenOptions, DeterministicProvider, StartEvaluationCommand,
};
use ielts_domain::domain::{Activity, AttemptMode, WritingTaskType};
use ielts_domain::dto::{ListHistoryQuery, SaveDraftCommand, SubmitAttemptCommand};
use tempfile::tempdir;

fn open_current() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("history.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn list_query(task_type: Option<WritingTaskType>) -> ListHistoryQuery {
    ListHistoryQuery {
        activity: Some(Activity::Writing),
        limit: 50,
        offset: 0,
        cursor: None,
        search: None,
        start_date: None,
        end_date: None,
        min_score: None,
        max_score: None,
        score_scale: None,
        task_type,
    }
}

fn draft_command(id: &str, task_type: WritingTaskType, key: &str) -> SaveDraftCommand {
    SaveDraftCommand {
        duration_ms: None,
        attempt_id: id.into(),
        activity: Activity::Writing,
        mode: AttemptMode::Freeform,
        asset_id: None,
        content_text: Some("A complete essay body with enough words to submit.".into()),
        prompt_snapshot: Some("Discuss both views and give your opinion.".into()),
        chart_facts: None,
        task_type: Some(task_type),
        idempotency_key: key.into(),
    }
}

#[test]
fn writing_task_type_is_persisted_projected_and_filterable() {
    let (_dir, conn) = open_current();

    save_writing_draft(
        &conn,
        &draft_command("attempt-task", WritingTaskType::Task1, "draft-task-1"),
    )
    .unwrap();
    // The same open draft can change task before submission; the canonical
    // attempt column must update with it rather than retaining a stale type.
    save_writing_draft(
        &conn,
        &draft_command("attempt-task", WritingTaskType::Task2, "draft-task-2"),
    )
    .unwrap();
    submit_writing_attempt(
        &conn,
        &SubmitAttemptCommand {
            attempt_id: "attempt-task".into(),
            idempotency_key: "submit-task".into(),
        },
    )
    .unwrap();

    let stored: String = conn
        .query_row(
            "SELECT task_type FROM attempts WHERE id = 'attempt-task'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, "task2");

    let submitted = list_history(&conn, &list_query(Some(WritingTaskType::Task2))).unwrap();
    assert!(submitted.items.is_empty());

    start_evaluation(
        &conn,
        &StartEvaluationCommand {
            attempt_id: "attempt-task".into(),
            idempotency_key: "evaluate-task".into(),
            task_type: Some("task2".into()),
            retry_of: None,
        },
        &DeterministicProvider,
    )
    .unwrap();

    let task1 = list_history(&conn, &list_query(Some(WritingTaskType::Task1))).unwrap();
    assert!(task1.items.is_empty());

    let task2 = list_history(&conn, &list_query(Some(WritingTaskType::Task2))).unwrap();
    assert_eq!(task2.total, 1);
    assert_eq!(task2.items[0].task_type, Some(WritingTaskType::Task2));
}

