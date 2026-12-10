//! Prompt profile lifecycle: whole-set guidance profiles, one active at a time.

use ielts_db::{
    active_prompt_override, migrate, open_connection, prompt_profile_activate,
    prompt_profile_create, prompt_profile_delete, prompt_profile_item_get,
    prompt_profile_item_save, prompt_profile_rename, prompt_profiles_state, DbOpenOptions,
};
use tempfile::tempdir;

const READING: &str = "coach.reading";
const REVIEW: &str = "writing.review";

fn open_db() -> (tempfile::TempDir, rusqlite::Connection) {
    let dir = tempdir().unwrap();
    let mut conn = open_connection(&DbOpenOptions::create(dir.path().join("v2.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

fn active_count(conn: &rusqlite::Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM prompt_profiles WHERE is_active = 1", [], |r| r.get(0)).unwrap()
}

#[test]
fn empty_state_has_no_profile_and_blank_items() {
    let (_dir, conn) = open_db();
    let state = prompt_profiles_state(&conn).unwrap();
    assert_eq!(state.active_id, None);
    assert!(state.profiles.is_empty());
    assert_eq!(prompt_profile_item_get(&conn, READING).unwrap(), "");
    assert_eq!(active_prompt_override(&conn, READING).unwrap(), None);
}

#[test]
fn first_save_creates_an_unnamed_active_default_profile() {
    let (_dir, conn) = open_db();
    let state = prompt_profile_item_save(&conn, READING, "  多举例子  ").unwrap();
    assert_eq!(state.profiles.len(), 1);
    let profile = &state.profiles[0];
    assert_eq!(profile.name, None);
    assert!(profile.is_active);
    assert_eq!(state.active_id.as_deref(), Some(profile.id.as_str()));
    assert_eq!(profile.customized_points, vec![READING.to_string()]);
    assert_eq!(prompt_profile_item_get(&conn, READING).unwrap(), "多举例子");

    // A second save edits the same profile.
    let state = prompt_profile_item_save(&conn, REVIEW, "短一点").unwrap();
    assert_eq!(state.profiles.len(), 1);
    // Customized points follow catalog order, not save order.
    assert_eq!(state.profiles[0].customized_points, vec![REVIEW.to_string(), READING.to_string()]);
    let (body, profile_id, _) = active_prompt_override(&conn, REVIEW).unwrap().unwrap();
    assert_eq!((body.as_str(), profile_id.as_str()), ("短一点", state.profiles[0].id.as_str()));
}

#[test]
fn a_blank_body_removes_the_item() {
    let (_dir, conn) = open_db();
    prompt_profile_item_save(&conn, READING, "guidance").unwrap();
    let state = prompt_profile_item_save(&conn, READING, " \n\t ").unwrap();
    assert!(state.profiles[0].customized_points.is_empty());
    assert_eq!(prompt_profile_item_get(&conn, READING).unwrap(), "");
    let rows: i64 = conn.query_row("SELECT COUNT(*) FROM prompt_profile_items", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 0);
}

#[test]
fn create_copies_the_active_items_and_activates_the_copy() {
    let (_dir, conn) = open_db();
    prompt_profile_item_save(&conn, READING, "base").unwrap();
    let state = prompt_profile_create(&conn, "  严格版 ").unwrap();
    assert_eq!(state.profiles.len(), 2);
    let copy = state.profiles.iter().find(|p| p.name.as_deref() == Some("严格版")).unwrap();
    assert!(copy.is_active);
    assert_eq!(state.active_id.as_deref(), Some(copy.id.as_str()));
    assert_eq!(copy.customized_points, vec![READING.to_string()]);
    assert_eq!(active_count(&conn), 1);

    // Edits go to the active copy only.
    prompt_profile_item_save(&conn, READING, "strict").unwrap();
    let original = state.profiles.iter().find(|p| p.name.is_none()).unwrap().id.clone();
    prompt_profile_activate(&conn, &original).unwrap();
    assert_eq!(prompt_profile_item_get(&conn, READING).unwrap(), "base");
    prompt_profile_activate(&conn, &copy.id).unwrap();
    assert_eq!(prompt_profile_item_get(&conn, READING).unwrap(), "strict");
    assert_eq!(active_count(&conn), 1);
}

#[test]
fn create_without_an_active_profile_starts_empty_and_needs_a_name() {
    let (_dir, conn) = open_db();
    assert!(prompt_profile_create(&conn, "   ").is_err());
    let state = prompt_profile_create(&conn, "空白").unwrap();
    assert_eq!(state.profiles.len(), 1);
    assert!(state.profiles[0].customized_points.is_empty());
    assert!(state.profiles[0].is_active);
}

#[test]
fn rename_sets_clears_and_limits_the_name() {
    let (_dir, conn) = open_db();
    let id = prompt_profile_item_save(&conn, READING, "x").unwrap().profiles[0].id.clone();
    let state = prompt_profile_rename(&conn, &id, " 日常 ").unwrap();
    assert_eq!(state.profiles[0].name.as_deref(), Some("日常"));
    let state = prompt_profile_rename(&conn, &id, "  ").unwrap();
    assert_eq!(state.profiles[0].name, None);
    assert!(prompt_profile_rename(&conn, &id, &"名".repeat(41)).is_err());
    assert!(prompt_profile_rename(&conn, &id, &"名".repeat(40)).is_ok());
    assert!(prompt_profile_rename(&conn, "missing", "x").is_err());
}

#[test]
fn deleting_the_active_profile_activates_the_most_recently_updated_one() {
    let (_dir, conn) = open_db();
    prompt_profile_item_save(&conn, READING, "a").unwrap();
    let b = prompt_profile_create(&conn, "B").unwrap().active_id.unwrap();
    let c = prompt_profile_create(&conn, "C").unwrap().active_id.unwrap();
    // Touch B last: it is the newest remaining profile when C goes.
    prompt_profile_activate(&conn, &b).unwrap();
    prompt_profile_item_save(&conn, READING, "b edited").unwrap();
    prompt_profile_activate(&conn, &c).unwrap();

    let state = prompt_profile_delete(&conn, &c).unwrap();
    assert_eq!(state.active_id.as_deref(), Some(b.as_str()));
    assert_eq!(active_count(&conn), 1);
    assert_eq!(prompt_profile_item_get(&conn, READING).unwrap(), "b edited");

    // Deleting an inactive profile leaves the active one alone.
    let unnamed = state.profiles.iter().find(|p| p.name.is_none()).unwrap().id.clone();
    let state = prompt_profile_delete(&conn, &unnamed).unwrap();
    assert_eq!(state.active_id.as_deref(), Some(b.as_str()));

    // The last profile goes: nothing is active and nothing is left to leak.
    let state = prompt_profile_delete(&conn, &b).unwrap();
    assert_eq!(state.active_id, None);
    assert!(state.profiles.is_empty());
    let items: i64 = conn.query_row("SELECT COUNT(*) FROM prompt_profile_items", [], |r| r.get(0)).unwrap();
    assert_eq!(items, 0, "items cascade with their profile");
    assert!(prompt_profile_delete(&conn, &b).is_err());
}

#[test]
fn limits_and_unknown_points_are_rejected_without_side_effects() {
    let (_dir, conn) = open_db();
    assert!(prompt_profile_item_save(&conn, "coach.nope", "x").is_err());
    assert!(prompt_profile_item_get(&conn, "coach.nope").is_err());
    assert!(prompt_profile_item_save(&conn, READING, &"字".repeat(2001)).is_err());
    assert!(prompt_profile_item_save(&conn, REVIEW, &"字".repeat(8001)).is_err());
    assert!(prompt_profiles_state(&conn).unwrap().profiles.is_empty(), "a rejected save creates no profile");
    assert!(prompt_profile_item_save(&conn, READING, &"字".repeat(2000)).is_ok());
    assert!(prompt_profile_item_save(&conn, REVIEW, &"字".repeat(8000)).is_ok());
    assert!(prompt_profile_activate(&conn, "missing").is_err());
}

#[test]
fn profiles_list_in_creation_order() {
    let (_dir, conn) = open_db();
    prompt_profile_item_save(&conn, READING, "a").unwrap();
    prompt_profile_create(&conn, "第二").unwrap();
    let state = prompt_profile_create(&conn, "第三").unwrap();
    let names: Vec<_> = state.profiles.iter().map(|p| p.name.clone()).collect();
    assert_eq!(names, vec![None, Some("第二".to_string()), Some("第三".to_string())]);
}

#[test]
fn a_save_with_profiles_but_none_active_reuses_the_newest_profile() {
    let (_dir, conn) = open_db();
    prompt_profile_item_save(&conn, READING, "a").unwrap();
    let older = prompt_profile_create(&conn, "旧").unwrap().active_id.unwrap();
    let newest = prompt_profile_create(&conn, "新").unwrap().active_id.unwrap();
    conn.execute("UPDATE prompt_profiles SET is_active = 0", []).unwrap();
    let state = prompt_profile_item_save(&conn, REVIEW, "b").unwrap();
    assert_eq!(state.profiles.len(), 3, "no extra default profile is created");
    assert_eq!(state.active_id.as_deref(), Some(newest.as_str()));
    assert_ne!(older, newest);
}
