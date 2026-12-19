use super::*;
use crate::{delete_setting, migrate::migrate, upsert_setting};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

fn save_round(conn: &Connection, key: &str, time: i64) {
    let report = json!({
        "mode": "原文定位", "time": time, "total": 10, "hits": 1, "elapsed": 43,
        "results": [{"from":"supply", "to":"provide", "value": "provide", "correct": true}]
    });
    upsert_setting(conn, NAMESPACE, key, &report).unwrap();
}

#[test]
fn progress_skips_rounds_and_only_visible_summaries_and_requested_results_cross_ipc() {
    static ORDER_READS: AtomicUsize = AtomicUsize::new(0);
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    let mut index = RoundIndex::default();
    assert_eq!(index.page(&conn, 20, 0).unwrap().total, 0);
    let identity = "phrase ".repeat(100);
    upsert_setting(&conn, NAMESPACE, "item:hash", &json!({
        "identity": identity, "state": {"star": true, "attempts": 3}
    })).unwrap();
    upsert_setting(&conn, "other", "round:other", &json!({"results":[42]})).unwrap();
    upsert_setting(&conn, NAMESPACE, "round:invalid", &json!({"results":false})).unwrap();
    let tx = conn.unchecked_transaction().unwrap();
    for n in 0..1_000 {
        save_round(&tx, &format!("round:{n:04}"), n);
    }
    tx.commit().unwrap();
    let writes = conn.total_changes();
    conn.trace(Some(|sql| {
        if sql.contains("GLOB 'round:*'") {
            ORDER_READS.fetch_add(1, Ordering::Relaxed);
        }
    }));
    let states = progress(&conn).unwrap();
    assert_eq!(states.len(), 1);
    assert_eq!(states[&identity]["star"], true);
    assert_eq!(ORDER_READS.load(Ordering::Relaxed), 0);
    let first = index.page(&conn, 20, 0).unwrap();
    assert_eq!(first.total, 1_000);
    assert_eq!(first.items.len(), 20);
    let summary = &first.items[0];
    assert_eq!(summary.key, "round:0999");
    assert_eq!(summary.mode, "原文定位");
    assert_eq!((summary.answered, summary.hits, summary.total, summary.elapsed), (1, 1, 10, 43));
    let wire = serde_json::to_string(&first).unwrap();
    assert!(!wire.contains("results") && !wire.contains("provide"));
    assert_eq!(index.page(&conn, 20, 20).unwrap().items[0].key, "round:0979");
    assert_eq!(index.page(&conn, u32::MAX, 0).unwrap().items.len(), 50);
    assert!(index.page(&conn, 20, u32::MAX).unwrap().items.is_empty());
    assert_eq!(results(&conn, &summary.key).unwrap()[0]["to"], "provide");
    assert!(results(&conn, "item:hash").is_err());
    assert!(results(&conn, "round:invalid").is_err());
    assert!(results(&conn, "round:other").is_err());
    assert_eq!(ORDER_READS.load(Ordering::Relaxed), 1);
    assert_eq!(conn.total_changes(), writes);
}

#[test]
fn round_order_is_stable_for_equal_times_and_invalidated_by_local_and_external_replacements() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("reports.db");
    let mut conn = Connection::open(&path).unwrap();
    migrate(&mut conn).unwrap();
    let other = Connection::open(&path).unwrap();
    let mut index = RoundIndex::default();
    save_round(&conn, "round:b", 1);
    save_round(&conn, "round:a", 1);
    assert_eq!(index.page(&conn, 1, 0).unwrap().items[0].key, "round:a");
    assert_eq!(index.page(&conn, 1, 1).unwrap().items[0].key, "round:b");
    save_round(&conn, "round:b", 3);
    assert_eq!(index.page(&conn, 1, 0).unwrap().items[0].key, "round:b");
    save_round(&other, "round:a", 4);
    assert_eq!(index.page(&conn, 1, 0).unwrap().items[0].key, "round:a");
    let tx = conn.unchecked_transaction().unwrap();
    delete_setting(&tx, NAMESPACE, "round:a").unwrap();
    save_round(&tx, "round:c", 7);
    tx.commit().unwrap();
    let replaced = index.page(&conn, 20, 0).unwrap();
    assert_eq!(replaced.items[0].key, "round:c");
    assert_eq!(replaced.total, 2);
    assert!(results(&conn, "round:a").is_err());
}
