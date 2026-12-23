use std::io;

use ielts_db::practice_library::{
    get_progress, manually_done_asset_ids, update_flags, UpdateLibraryFlags,
};
use ielts_domain::Activity;
use rusqlite::{params, Connection};
use serde_json::json;

// Production stores and passes the SHA-256 of the account id, never the raw id.
const OWNER: &str = "d13a96877f2e264dbb95b7932b14a1656c0a205e16d894afbad22ed33085957f";
const OTHER_OWNER: &str = "7d1a036e28034e0169d8c0290aafaf1e1d0e3be5ff4c2a677d316a4935d86292";

#[test]
fn totals_ignore_drafts_and_unknown_elapsed_time_and_flags_are_independent(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut db = Connection::open_in_memory()?;
    ielts_db::migrate(&mut db)?;
    ielts_db::reading::import_asset_payload(
        &db,
        &json!({
            "examId": "p1-practice", "meta": {"title":"Reading practice", "category":"P1"},
            "questionOrder": ["q1"], "answerKey": {"q1":"sample"}
        }),
        None,
    )?;
    for (id, status, mode, elapsed) in [
        ("first", "completed", "single", 40_000),
        ("second", "completed", "suite", 20_000),
        ("legacy", "completed", "single", 0),
        ("draft", "in_progress", "single", 700_000),
        ("memorized", "completed", "memorize", 900_000),
    ] {
        db.execute(
            "INSERT INTO attempts
             (id, activity, asset_id, mode, status, started_at, duration_ms, schema_version, created_at, updated_at)
             VALUES (?1,'reading','p1-practice',?2,?3,datetime('now'),?4,2,datetime('now'),datetime('now'))",
            params![id, mode, status, elapsed],
        )?;
    }
    update_flags(
        &db,
        UpdateLibraryFlags {
            activity: Activity::Reading,
            asset_id: "p1-practice".into(),
            is_favorite: Some(true),
            is_manually_done: None,
        },
    )?;
    update_flags(
        &db,
        UpdateLibraryFlags {
            activity: Activity::Reading,
            asset_id: "p1-practice".into(),
            is_favorite: None,
            is_manually_done: Some(true),
        },
    )?;
    let progress = get_progress(&db, Activity::Reading, None)?;
    let row = progress
        .first()
        .ok_or_else(|| io::Error::other("reading progress missing"))?;
    assert_eq!(row.asset_id, "p1-practice");
    assert_eq!(row.attempt_count, 3);
    assert_eq!(row.average_duration_ms, Some(30_000));
    assert_eq!(row.timed_attempt_count, 2);
    assert_eq!(row.total_duration_ms, 60_000);
    assert!(row.flags.is_favorite && row.flags.is_manually_done);
    assert_eq!(
        manually_done_asset_ids(&db, Activity::Reading)?,
        ["p1-practice"]
    );
    assert!(get_progress(&db, Activity::Listening, None)?.is_empty());
    Ok(())
}

#[test]
fn average_accuracy_counts_single_and_suite_attempts_and_skips_unscored(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut db = Connection::open_in_memory()?;
    ielts_db::migrate(&mut db)?;
    for id in ["p-practised", "p-untouched"] {
        ielts_db::reading::import_asset_payload(
            &db,
            &json!({"examId": id, "meta": {"title": id}, "questionOrder": ["q1"], "answerKey": {"q1":"a"}}),
            None,
        )?;
    }
    for (id, mode, correct, total) in [
        ("single-half", "single", Some(5.0), Some(10)),
        ("reading-suite1-p1", "suite", Some(8.0), Some(8)),
        ("unscored", "single", None, None),
    ] {
        db.execute(
            "INSERT INTO attempts
             (id,activity,asset_id,mode,status,started_at,duration_ms,correct_count,question_count,schema_version,created_at,updated_at)
             VALUES (?1,'reading','p-practised',?2,'completed',datetime('now'),1000,?3,?4,2,datetime('now'),datetime('now'))",
            params![id, mode, correct, total],
        )?;
    }
    let progress = get_progress(&db, Activity::Reading, None)?;
    assert_eq!(progress.len(), 1, "unpractised passages have no row");
    assert_eq!(progress[0].attempt_count, 3);
    assert_eq!(progress[0].average_accuracy, Some(0.75));
    assert_eq!(serde_json::to_value(&progress[0])?["averageAccuracy"], 0.75);

    update_flags(
        &db,
        UpdateLibraryFlags {
            activity: Activity::Reading,
            asset_id: "p-untouched".into(),
            is_favorite: Some(true),
            is_manually_done: None,
        },
    )?;
    let progress = get_progress(&db, Activity::Reading, None)?;
    let untouched = progress
        .iter()
        .find(|row| row.asset_id == "p-untouched")
        .ok_or_else(|| io::Error::other("flag-only row missing"))?;
    assert_eq!(untouched.average_accuracy, None);
    Ok(())
}

