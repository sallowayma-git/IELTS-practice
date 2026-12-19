use super::*;
use serde_json::json;

fn database() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    crate::migrate::migrate(&mut conn).unwrap();
    conn
}

fn selections() -> Vec<RemoteSuiteSelection> {
    (1..=3)
        .map(|part| RemoteSuiteSelection {
            part,
            provider: if part == 2 {
                RemoteSuiteProvider::Local
            } else {
                RemoteSuiteProvider::Jiufen
            },
            title: format!("Passage {part}"),
            unit_id: format!("unit-{part}"),
        })
        .collect()
}

fn snapshot(part: u8) -> RemoteSuiteSnapshot {
    RemoteSuiteSnapshot {
        asset_id: format!("asset-{part}"),
        fingerprint: "first-revision".into(),
        asset: None,
        payload: json!({"examId": format!("asset-{part}"), "passage": format!("text {part}")}),
    }
}

fn receipt(part: u8) -> RemoteSuiteResult {
    RemoteSuiteResult {
        receipt_id: (part != 2).then(|| format!("receipt-{part}")),
        correct_count: u32::from(part),
        total_count: u32::from(part) + 9,
        review: json!({"answerKey":{"q1":"right"}}),
    }
}

#[test]
fn suite_keeps_owned_immutable_snapshots_in_order_and_retries_creation() {
    let conn = database();
    let mut chosen = selections();
    chosen.reverse();
    let session = create(&conn, "owner-a", &chosen, "new-suite").unwrap();
    let id = &session.summary.id;
    assert_eq!(session.parts[0].selection.part, 1);
    assert_eq!(session.parts[2].selection.part, 3);
    assert_eq!(
        create(&conn, "owner-a", &selections(), "new-suite")
            .unwrap()
            .summary
            .id,
        *id
    );
    chosen[0].unit_id = "different-unit".into();
    assert!(create(&conn, "owner-a", &chosen, "new-suite").is_err());
    assert!(get(&conn, "owner-b", id).is_err());
    assert!(list(&conn, "owner-b").unwrap().is_empty());
    assert!(save_snapshot(&conn, "owner-b", id, 1, &snapshot(1)).is_err());
    assert!(save_snapshot(&conn, "owner-a", id, 2, &snapshot(2)).is_err());
    assert!(begin_submit(&conn, "owner-a", id, 1, &json!({}), 0).is_err());

    record_load_error(&conn, "owner-a", id, 1, "network unavailable").unwrap();
    assert_eq!(
        get(&conn, "owner-a", id).unwrap().parts[0]
            .load_error
            .as_deref(),
        Some("network unavailable")
    );
    save_snapshot(&conn, "owner-a", id, 1, &snapshot(1)).unwrap();
    record_load_error(&conn, "owner-a", id, 1, "late error").unwrap();
    let ready = get(&conn, "owner-a", id).unwrap();
    assert!(ready.parts[0].load_error.is_none());
    assert!(ready.parts[1].snapshot.is_none());
    let mut replacement = snapshot(1);
    replacement.fingerprint = "new-version".into();
    assert!(save_snapshot(&conn, "owner-a", id, 1, &replacement).is_err());
    assert!(restart(&conn, "owner-a", id, "redo").is_err());
}

#[test]
fn progress_tracks_errors_and_retries_without_touching_the_previous_snapshot() {
    let conn = database();
    let session = create(&conn, "owner", &selections(), "progress").unwrap();
    let id = &session.summary.id;
    save_snapshot(&conn, "owner", id, 1, &snapshot(1)).unwrap();
    record_load_error(&conn, "owner", id, 2, "timeout").unwrap();
    assert_eq!(load_progress(&conn, "owner", id).unwrap(), (1, true));
    assert!(load_progress(&conn, "another", id).is_err());
    assert!(reset_load_errors(&conn, "another", id).is_err());
    reset_load_errors(&conn, "owner", id).unwrap();
    assert_eq!(load_progress(&conn, "owner", id).unwrap(), (1, false));
    save_snapshot(&conn, "owner", id, 2, &snapshot(2)).unwrap();
    record_load_error(&conn, "owner", id, 3, "timeout").unwrap();
    reset_load_errors(&conn, "owner", id).unwrap();
    assert_eq!(load_progress(&conn, "owner", id).unwrap(), (2, false));
    save_snapshot(&conn, "owner", id, 3, &snapshot(3)).unwrap();
    assert_eq!(load_progress(&conn, "owner", id).unwrap(), (3, false));
}

