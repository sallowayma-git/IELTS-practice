use super::*;
use crate::app::state::test_support::{test_db, test_paths};

#[test]
fn storage_summary_omits_paths_and_manual_exports() {
    let root = tempfile::tempdir().unwrap();
    let db = test_db(root.path());
    let paths = test_paths(root.path());
    paths.ensure_layout().unwrap();
    std::fs::write(paths.backups.join("pre-daily-123.db"), [1; 100]).unwrap();
    std::fs::write(paths.backups.join("manual.json"), [1; 100]).unwrap();
    let usage = inspect(&db.path, &paths).unwrap();
    assert_eq!(usage.snapshots, 100);
    assert_eq!(usage.attempts, 0);
    assert!(!usage.can_compact);
    assert!(usage.database > 0);
    assert!(!serde_json::to_string(&usage)
        .unwrap()
        .contains(root.path().file_name().unwrap().to_str().unwrap()));
}
