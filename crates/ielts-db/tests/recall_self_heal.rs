//! The recall index heals itself when it drifts from its sources.
use ielts_db::recall::{ensure_recall_index_consistent, search_recall};
use ielts_db::{migrate, open_connection, DbOpenOptions};

#[test]
fn a_missing_index_row_is_rebuilt_and_a_consistent_index_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("recall.db"))).unwrap();
    migrate(&mut conn).unwrap();
    conn.execute(
        "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,created_by,content_hash,created_at,updated_at)
         VALUES ('mem-a','local','strategy','activity:reading','k','pacing','Rereads every stem twice.','active','consolidated','t','h','2026-10-01T00:00:00Z','2026-10-01T00:00:00Z')",
        [],
    )
    .unwrap();
    assert!(!ensure_recall_index_consistent(&conn).unwrap());

    conn.execute("DELETE FROM recall_fts", []).unwrap();
    assert!(search_recall(&conn, "stem twice", &["memory".into()], 5).unwrap().is_empty());
    assert!(ensure_recall_index_consistent(&conn).unwrap());
    assert_eq!(search_recall(&conn, "stem twice", &["memory".into()], 5).unwrap().len(), 1);
    assert!(!ensure_recall_index_consistent(&conn).unwrap());
}
