use super::*;
use crate::vocab::{review_word, ReviewState};
use ielts_domain::srs::Grade;
use serde_json::json;

fn fixture() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    crate::migrate(&mut conn).unwrap();
    crate::upsert_vocab(
        &conn,
        &crate::UpsertVocabCommand {
            id: Some("shared".into()),
            term: "abandon".into(),
            definition: None,
            phonetic: None,
            part_of_speech: None,
            example: None,
            source_asset_id: None,
            source_attempt_id: None,
            tags: ["reading", "listening-spelling", "listening-spelling-p1", "custom"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        },
    )
    .unwrap();
    conn
}

/// The word has one memory, whatever lists it belongs to.
fn review(conn: &Connection) -> ReviewState {
    review_word(conn, "shared", Grade::Good, chrono::Utc::now()).unwrap();
    crate::get_vocab(conn, "shared").unwrap().review.unwrap()
}

#[test]
fn removing_spelling_membership_keeps_the_word_other_lists_and_their_counters() {
    let conn = fixture();
    upsert_setting(
        &conn,
        "vocabulary-spelling",
        "shared",
        &json!({"count":6,"p1":2,"p4":1}),
    )
    .unwrap();
    let memory = review(&conn);
    upsert_setting(
        &conn,
        "vocabulary-list-content",
        "spelling-errors-p1",
        &json!({"shared": {"definition":"P1"}, "other": {"definition":"Other"}}),
    )
    .unwrap();
    upsert_setting(
        &conn,
        "vocabulary-list-order",
        "spelling-errors-p1",
        &json!(["shared", "other"]),
    )
    .unwrap();
    assert_eq!(
        remove_items(&conn, "spelling-errors-p1", Some("shared")).unwrap(),
        1
    );
    assert_eq!(
        remove_items(&conn, "spelling-errors-p1", Some("shared")).unwrap(),
        0
    );
    assert_eq!(
        crate::get_vocab(&conn, "shared").unwrap().tags,
        ["reading", "listening-spelling", "custom"]
    );
    assert_eq!(crate::get_vocab(&conn, "shared").unwrap().review, Some(memory));
    let content = get_setting(&conn, "vocabulary-list-content", "spelling-errors-p1")
        .unwrap()
        .unwrap();
    assert_eq!(content.value, json!({"other": {"definition":"Other"}}));
    let order = get_setting(&conn, "vocabulary-list-order", "spelling-errors-p1")
        .unwrap()
        .unwrap();
    assert_eq!(order.value, json!(["other"]));
    let stats = get_setting(&conn, "vocabulary-spelling", "shared")
        .unwrap()
        .unwrap();
    assert_eq!(stats.value, json!({"count":6,"p4":1}));
    assert!(remove_items(&conn, "default", None).is_err());
}

#[test]
fn clearing_reading_scope_purges_only_reading_occurrences_and_preserves_shared_word() {
    let conn = fixture();
    let reading = json!(["reading", "article"]).to_string();
    let listening = json!(["listening", "article"]).to_string();
    let source = json!({
        (reading.clone()): {"occurrences": [{"itemId":"shared"}, {"itemId":"retained"}],
            "manual":["shared"],"excluded":["before"]},
        (listening.clone()): {"occurrences": [{"itemId":"shared"}]}
    });
    upsert_setting(
        &conn,
        PREFERENCES,
        "reading-vocabulary-occurrences",
        &source,
    )
    .unwrap();
    let memory = review(&conn);
    assert_eq!(remove_items(&conn, "reading-highlights", None).unwrap(), 1);
    assert_eq!(crate::get_vocab(&conn, "shared").unwrap().review, Some(memory));
    let entry = get_setting(&conn, PREFERENCES, "reading-vocabulary-occurrences")
        .unwrap()
        .unwrap();
    assert_eq!(
        entry.value[&reading],
        json!({
            "occurrences":[{"itemId":"retained"}], "manual":[], "excluded":["before","shared"]
        })
    );
    assert_eq!(entry.value[&listening], source[&listening]);
    assert_eq!(crate::get_vocab(&conn, "shared").unwrap().term, "abandon");
}


#[test]
fn clearing_a_named_list_removes_its_members_and_keeps_the_memory() {
    let conn = fixture();
    upsert_setting(&conn, PREFERENCES, CUSTOM_LISTS,
        &serde_json::json!([{"id":"list:test","title":"Test","members":["shared"]}])).unwrap();
    let memory = review(&conn);
    let definitions = json!({"shared": {"definition": "我的释义"}});
    upsert_setting(&conn, "vocabulary-list-content", "list:test", &definitions).unwrap();
    assert_eq!(remove_items(&conn, "list:test", None).unwrap(), 1);
    assert_eq!(get_setting(&conn, PREFERENCES, CUSTOM_LISTS).unwrap().unwrap().value[0]["members"], serde_json::json!([]));
    assert_eq!(crate::get_vocab(&conn, "shared").unwrap().review, Some(memory));
    assert_eq!(get_setting(&conn, "vocabulary-list-content", "list:test").unwrap().unwrap().value, definitions);
}
