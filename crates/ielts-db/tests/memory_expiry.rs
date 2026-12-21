//! Model-facing memory reads share one expiry rule; the learner's own catalog does not.
use ielts_db::recall::search_recall;
use ielts_db::{load_memory_catalog, memory_context_preview, migrate, open_connection, DbOpenOptions};
use ielts_domain::{Activity, MemoryCatalogQuery, MemoryContextQuery};
use rusqlite::{params, Connection};

fn open() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("expiry.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn memory(conn: &Connection, id: &str, source: &str, content: &str, valid_to: Option<&str>) {
    conn.execute(
        "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,confidence,created_by,content_hash,valid_to,created_at,updated_at)
         VALUES (?1,'local','strategy','activity:reading',?1,?1,?2,'active',?3,0.9,'test',?1,?4,'2026-10-01T00:00:00Z','2026-10-01T00:00:00Z')",
        params![id, content, source, valid_to],
    )
    .unwrap();
}

fn found(conn: &Connection, query: &str) -> Vec<String> {
    let mut ids: Vec<String> = search_recall(conn, query, &["memory".into()], 10)
        .unwrap()
        .into_iter()
        .map(|hit| hit.ref_id)
        .collect();
    ids.sort();
    ids
}

fn previewed(conn: &Connection) -> Vec<String> {
    let query = MemoryContextQuery { user_id: "local".into(), activity: Activity::Reading, current_instruction: None, limit: 50 };
    let mut ids: Vec<String> = memory_context_preview(conn, &query).unwrap().entries.into_iter().filter_map(|e| e.id).collect();
    ids.sort();
    ids
}

#[test]
fn keyword_search_and_subject_listing_agree_on_expiry() {
    let (_dir, conn) = open();
    memory(&conn, "mem-open", "consolidated", "Rereads zebra stems.", None);
    memory(&conn, "mem-bad", "consolidated", "Rereads zebra stems badly.", Some("not-a-timestamp"));
    memory(&conn, "mem-gone", "consolidated", "Rereads zebra stems twice.", Some("2020-01-01T00:00:00Z"));
    memory(&conn, "mem-explicit-gone", "user_explicit", "Rereads zebra stems always.", Some("2020-01-01T00:00:00Z"));

    let live = vec!["mem-bad".to_string(), "mem-open".to_string()];
    assert_eq!(found(&conn, "zebra stems"), live);
    assert_eq!(previewed(&conn), live);
}

#[test]
fn the_learner_catalog_still_lists_an_expired_explicit_memory_but_not_an_expired_inferred_one() {
    let (_dir, conn) = open();
    memory(&conn, "mem-explicit-gone", "user_explicit", "Said by the learner.", Some("2020-01-01T00:00:00Z"));
    memory(&conn, "mem-inferred-gone", "consolidated", "Guessed by the host.", Some("2020-01-01T00:00:00Z"));
    memory(&conn, "mem-open", "consolidated", "Still valid.", None);
    let catalog = load_memory_catalog(
        &conn,
        &MemoryCatalogQuery { user_id: "local".into(), include_archived: false, limit: 100, offset: 0 },
    )
    .unwrap();
    let mut ids: Vec<&str> = catalog.entries.iter().map(|entry| entry.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec!["mem-explicit-gone", "mem-open"]);
}
