use ielts_db::{
    activate_writing_prompt, active_writing_prompt, import_writing_prompts,
    list_writing_prompts, migrate, open_connection, upsert_writing_prompt,
    DbOpenOptions,
};
use ielts_domain::domain::WritingTaskType;
use ielts_domain::dto::{ImportWritingPromptsCommand, UpsertWritingPromptCommand};
use rusqlite::Connection;
use tempfile::tempdir;

fn open_db() -> (tempfile::TempDir, Connection) {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("prompts.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn prompt(
    id: &str,
    task_type: WritingTaskType,
    body: &str,
    is_active: Option<bool>,
) -> UpsertWritingPromptCommand {
    UpsertWritingPromptCommand {
        id: Some(id.into()),
        task_type,
        version: Some(format!("v-{id}")),
        body: body.into(),
        is_active,
    }
}

#[test]
fn activation_is_unique_per_task_and_update_preserves_omitted_state() {
    let (_dir, conn) = open_db();
    upsert_writing_prompt(
        &conn,
        &prompt(
            "task1-a",
            WritingTaskType::Task1,
            "FIRST TASK 1",
            Some(true),
        ),
    )
    .unwrap();
    upsert_writing_prompt(
        &conn,
        &prompt(
            "task1-b",
            WritingTaskType::Task1,
            "SECOND TASK 1",
            Some(true),
        ),
    )
    .unwrap();
    upsert_writing_prompt(
        &conn,
        &prompt("task2-a", WritingTaskType::Task2, "TASK 2", Some(true)),
    )
    .unwrap();

    let task1 = list_writing_prompts(&conn, Some(WritingTaskType::Task1)).unwrap();
    assert_eq!(task1.iter().filter(|item| item.is_active).count(), 1);
    assert_eq!(
        task1
            .iter()
            .find(|item| item.is_active)
            .map(|item| item.id.as_str()),
        Some("task1-b")
    );
    assert_eq!(
        active_writing_prompt(&conn, WritingTaskType::Task2)
            .unwrap()
            .as_ref()
            .map(|item| item.id.as_str()),
        Some("task2-a")
    );

    let updated = upsert_writing_prompt(
        &conn,
        &prompt("task1-b", WritingTaskType::Task1, "UPDATED TASK 1", None),
    )
    .unwrap();
    assert!(
        updated.is_active,
        "an omitted update must not silently deactivate"
    );

    let activated = activate_writing_prompt(&conn, "task1-a").unwrap();
    assert!(activated.is_active);
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM writing_prompts WHERE task_type = 'task1' AND is_active = 1",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap(),
        1
    );
    assert!(
        conn.execute(
            "UPDATE writing_prompts SET is_active = 1 WHERE id = 'task1-b'",
            []
        )
        .is_err(),
        "the SQLite partial unique index, not the Vue adapter, is the last line of defence"
    );
}

#[test]
fn invalid_multi_active_import_rolls_back_without_partial_prompt_bank() {
    let (_dir, conn) = open_db();
    let result = import_writing_prompts(
        &conn,
        &ImportWritingPromptsCommand {
            prompts: vec![
                prompt("one", WritingTaskType::Task1, "ONE", Some(true)),
                prompt("two", WritingTaskType::Task1, "TWO", Some(true)),
            ],
        },
    );
    assert!(result.is_err());
    assert!(list_writing_prompts(&conn, None).unwrap().is_empty());
}
