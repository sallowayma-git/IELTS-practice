use super::*;
use crate::vocab::{read_review, review_vocab_session, ReviewState, ReviewVocabCommand};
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

fn review(conn: &Connection, list_id: Option<&str>) -> ReviewState {
    let cmd = ReviewVocabCommand {
        item_id: "shared".into(),
        grade: 3,
    };
    review_vocab_session(conn, &cmd, &[], list_id)
        .unwrap()
        .review
        .unwrap()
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
    review(&conn, Some("spelling-errors-p1"));
    let other = review(&conn, Some("spelling-errors-master"));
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
    assert!(read_review(&conn, "shared", "spelling-errors-p1").unwrap().is_none());
    assert_eq!(
        read_review(&conn, "shared", "spelling-errors-master").unwrap(),
        Some(other)
    );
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
    review(&conn, Some("reading-highlights"));
    let unscoped = review(&conn, None);
    let other = review(&conn, Some("custom"));
    assert_eq!(remove_items(&conn, "reading-highlights", None).unwrap(), 1);
    assert!(read_review(&conn, "shared", "reading-highlights").unwrap().is_none());
    assert_eq!(crate::get_vocab(&conn, "shared").unwrap().review, Some(unscoped));
    assert_eq!(read_review(&conn, "shared", "custom").unwrap(), Some(other));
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
fn clearing_a_named_list_removes_only_its_reviews_and_members() {
    let conn = fixture();
    upsert_setting(&conn, PREFERENCES, CUSTOM_LISTS,
        &serde_json::json!([{"id":"list:test","title":"Test","members":["shared"]}])).unwrap();
    review(&conn, Some("list:test"));
    let separate = review(&conn, Some("other"));
    let definitions = json!({"shared": {"definition": "我的释义"}});
    upsert_setting(&conn, "vocabulary-list-content", "list:test", &definitions).unwrap();
    assert_eq!(remove_items(&conn, "list:test", None).unwrap(), 1);
    assert_eq!(get_setting(&conn, PREFERENCES, CUSTOM_LISTS).unwrap().unwrap().value[0]["members"], serde_json::json!([]));
    assert!(read_review(&conn, "shared", "list:test").unwrap().is_none());
    assert_eq!(read_review(&conn, "shared", "other").unwrap(), Some(separate));
    assert_eq!(get_setting(&conn, "vocabulary-list-content", "list:test").unwrap().unwrap().value, definitions);
}
