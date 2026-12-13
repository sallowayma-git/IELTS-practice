#[test]
fn history_preview_is_bound_to_the_file_and_append_saves_a_restorable_snapshot() {
    use super::{import_history, selected_import, FileImportReport, SelectedImport};
    let dir = tempfile::tempdir().unwrap();
    let paths = test_paths(dir.path());
    let db = test_db(dir.path());
    let file = dir.path().join("atlas.json");
    fs::write(
        &file,
        include_str!("../e2e/fixtures/data-integrity-import-sample.json"),
    )
    .unwrap();
    let SelectedImport::History(raw) = selected_import(&file).unwrap() else {
        panic!()
    };
    let preview = import_history(&db, &paths, &raw, true, None).unwrap();
    let value = serde_json::to_value(preview).unwrap();
    assert_eq!(value["counts"]["historyOnly"], 1);
    let token = value["atlasPlanId"].as_str().unwrap();
    assert!(import_history(&db, &paths, &raw, false, None).is_err());
    assert!(import_history(&db, &paths, &format!("{raw} "), false, Some(token)).is_err());
    assert!(!paths.backups.exists() || fs::read_dir(&paths.backups).unwrap().next().is_none());
    let reply = import_history(&db, &paths, &raw, false, Some(token)).unwrap();
    assert!(matches!(reply, FileImportReport::Appended{ appended } if appended.imported == 1));
    let point = fs::read_dir(&paths.backups)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(restore_point(point.file_name().unwrap().to_str().unwrap()).is_some());
    assert!(matches!(
        selected_import(&point).unwrap(),
        SelectedImport::Restore(_)
    ));
    let package = db
        .with_conn(|conn| ielts_db::create_backup_package(conn, "test"))
        .unwrap();
    fs::write(&file, serde_json::to_vec(&package).unwrap()).unwrap();
    assert!(matches!(
        selected_import(&file).unwrap(),
        SelectedImport::Restore(_)
    ));
}