#[test]
fn suite_recovers_frozen_submissions_preserves_attempts_and_round_trips_backup() {
    let conn = database();
    let session = create(&conn, "owner-a", &selections(), "new-suite").unwrap();
    let id = &session.summary.id;
    for part in 1..=3 {
        save_snapshot(&conn, "owner-a", id, part, &snapshot(part)).unwrap();
    }
    let answers = json!({"q1":"first", "q2":"saved fill-in"});
    let late_answers = json!({"q1":"late"});
    save_draft(&conn, "owner-a", id, 1, Some(&answers), 30).unwrap();
    save_draft(&conn, "owner-a", id, 1, Some(&late_answers), 29).unwrap();
    assert!(save_draft(&conn, "owner-b", id, 1, None, 100).is_err());
    assert!(save_draft(&conn, "owner-a", id, 1, Some(&json!("invalid")), 100).is_err());
    save_draft(&conn, "owner-a", id, 1, None, 32).unwrap();
    let checkpoint = get(&conn, "owner-a", id).unwrap();
    assert_eq!(checkpoint.parts[0].answers, answers);
    assert_eq!(checkpoint.parts[0].duration_ms, 32);
    let frozen = begin_submit(&conn, "owner-a", id, 1, &answers, 33).unwrap();
    save_draft(&conn, "owner-a", id, 1, Some(&late_answers), 70).unwrap();
    save_draft(&conn, "owner-a", id, 1, None, 71).unwrap();
    let retry = begin_submit(&conn, "owner-a", id, 1, &late_answers, 72).unwrap();
    assert_eq!(retry.answers, answers);
    assert_eq!(retry.duration_ms, 33);
    assert_eq!(frozen.submission_id, retry.submission_id);

    release_unposted(&conn, "owner-a", id, 1).unwrap();
    let editable = get(&conn, "owner-a", id).unwrap();
    assert!(!editable.parts[0].submitting);
    assert_eq!(editable.parts[0].answers, answers);
    let resubmission = begin_submit(&conn, "owner-a", id, 1, &answers, 33).unwrap();
    assert_eq!(resubmission.submission_id, frozen.submission_id);

    finish_submit(&conn, "owner-a", id, 1, &receipt(1)).unwrap();
    release_unposted(&conn, "owner-a", id, 1).unwrap();
    finish_submit(&conn, "owner-a", id, 1, &receipt(1)).unwrap();
    assert!(finish_submit(&conn, "owner-a", id, 1, &receipt(3)).is_err());
    assert_eq!(
        get(&conn, "owner-a", id).unwrap().summary.correct_count,
        None
    );
    for part in [2, 3] {
        begin_submit(&conn, "owner-a", id, part, &answers, 20).unwrap();
        finish_submit(&conn, "owner-a", id, part, &receipt(part)).unwrap();
    }
    let completed = get(&conn, "owner-a", id).unwrap();
    assert_eq!(completed.summary.status, "completed");
    assert_eq!(completed.summary.correct_count, Some(6));
    assert_eq!(completed.summary.total_count, Some(33));
    assert_eq!(list(&conn, "owner-a").unwrap()[0].correct_count, Some(6));
    assert!(conn
        .execute("DELETE FROM remote_reading_suites", [])
        .is_err());
    assert!(conn
        .execute("DELETE FROM remote_reading_suite_parts", [])
        .is_err());

    let retry = restart(&conn, "owner-a", id, "redo").unwrap();
    assert_eq!(
        restart(&conn, "owner-a", id, "redo").unwrap().summary.id,
        retry.summary.id
    );
    assert_ne!(retry.summary.id, *id);
    assert_eq!(retry.summary.status, "active");
    for (new, old) in retry.parts.iter().zip(completed.parts) {
        assert_ne!(new.submission_id, old.submission_id);
        assert_eq!(
            new.snapshot.as_ref().unwrap().payload,
            old.snapshot.unwrap().payload
        );
        assert!(new.result.is_none());
        assert_eq!(new.answers, json!({}));
    }
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM remote_reading_suite_snapshots",
            [],
            |row| row.get::<_, u32>(0)
        )
        .unwrap(),
        3
    );

    let backup = crate::create_backup_package(&conn, "test").unwrap();
    let restored = database();
    assert!(crate::import_backup(&restored, &backup, false).unwrap().ok);
    let restored_session = get(&restored, "owner-a", id).unwrap();
    assert_eq!(restored_session.summary.total_count, Some(33));
    assert_eq!(restored_session.parts[0].result.as_ref(), Some(&receipt(1)));
    assert_eq!(
        restored_session.parts[0].snapshot.as_ref().unwrap().payload,
        snapshot(1).payload
    );
}
