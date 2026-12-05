use super::*;
use crate::app::state::test_support::test_paths;

#[test]
fn fresh_profile_without_ai_uses_local_writing() {
    let directory = tempfile::tempdir().unwrap();
    let paths = test_paths(directory.path());
    let db = AppDb::open(&paths).unwrap();
    let vault = AppVault::open(&paths).unwrap();
    let configured = load_provider_config(&db, &vault);
    assert!(configured
        .as_ref()
        .is_err_and(|error| is_provider_missing(error)));
    assert!(writing_provider(configured).unwrap().is_none());
}

#[test]
fn provider_errors_are_preserved() {
    let error = writing_provider(Err(ielts_db::DbError::Message(
        "credential manager unavailable".into(),
    )))
    .err()
    .expect("vault failure must reach the caller");
    assert!(matches!(error, ielts_db::DbError::Message(_)));
}
