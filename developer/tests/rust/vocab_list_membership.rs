use super::*;
use serde_json::json;

fn fixture() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    crate::migrate(&mut conn).unwrap();
    conn.execute(
        "INSERT INTO vocabulary_items(id,term,normalized_term,tags_json,created_at,updated_at)
         VALUES ('shared','abandon','abandon',?1,'now','now')",
        [json!([
            "reading",
            "listening-spelling",
            "listening-spelling-p1",
            "custom"
        ])
        .to_string()],
    )
    .unwrap();
    conn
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
    for (list, correct_count) in [("spelling-errors-p1", 1), ("spelling-errors-master", 5)] {
        let review = crate::vocab::ReviewState {
            ease: 2.5, initialized: false, intra_cycles: 0, correct_count, legacy_box: None,
            interval_days: 1.0, repetitions: 0, due_at: None, last_reviewed_at: None, lapses: 0,
        };
        crate::vocab::list_review::save(&conn, list, "shared", &review).unwrap();
    }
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
    let review = |list| crate::vocab::list_review::load(&conn, list, "shared").unwrap();
    assert!(review("spelling-errors-p1").is_none());
    assert!(review("spelling-errors-master").is_some());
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
    assert_eq!(remove_items(&conn, "reading-highlights", None).unwrap(), 1);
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
