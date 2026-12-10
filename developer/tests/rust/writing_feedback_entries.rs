use super::*;
use crate::history::delete_attempt;
use ielts_domain::dto::{BackupPackage, BackupSqlValue};
use sha2::{Digest, Sha256};

const NOTE: &str = "4090ea9d-5d74-4a12-8cf7-724c044bf6c1";
const REVISION: &str = "ba3fe4ad-fb02-4a16-b8a8-3ff7ab04ef06";
const ESSAY: &str = "A🙂B\nOriginal line\nBearer bonds are rare.";

fn database() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    crate::migrate(&mut conn).unwrap();
    conn
}

fn attempt(conn: &Connection, id: &str, activity: &str, mode: &str, evaluated: bool) {
    conn.execute(
        "INSERT INTO attempts
           (id, activity, mode, status, started_at, submitted_at, completed_at, content_text,
            score_value, score_scale, schema_version, created_at, updated_at, task_type)
         VALUES (?1,?2,?3,?4,'2026-11-27','2026-11-27','2026-11-27',?5,7.0,'band9',2,
                 '2026-11-27','2026-11-27','task2')",
        params![
            id,
            activity,
            mode,
            if evaluated { "completed" } else { "reviewing" },
            ESSAY
        ],
    )
    .unwrap();
    if evaluated {
        conn.execute(
            "INSERT INTO writing_evaluations
               (id, attempt_id, status, stage, rubric_version, prompt_version, result_json, completed_at, updated_at)
             VALUES (?1,?2,'completed','done','v1','v1','{}','2026-11-27','2026-11-27')",
            params![format!("eval-{id}"), id],
        ).unwrap();
    }
}

fn input(
    id: &str,
    attempt_id: &str,
    kind: WritingFeedbackEntryKind,
    body: &str,
) -> SaveWritingFeedbackEntry {
    SaveWritingFeedbackEntry {
        id: id.into(),
        attempt_id: attempt_id.into(),
        kind,
        body: body.into(),
        anchor: None,
        expected_revision: None,
    }
}

fn exact_anchor() -> WritingFeedbackAnchor {
    WritingFeedbackAnchor {
        start: 1,
        end: 4,
        quote: "🙂B".into(),
    }
}

