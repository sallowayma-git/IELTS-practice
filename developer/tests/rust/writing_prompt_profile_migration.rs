#[test]
fn schema_two_writing_prompts_and_both_active_choices_survive_upgrade() {
    use ielts_domain::{WRITING_TASK1_SCORING, WRITING_TASK2_SCORING};
    use rusqlite::params;

    let mut conn = fresh();
    assert_eq!(apply_pending(&mut conn, &MIGRATIONS[..2]).unwrap(), [1, 2]);
    let long_guidance = "保".repeat(8001);
    let prompts = [
        (
            "task1-current",
            "task1",
            "charts",
            "Use the chart labels.",
            true,
            "2026-11-01",
        ),
        (
            "task2-current",
            "task2",
            "opinions",
            long_guidance.as_str(),
            true,
            "2026-11-02",
        ),
        (
            "task1-older",
            "task1",
            "past charts",
            "Prior Task 1\r\n guidance.",
            false,
            "2026-10-22",
        ),
        (
            "task2-older",
            "task2",
            "past opinions",
            "Prior Task 2 guidance.",
            false,
            "2026-10-23",
        ),
    ];
    for (id, task_type, version, body, is_active, updated_at) in prompts {
        conn.execute(
            "INSERT INTO writing_prompts (id, task_type, version, body, is_active, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, '2026-10-12', ?6)",
            params![id, task_type, version, body, is_active, updated_at],
        )
        .unwrap();
    }

    assert_eq!(
        migrate(&mut conn).unwrap(),
        (3..=latest_version()).collect::<Vec<_>>()
    );
    let state = crate::prompt_profiles_state(&conn).unwrap();
    let active_id = state.active_id.unwrap();
    assert_eq!(state.profiles.len(), 3);
    for (point_id, body, updated_at) in [
        (WRITING_TASK1_SCORING, "Use the chart labels.", "2026-11-01"),
        (WRITING_TASK2_SCORING, long_guidance.as_str(), "2026-11-02"),
    ] {
        let actual = crate::active_prompt_override(&conn, point_id).unwrap();
        assert_eq!(
            actual,
            Some((body.into(), active_id.clone(), updated_at.into()))
        );
    }
    for (id, point_id, body) in [
        (
            "legacy-writing:prompt:task1-older",
            WRITING_TASK1_SCORING,
            "Prior Task 1\r\n guidance.",
        ),
        (
            "legacy-writing:prompt:task2-older",
            WRITING_TASK2_SCORING,
            "Prior Task 2 guidance.",
        ),
    ] {
        let profile = state
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .unwrap();
        assert!(!profile.is_active);
        assert_eq!(profile.customized_points, [point_id]);
        let saved: String = conn
            .query_row(
                "SELECT body FROM prompt_profile_items WHERE profile_id = ?1 AND point_id = ?2",
                params![id, point_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(saved, body);
    }
    verify_idempotent(&mut conn).unwrap();
}

#[test]
fn upgrading_only_inactive_writing_prompts_keeps_them_inactive_after_the_first_save() {
    use ielts_domain::{WRITING_REVIEW, WRITING_TASK2_SCORING};

    let mut conn = fresh();
    apply_pending(&mut conn, &MIGRATIONS[..2]).unwrap();
    conn.execute(
        "INSERT INTO writing_prompts (id, task_type, version, body, is_active, created_at, updated_at)
         VALUES ('archived', 'task2', 'older', 'Keep this historical prompt.', 0, '2026-10-12', '2026-10-13')",
        [],
    )
    .unwrap();
    migrate(&mut conn).unwrap();

    let state = crate::prompt_profiles_state(&conn).unwrap();
    let default_id = state.active_id.unwrap();
    assert_eq!(state.profiles.len(), 2);
    let default = state
        .profiles
        .iter()
        .find(|profile| profile.is_active)
        .unwrap();
    assert!(default.name.is_none() && default.customized_points.is_empty());
    let archive = state
        .profiles
        .iter()
        .find(|profile| !profile.is_active)
        .unwrap();

    let saved =
        crate::prompt_profile_item_save(&conn, WRITING_REVIEW, "New review guidance.").unwrap();
    assert_eq!(saved.active_id.as_deref(), Some(default_id.as_str()));
    assert!(crate::active_prompt_override(&conn, WRITING_TASK2_SCORING)
        .unwrap()
        .is_none());
    assert_eq!(
        crate::prompt_profile_item_get(&conn, WRITING_REVIEW).unwrap(),
        "New review guidance."
    );

    crate::prompt_profile_activate(&conn, &archive.id).unwrap();
    assert_eq!(
        crate::prompt_profile_item_get(&conn, WRITING_TASK2_SCORING).unwrap(),
        "Keep this historical prompt."
    );
}