#[test]
fn online_library_cards_only_alias_attempts_for_the_active_account(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut db = Connection::open_in_memory()?;
    ielts_db::migrate(&mut db)?;
    ielts_db::reading::import_asset_payload(
        &db,
        &json!({"examId":"jiufen-native-test", "meta":{"title":"Remote card"}}),
        None,
    )?;
    db.execute(
        "UPDATE practice_assets SET source_key='unit-1', metadata_json=?1 WHERE id='jiufen-native-test'",
        [json!({"jiufenOwner": OWNER}).to_string()],
    )?;
    db.execute(
        "INSERT INTO attempts
         (id,activity,asset_id,mode,status,started_at,duration_ms,schema_version,created_at,updated_at)
         VALUES ('remote-completed','reading','jiufen-native-test','single','completed',datetime('now'),35000,2,datetime('now'),datetime('now'))",
        [],
    )?;
    db.execute_batch(&format!(
        "INSERT INTO remote_reading_suites (id,owner,request_id,created_at,completed_at)
         VALUES ('online-in-progress','{OWNER}','fixture-request','2026-01-01',NULL);
         INSERT INTO remote_reading_suite_snapshots (id,asset_id,fingerprint,payload_json)
         VALUES ('snapshot','jiufen-native-test','fp','{{}}');
         INSERT INTO remote_reading_suite_parts
         (suite_id,part,provider,unit_id,title,submission_id,snapshot_id,duration_ms,receipt_id,correct_count,total_count,review_json)
         VALUES ('online-in-progress',1,'jiufen','unit-1','Remote card','online-submission','snapshot',45000,'receipt',0,1,'{{}}');"
    ))?;
    let online = get_progress(&db, Activity::Reading, Some(OWNER))?;
    assert_eq!(online[0].asset_id, "jiufen:reading:unit-1");
    assert_eq!(online[0].attempt_count, 2);
    assert_eq!(online[0].average_duration_ms, Some(40_000));
    assert_eq!(online[0].average_accuracy, Some(0.0));
    let other_account = get_progress(&db, Activity::Reading, Some(OTHER_OWNER))?;
    assert_eq!(other_account[0].asset_id, "jiufen-native-test");
    Ok(())
}

#[test]
fn online_single_attempts_alias_to_the_card_of_their_own_account_only(
) -> Result<(), Box<dyn std::error::Error>> {
    let mut db = Connection::open_in_memory()?;
    ielts_db::migrate(&mut db)?;
    for (activity, scope) in [(Activity::Listening, "listening"), (Activity::Reading, "reading")] {
        let asset = format!("jiufen-native-{scope}");
        ielts_db::reading::import_asset_payload(
            &db,
            &json!({"examId": asset, "meta":{"title":"Remote card"}}),
            None,
        )?;
        db.execute(
            "UPDATE practice_assets SET activity=?2, source_key='unit-7', metadata_json=?3 WHERE id=?1",
            params![asset, scope, json!({"jiufenOwner": OWNER}).to_string()],
        )?;
        db.execute(
            "INSERT INTO attempts
             (id,activity,asset_id,mode,status,started_at,duration_ms,correct_count,question_count,schema_version,created_at,updated_at)
             VALUES (?1,?2,?3,'single','completed',datetime('now'),1000,7.0,10,2,datetime('now'),datetime('now'))",
            params![format!("{scope}-single"), scope, asset],
        )?;

        let own = get_progress(&db, activity, Some(OWNER))?;
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].asset_id, format!("jiufen:{scope}:unit-7"));
        assert_eq!(own[0].attempt_count, 1);
        assert_eq!(own[0].average_accuracy, Some(0.7));

        for owner in [Some(OTHER_OWNER), None] {
            assert_eq!(get_progress(&db, activity, owner)?[0].asset_id, asset);
        }
    }
    Ok(())
}
