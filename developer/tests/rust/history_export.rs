use super::*;
use crate::{migrate, open_connection, DbOpenOptions};
use serde_json::json;

fn seed(conn: &Connection, count: u32) {
    conn.execute(
        "WITH RECURSIVE seq(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM seq WHERE n < ?1)
         INSERT INTO attempts(schema_version, id, activity, mode, status, started_at,
             submitted_at, created_at, updated_at, title_snapshot, score_scale, score_value)
         SELECT 1, printf('item-%06d', n), 'reading', 'single', 'completed', '2026-01-02',
             '2026-01-02', '2026-01-02', '2026-01-02', printf('Title-%06d', n), 'ratio',
             CASE WHEN n <= 10001 THEN 0.9 ELSE 0.5 END FROM seq",
        [count],
    ).unwrap();
}

#[test]
fn complete_exports_ignore_paging_and_preserve_filters_and_tie_order() {
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    seed(&conn, 50_001);
    let mut query: ListHistoryQuery = serde_json::from_value(json!({
        "activity": "reading", "limit": 1, "offset": 17, "cursor": "17",
        "search": "Title-", "startDate": "2026-01-02", "endDate": "2026-01-02",
        "minScore": 0.8, "scoreScale": "ratio"
    })).unwrap();
    assert_eq!(list_history_records(&conn, &query).unwrap().items.len(), 1);
    for expected in [10_001u32, 50_001] {
        let csv = export_history(&conn, HistoryExportFormat::Csv, Some(&query)).unwrap();
        assert_eq!((csv.total, csv.record_count, csv.truncated), (expected, expected, false));
        let mut rows = csv.body.lines().skip(1);
        for n in (1..=expected).rev() {
            assert!(rows.next().unwrap().starts_with(&format!("item-{n:06},reading,")));
        }
        assert_eq!(rows.next(), None);
        let md = export_history(&conn, HistoryExportFormat::Markdown, Some(&query)).unwrap();
        assert_eq!((md.total, md.record_count, md.truncated), (expected, expected, false));
        assert_eq!(md.body.lines().skip(4).count(), expected as usize);
        assert!(md.body.lines().last().unwrap().contains("Title-000001"));
        query.min_score = None;
    }
    let json = export_history(&conn, HistoryExportFormat::Json, Some(&query)).unwrap();
    let items: Vec<HistoryListItemVm> = serde_json::from_str(&json.body).unwrap();
    assert_eq!((items.len(), json.total, json.record_count, json.truncated), (50_001, 50_001, 50_001, false));
    assert_eq!(items.first().unwrap().id, "item-050001");
    assert_eq!(items.last().unwrap().id, "item-000001");
}

#[test]
fn export_matches_grouped_history_including_active_suites() {
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    seed(&conn, 4);
    conn.execute_batch(
        "INSERT INTO reading_suites(id,flow_mode,status,created_at,updated_at)
         VALUES ('paper','exam','active','2026-01-03','2026-01-03');
         UPDATE attempts SET suite_id='paper' WHERE id IN ('item-000001','item-000002');
         UPDATE attempts SET mode='memorize' WHERE id='item-000003';",
    ).unwrap();
    let query: ListHistoryQuery = serde_json::from_value(json!({})).unwrap();
    let page = list_history_records(&conn, &query).unwrap();
    let result = export_history(&conn, HistoryExportFormat::Json, None).unwrap();
    let rows: Vec<HistoryListItemVm> = serde_json::from_str(&result.body).unwrap();
    assert_eq!(result.total, 2);
    assert_eq!(rows[0].id, "paper");
    assert_eq!(rows[1].id, "item-000004");
    assert_eq!(rows, page.items);
}

// Commit a same-count replacement after COUNT and before the row cursor opens.
struct SyncDuringExport<'a> {
    writer: &'a Connection,
    bytes: Vec<u8>,
}

impl Write for SyncDuringExport<'_> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.bytes.is_empty() {
            self.writer.execute(
                "UPDATE attempts SET title_snapshot='replacement' WHERE id='item-000001'", [],
            ).unwrap();
        }
        self.bytes.write(data)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.bytes.flush()
    }
}

#[test]
fn desktop_export_keeps_one_snapshot_and_lan_can_detect_concurrent_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    let mut writer = open_connection(&DbOpenOptions::create(&path)).unwrap();
    migrate(&mut writer).unwrap();
    seed(&writer, 3);
    let reader = open_connection(&DbOpenOptions::read_only(&path)).unwrap();
    let query: ListHistoryQuery = serde_json::from_value(json!({"limit": 1})).unwrap();
    let version = |conn: &Connection| list_history_records(conn, &query).unwrap().snapshot_version.unwrap();
    let before = version(&reader);
    let own = version(&writer);
    assert_eq!(before, version(&reader));
    let mut out = SyncDuringExport { writer: &writer, bytes: Vec::new() };
    let report = write_history_export(&reader, HistoryExportFormat::Csv, None, &mut out).unwrap();
    let body = String::from_utf8(out.bytes).unwrap();
    assert_eq!((report.total, report.record_count, report.truncated), (3, 3, false));
    assert!(body.contains("Title-000001"));
    assert!(!body.contains("replacement"));
    assert_ne!(before, version(&reader));
    assert_ne!(own, version(&writer));
    assert!(export_history(&reader, HistoryExportFormat::Csv, None).unwrap().body.contains("replacement"));
}