#[test]
fn personal_entries_are_independent_of_the_original_and_idempotent() {
    let conn = database();
    attempt(&conn, "free", "writing", "freeform", true);
    let mut cmd = input(NOTE, "free", WritingFeedbackEntryKind::Note, "  first\n");
    cmd.anchor = Some(exact_anchor());
    let first = save_writing_feedback_entry(&conn, &cmd).unwrap();
    assert_eq!(first.body, "  first\n");
    assert_eq!(first.anchor, Some(exact_anchor()));
    assert_eq!(save_writing_feedback_entry(&conn, &cmd).unwrap(), first);

    cmd.body = "updated note".into();
    cmd.expected_revision = Some(first.revision);
    let updated = save_writing_feedback_entry(&conn, &cmd).unwrap();
    assert_eq!(updated.created_at, first.created_at);
    assert_eq!(updated.body, cmd.body);
    let revision = input(
        REVISION,
        "free",
        WritingFeedbackEntryKind::Revision,
        "changed essay",
    );
    save_writing_feedback_entry(&conn, &revision).unwrap();
    assert_eq!(
        list_writing_feedback_entries(&conn, "free").unwrap().len(),
        2
    );

    let original: (String, f64) = conn
        .query_row(
            "SELECT content_text, score_value FROM attempts WHERE id='free'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(original, (ESSAY.into(), 7.0));
    let evaluation: String = conn
        .query_row(
            "SELECT result_json FROM writing_evaluations WHERE attempt_id='free'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(evaluation, "{}");
}

#[test]
fn rejects_invalid_anchors_and_cross_attempt_edits() {
    let conn = database();
    attempt(&conn, "first", "writing", "freeform", true);
    attempt(&conn, "other", "writing", "bank", true);
    attempt(&conn, "pending", "writing", "freeform", false);
    attempt(&conn, "reading", "reading", "single", true);
    let mut cmd = input(NOTE, "first", WritingFeedbackEntryKind::Note, "comment");
    cmd.anchor = Some(WritingFeedbackAnchor {
        start: 2,
        end: 3,
        quote: "B".into(),
    });
    assert!(save_writing_feedback_entry(&conn, &cmd).is_err()); // Splits the surrogate pair.
    cmd.anchor = Some(WritingFeedbackAnchor {
        start: 0,
        end: 3,
        quote: "B🙂".into(),
    });
    assert!(save_writing_feedback_entry(&conn, &cmd).is_err()); // Correct length, wrong quote.
    cmd.anchor = Some(exact_anchor());
    save_writing_feedback_entry(&conn, &cmd).unwrap();
    cmd.kind = WritingFeedbackEntryKind::Revision;
    assert!(save_writing_feedback_entry(&conn, &cmd).is_err());
    cmd.anchor = None;
    assert!(save_writing_feedback_entry(&conn, &cmd).is_err());
    cmd.kind = WritingFeedbackEntryKind::Note;
    cmd.attempt_id = "other".into();
    assert!(save_writing_feedback_entry(&conn, &cmd).is_err());
    assert!(!delete_writing_feedback_entry(&conn, "other", NOTE, 1).unwrap());
    assert!(list_writing_feedback_entries(&conn, "other")
        .unwrap()
        .is_empty());
    for invalid in ["pending", "reading", "nonexistent"] {
        assert!(list_writing_feedback_entries(&conn, invalid).is_err());
        assert!(save_writing_feedback_entry(
            &conn,
            &input(REVISION, invalid, WritingFeedbackEntryKind::Revision, "new")
        )
        .is_err());
    }
    assert_eq!(
        list_writing_feedback_entries(&conn, "first").unwrap().len(),
        1
    );
    assert!(delete_writing_feedback_entry(&conn, "first", NOTE, 1).unwrap());
    assert!(!delete_writing_feedback_entry(&conn, "first", NOTE, 1).unwrap());
}

#[test]
fn stale_edits_and_deletes_cannot_overwrite_or_revive_entries() {
    let conn = database();
    attempt(&conn, "essay", "writing", "freeform", true);
    let mut initial = input(NOTE, "essay", WritingFeedbackEntryKind::Note, "first");
    let entry = save_writing_feedback_entry(&conn, &initial).unwrap();
    assert_eq!(entry.revision, 1);
    assert_eq!(save_writing_feedback_entry(&conn, &initial).unwrap(), entry);
    initial.body = "unexpected second create".into();
    assert!(matches!(
        save_writing_feedback_entry(&conn, &initial),
        Err(DbError::WritingFeedbackConflict)
    ));

    let mut stale = input(NOTE, "essay", WritingFeedbackEntryKind::Note, "edit A");
    stale.expected_revision = Some(entry.revision);
    let mut winner = input(NOTE, "essay", WritingFeedbackEntryKind::Note, "edit B");
    winner.expected_revision = Some(entry.revision);
    let next = save_writing_feedback_entry(&conn, &winner).unwrap();
    assert_eq!(next.revision, 2);
    assert_eq!(save_writing_feedback_entry(&conn, &winner).unwrap(), next);
    assert!(matches!(
        save_writing_feedback_entry(&conn, &stale),
        Err(DbError::WritingFeedbackConflict)
    ));
    assert!(matches!(
        delete_writing_feedback_entry(&conn, "essay", NOTE, 1),
        Err(DbError::WritingFeedbackConflict)
    ));
    assert_eq!(
        list_writing_feedback_entries(&conn, "essay").unwrap(),
        vec![next]
    );
    assert!(delete_writing_feedback_entry(&conn, "essay", NOTE, 2).unwrap());
    assert!(matches!(
        save_writing_feedback_entry(&conn, &stale),
        Err(DbError::WritingFeedbackConflict)
    ));
    assert!(matches!(
        save_writing_feedback_entry(&conn, &winner),
        Err(DbError::WritingFeedbackConflict)
    ));
    assert!(!delete_writing_feedback_entry(&conn, "essay", NOTE, 2).unwrap());
    assert!(list_writing_feedback_entries(&conn, "essay")
        .unwrap()
        .is_empty());
}

#[test]
fn body_limit_is_utf8_and_history_delete_cascades() {
    let conn = database();
    attempt(&conn, "standalone", "writing", "freeform", true);
    let mut revision = input(
        REVISION,
        "standalone",
        WritingFeedbackEntryKind::Revision,
        " \n",
    );
    assert!(save_writing_feedback_entry(&conn, &revision).is_err());
    revision.body = "é".repeat(32_768);
    assert_eq!(
        save_writing_feedback_entry(&conn, &revision)
            .unwrap()
            .body
            .len(),
        65_536
    );
    revision.body.push('é');
    assert!(save_writing_feedback_entry(&conn, &revision).is_err());
    assert!(delete_attempt(&conn, "standalone").unwrap());
    let count: i64 = conn
        .query_row("SELECT count(*) FROM writing_feedback_entries", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 0);
}

fn rechecksum(package: &mut BackupPackage) {
    package.manifest.table_count = package.database.len() as u32;
    package.manifest.row_count = package
        .database
        .iter()
        .map(|table| table.rows.len() as u64)
        .sum::<u64>()
        + package.secret_refs.len() as u64;
    package.manifest.checksum_sha256.clear();
    package.manifest.checksum_sha256 =
        hex::encode(Sha256::digest(serde_json::to_vec(package).unwrap()));
}

#[test]
fn backup_keeps_new_entries() {
    let source = database();
    attempt(&source, "free", "writing", "freeform", true);
    let mut anchored = input(NOTE, "free", WritingFeedbackEntryKind::Note, "memo");
    anchored.anchor = Some(exact_anchor());
    let entry = save_writing_feedback_entry(&source, &anchored).unwrap();
    let revision = save_writing_feedback_entry(
        &source,
        &input(
            REVISION,
            "free",
            WritingFeedbackEntryKind::Revision,
            "draft two",
        ),
    )
    .unwrap();
    let package = crate::create_backup_package(&source, "fixture").unwrap();
    let target = database();
    let report = crate::import_backup(&target, &package, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    let entries = list_writing_feedback_entries(&target, "free").unwrap();
    assert!(entries.contains(&entry) && entries.contains(&revision));

    let mut tampered = package.clone();
    let table = tampered
        .database
        .iter_mut()
        .find(|table| table.name == "writing_feedback_entries")
        .unwrap();
    let anchor_col = table
        .columns
        .iter()
        .position(|name| name == "anchor_start")
        .unwrap();
    let row = table
        .rows
        .iter_mut()
        .find(|row| !matches!(row[anchor_col], BackupSqlValue::Null))
        .unwrap();
    row[anchor_col] = BackupSqlValue::Integer(2);
    rechecksum(&mut tampered);
    assert!(crate::validate_backup(&tampered).is_err());


    // The quote is already in the original essay. Backup only retains bounds.
    let prefix = ESSAY.find("Bearer").unwrap();
    let start = ESSAY[..prefix].encode_utf16().count() as u32;
    anchored.anchor = Some(WritingFeedbackAnchor {
        start,
        end: start + 12,
        quote: "Bearer bonds".into(),
    });
    anchored.expected_revision = Some(entry.revision);
    save_writing_feedback_entry(&source, &anchored).unwrap();
    assert!(crate::create_backup_package(&source, "fixture").is_ok());
}
