use super::*;
use serde_json::json;

#[test]
fn directories_are_partitioned_by_operation_scope_and_active_account() {
    let mut session = Session::default();
    session.owner = Some("one".into());
    let mine = json!({"s_id":2, "scene_type":1, "check_data":1});
    let other = json!({"s_id":152, "scene_type":1, "check_data":1});
    session.directory.insert("books", mine.clone(), json!([1]));
    session.directory.insert("books", other.clone(), json!([2]));
    assert_eq!(session.directory.get("books", &mine), Some(&json!([1])));
    assert_eq!(session.directory.get("books", &other), Some(&json!([2])));
    assert!(session.directory.get("chapters", &mine).is_none());
    session.reset();
    assert!(session.directory.get("books", &mine).is_none());
}

#[test]
fn entries_expire_without_sliding_and_memory_is_bounded() {
    let mut directory = Directory::default();
    directory.insert("books", json!(1), json!("a".repeat(MAX_BYTES)));
    assert!(directory.pages.is_empty());
    for scope in 0..=CAPACITY {
        directory.insert("readerCatalog", json!(scope), json!([scope]));
    }
    assert_eq!(directory.pages.len(), CAPACITY);
    assert!(directory.get("readerCatalog", &json!(0)).is_none());
    directory.pages[0].created -= TTL;
    assert!(directory.get("readerCatalog", &json!(1)).is_none());
    directory.insert("readerCatalog", json!(2), json!(["updated"]));
    assert_eq!(directory.get("readerCatalog", &json!(2)), Some(&json!(["updated"])));
}
