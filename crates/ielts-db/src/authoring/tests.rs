use super::*;
use crate::{migrate, open_connection, DbOpenOptions};
use ielts_domain::dto::BackupPackage;
use tempfile::TempDir;

fn database() -> (TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn paper(answer: &[&str]) -> AuthoredPaper {
    serde_json::from_value(json!({
        "schemaVersion": 1,
        "activity": "reading",
        "title": "Learner passage about tides",
        "category": "P1",
        "passage": { "paragraphs": [{ "text": "Tides follow the moon." }] },
        "groups": [{
            "id": "g1",
            "taskType": "true_false_not_given",
            "instructions": "Do the statements agree with the passage?",
            "questions": [{ "id": "a", "prompt": "Tides follow the moon.", "answer": answer }]
        }]
    }))
    .unwrap()
}

fn publish_new(conn: &Connection, dir: &Path) -> (String, String) {
    let id = create(conn, &paper(&["TRUE"])).unwrap();
    publish(conn, dir, &id, 1).unwrap();
    let asset = newest_asset(conn, &id).unwrap().unwrap();
    (id, asset)
}

fn message(error: DbError) -> String {
    match error {
        DbError::Validation(message) => message,
        other => panic!("unexpected error: {other}"),
    }
}

#[test]
fn a_save_names_the_revision_it_is_based_on() {
    let (_temp, conn) = database();
    let id = create(&conn, &paper(&["TRUE"])).unwrap();
    save(&conn, &id, 1, &paper(&["FALSE"])).unwrap();
    assert_eq!(load(&conn, &id).unwrap().revision, 2);
    assert_eq!(message(save(&conn, &id, 1, &paper(&["TRUE"])).unwrap_err()), CONFLICT);
    assert_eq!(load(&conn, &id).unwrap().paper, paper(&["FALSE"]));
}

#[test]
fn publishing_freezes_a_version_and_only_a_new_revision_adds_one() {
    let (temp, conn) = database();
    let (id, first) = publish_new(&conn, temp.path());
    assert_eq!(first, format!("user-{id}-v1"));
    crate::reading::load_practice_asset_payload(&conn, &first).unwrap();
    publish(&conn, temp.path(), &id, 1).unwrap();
    assert_eq!(newest_asset(&conn, &id).unwrap().as_deref(), Some(first.as_str()));

    save(&conn, &id, 1, &paper(&["FALSE"])).unwrap();
    assert_eq!(message(publish(&conn, temp.path(), &id, 1).unwrap_err()), CONFLICT);
    publish(&conn, temp.path(), &id, 2).unwrap();
    let second = format!("user-{id}-v2");
    assert_eq!(latest_version_of(&conn, &first).unwrap(), Some(second));
    assert_eq!(latest_version_of(&conn, "p1-bundled").unwrap(), None);

    delete(&conn, &id).unwrap();
    assert_eq!(latest_version_of(&conn, &first).unwrap(), None);
    crate::reading::load_practice_asset_payload(&conn, &first).unwrap();
}

#[test]
fn an_unfinished_paper_is_not_published() {
    let (temp, conn) = database();
    let id = create(&conn, &paper(&[])).unwrap();
    assert_eq!(message(publish(&conn, temp.path(), &id, 1).unwrap_err()), INCOMPLETE);
    let assets: i64 = conn
        .query_row("SELECT COUNT(*) FROM practice_assets", [], |row| row.get(0))
        .unwrap();
    assert_eq!(assets, 0);
}

#[test]
fn a_restored_paper_gets_its_file_again_on_this_machine() {
    let (temp, conn) = database();
    let (_, asset) = publish_new(&conn, temp.path());
    let package = crate::backup::create_backup_package(&conn, "test").unwrap();

    let (other, target) = database();
    assert!(crate::backup::import_backup(&target, &package, false).unwrap().ok);
    assert!(crate::reading::get_practice_asset(&target, &asset).unwrap().content_ref.is_none());
    assert_eq!(rewrite_files(&target, other.path()).unwrap(), 1);
    assert_eq!(rewrite_files(&target, other.path()).unwrap(), 0);
    let loaded = crate::reading::load_practice_asset_payload(&target, &asset).unwrap();
    assert!(Path::new(loaded.asset.content_ref.as_deref().unwrap()).starts_with(other.path()));
}

fn listening_paper(answer: &str, audio: &str) -> AuthoredPaper {
    serde_json::from_value(json!({
        "schemaVersion": 1,
        "activity": "listening",
        "title": "Learner talk",
        "audio": { "file": audio, "name": "talk.mp3" },
        "groups": [{
            "id": "g1",
            "taskType": "single_choice",
            "options": [{ "label": "A", "text": "one" }, { "label": "B", "text": "two" }],
            "questions": [{ "id": "a", "prompt": "Which one?", "answer": [answer] }]
        }]
    }))
    .unwrap()
}

fn recording(dir: &Path, digit: &str) -> String {
    let file = format!("{}.mp3", digit.repeat(64));
    fs::create_dir_all(dir.join("audio")).unwrap();
    fs::write(dir.join("audio").join(&file), b"sound").unwrap();
    file
}

/// Saves `paper` over the draft and publishes it; returns the new version's id.
fn republish(conn: &Connection, dir: &Path, id: &str, paper: &AuthoredPaper) -> String {
    let revision = load(conn, id).unwrap().revision;
    save(conn, id, revision, paper).unwrap();
    publish(conn, dir, id, revision + 1).unwrap();
    newest_asset(conn, id).unwrap().unwrap()
}

fn restore(conn: &Connection, dir: &Path, package: &BackupPackage) {
    assert!(crate::backup::import_backup(conn, package, false).unwrap().ok);
    rewrite_files(conn, dir).unwrap();
}

/// Restore A, publish another V2, then restore B, which has its own V2.
/// Returns that V2's id.
fn restore_over_another_v2(conn: &Connection, dir: &Path, papers: [AuthoredPaper; 3]) -> String {
    let [first, of_b, after_a] = papers;
    let id = create(conn, &first).unwrap();
    publish(conn, dir, &id, 1).unwrap();
    let a = crate::backup::create_backup_package(conn, "test").unwrap();
    let second = republish(conn, dir, &id, &of_b);
    let b = crate::backup::create_backup_package(conn, "test").unwrap();

    restore(conn, dir, &a);
    assert_eq!(republish(conn, dir, &id, &after_a), second);
    restore(conn, dir, &b);
    second
}

fn assert_file_matches_version(conn: &Connection, dir: &Path, asset: &str) {
    let stored: String = conn
        .query_row("SELECT payload_json FROM authored_versions WHERE asset_id = ?1", [asset], |row| row.get(0))
        .unwrap();
    assert_eq!(fs::read_to_string(payload_path(dir, asset)).unwrap(), stored);
}

#[test]
fn a_restore_replaces_a_reading_file_of_the_same_version() {
    let (temp, conn) = database();
    let papers = [paper(&["TRUE"]), paper(&["FALSE"]), paper(&["NOT GIVEN"])];
    let second = restore_over_another_v2(&conn, temp.path(), papers);
    assert_file_matches_version(&conn, temp.path(), &second);
    // Loading checks the fingerprint.
    crate::reading::load_practice_asset_payload(&conn, &second).unwrap();
}

#[test]
fn a_restore_replaces_a_listening_file_of_the_same_version() {
    let (temp, conn) = database();
    let audio = recording(temp.path(), "a");
    let papers = ["A", "B", "A"].map(|answer| listening_paper(answer, &audio));
    let second = restore_over_another_v2(&conn, temp.path(), papers);
    assert_file_matches_version(&conn, temp.path(), &second);
    let loaded = crate::load_listening_payload(&conn, &second).unwrap();
    let restored = compile(&listening_paper("B", &audio), &second).unwrap();
    assert_eq!(loaded.payload["answerKey"], restored["answerKey"]);
}

#[test]
fn an_unchanged_file_is_left_alone_and_a_damaged_one_is_replaced() {
    let (temp, conn) = database();
    let (_, asset) = publish_new(&conn, temp.path());
    let path = payload_path(temp.path(), &asset);
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
    assert_eq!(rewrite_files(&conn, temp.path()).unwrap(), 0);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), old);

    fs::write(&path, [0xff, 0x00]).unwrap();
    assert_eq!(rewrite_files(&conn, temp.path()).unwrap(), 1);
    assert_file_matches_version(&conn, temp.path(), &asset);
}

