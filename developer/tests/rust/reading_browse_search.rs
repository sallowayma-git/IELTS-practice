use std::path::Path;

use ielts_db::reading_browse_search::{build_reading_browse_index, search_reading_browser};
use ielts_db::{migrate, seed_builtin_reading_pack};
use rusqlite::Connection;
use serde_json::{json, Value};

#[test]
fn release_and_live_indexes_return_verified_text() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pack = root.join("assets/resource-pack/reading");
    let temp = tempfile::tempdir().unwrap();
    let output = temp.path().join("reading-browse.json");
    build_reading_browse_index(&pack, &output).unwrap();
    let index = serde_json::from_slice(&std::fs::read(output).unwrap()).unwrap();
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    seed_builtin_reading_pack(&conn, &pack).unwrap();

    let search = |query: &str| -> Vec<Value> {
        let prebuilt = search_reading_browser(&conn, Some(&index), query).unwrap();
        let live = search_reading_browser(&conn, None, query).unwrap();
        assert_eq!(
            serde_json::to_value(&prebuilt).unwrap(),
            serde_json::to_value(&live).unwrap()
        );
        serde_json::from_value(serde_json::to_value(prebuilt).unwrap()).unwrap()
    };
    let results = search("Han Dynasty");
    let tea = results
        .iter()
        .find(|hit| hit["assetId"] == "p1-high-90")
        .unwrap();
    assert_eq!(tea["kind"], "question");
    assert_eq!(tea["questionId"], "q1");
    assert_eq!(tea["matchText"], "Han Dynasty");
    assert!(results
        .iter()
        .any(|hit| hit["assetId"] == "p1-high-79" && hit["kind"] == "passage"));
    assert_eq!(search("The History of Tea")[0]["kind"], "title");
    let fishbourne = search("Fishbourne Palace")
        .into_iter()
        .find(|hit| hit["assetId"] == "p1-high-171")
        .unwrap();
    assert_eq!(fishbourne["kind"], "question");
    assert_eq!(fishbourne["matchText"], "Fishbourne Palace");
    assert!(search("notscientificqazxz").is_empty());

    let asset = temp.path().join("imported.json");
    let payload = json!({
        "examId": "local-search", "meta": {"title":"Local Import"},
        "passage": {"blocks": [{"blockId":"b1","html":"<p>Arctic calculus</p><p hidden>privatesecretword</p>"}]},
        "questionGroups": [], "answerKey": {"q1":"neverindexthiskey"},
        "reviewExplanations": {"notes":["neverindexthisanalysis"]}
    });
    std::fs::write(&asset, payload.to_string()).unwrap();
    ielts_db::import_asset_payload_file(&conn, &asset).unwrap();
    assert!(search("Arctic calculus")
        .iter()
        .any(|hit| hit["assetId"] == "local-search"));
    for private in [
        "privatesecretword",
        "neverindexthiskey",
        "neverindexthisanalysis",
    ] {
        assert!(search(private).is_empty());
    }
    conn.execute(
        "UPDATE practice_assets SET metadata_json = ? WHERE id='local-search'",
        [r#"{"remoteProvider":"fixture"}"#],
    )
    .unwrap();
    assert!(search("Arctic calculus").is_empty());

    // Simulate a shipped ID replaced by a new, verified OTA revision.
    let mut replacement = payload;
    replacement["examId"] = json!("p1-high-90");
    std::fs::write(&asset, replacement.to_string()).unwrap();
    ielts_db::import_asset_payload_file(&conn, &asset).unwrap();
    assert!(!search("Han Dynasty")
        .iter()
        .any(|hit| hit["assetId"] == "p1-high-90"));
    assert!(search("Arctic calculus")
        .iter()
        .any(|hit| hit["assetId"] == "p1-high-90"));
}