#[test]
fn one_file_that_cannot_be_written_does_not_stop_the_others() {
    let (temp, conn) = database();
    let (_, blocked) = publish_new(&conn, temp.path());
    let (_, other) = publish_new(&conn, temp.path());
    fs::remove_file(payload_path(temp.path(), &blocked)).unwrap();
    fs::create_dir(payload_path(temp.path(), &blocked)).unwrap();
    fs::remove_file(payload_path(temp.path(), &other)).unwrap();

    assert!(message(rewrite_files(&conn, temp.path()).unwrap_err()).contains(&blocked));
    assert_file_matches_version(&conn, temp.path(), &other);
    assert!(crate::reading::get_practice_asset(&conn, &blocked).unwrap().content_ref.is_none());
}

#[test]
fn a_recording_is_ready_when_the_published_version_finds_it() {
    let (temp, conn) = database();
    let (_, reading) = publish_new(&conn, temp.path());
    assert!(recording_ready(&conn, temp.path(), &reading).unwrap());
    assert!(!recording_ready(&conn, temp.path(), "user-none-v1").unwrap());

    let published = recording(temp.path(), "a");
    let id = create(&conn, &listening_paper("A", &published)).unwrap();
    publish(&conn, temp.path(), &id, 1).unwrap();
    let asset = newest_asset(&conn, &id).unwrap().unwrap();
    assert!(recording_ready(&conn, temp.path(), &asset).unwrap());

    // The draft moves on to another recording; the version keeps its own.
    let drafted = recording(temp.path(), "b");
    save(&conn, &id, 1, &listening_paper("A", &drafted)).unwrap();
    fs::remove_file(temp.path().join("audio").join(&published)).unwrap();
    assert!(!recording_ready(&conn, temp.path(), &asset).unwrap());
    let edited = view(&conn, temp.path(), &id).unwrap();
    assert_eq!(edited["audioMissing"], false);
    assert_eq!(edited["publishedAudioMissing"], true);
    let listed = list(&conn, temp.path()).unwrap();
    let row = listed["exams"].as_array().unwrap().iter().find(|row| row["id"] == id).unwrap();
    assert_eq!(row["publishedAudioMissing"], true);

    publish(&conn, temp.path(), &id, 2).unwrap();
    assert_eq!(view(&conn, temp.path(), &id).unwrap()["publishedAudioMissing"], false);
    fs::remove_file(temp.path().join("audio").join(&drafted)).unwrap();
    assert_eq!(message(publish(&conn, temp.path(), &id, 2).unwrap_err()), INCOMPLETE);
}

#[test]
fn authored_papers_stay_out_of_lists_searches_and_device_sync() {
    let (temp, conn) = database();
    let (_, asset) = publish_new(&conn, temp.path());
    assert!(crate::reading::list_assets(&conn, None).unwrap().is_empty());
    assert!(crate::reading_browse_search::search_reading_browser(&conn, None, "tides")
        .unwrap()
        .is_empty());
    // Loading by id keeps working.
    crate::library_search::reference_segments(&conn, Activity::Reading, &asset).unwrap();

    conn.execute(
        "INSERT INTO attempts (id, activity, asset_id, mode, status, started_at, schema_version, created_at, updated_at)
         VALUES ('own', 'reading', ?1, 'single', 'completed', 't', 2, 't', 't')",
        [&asset],
    )
    .unwrap();
    assert!(crate::device_sync::export(&conn, "a:own").unwrap().is_none());
}
