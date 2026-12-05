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

#[test]
fn initial_and_on_demand_writing_share_the_zero_retry_runtime() {
    let source = include_str!("../../../src-tauri/src/commands/writing.rs");
    let loader = source.split("fn load_writing_runtime(").nth(1).unwrap();
    let loader = loader.split("#[tauri::command]").next().unwrap();
    assert!(loader.contains("load_runtime_from_provider_config("));
    assert!(loader.contains(".with_transport_retries(0)"));
    let initial = source.split("fn writing_start_evaluation(").nth(1).unwrap();
    let initial = initial.split("#[tauri::command]").next().unwrap();
    let on_demand = source.split("fn generate_lexical<R:").nth(1).unwrap();
    let on_demand = on_demand.split("#[tauri::command]").next().unwrap();
    assert!(initial.contains("load_writing_runtime("));
    assert!(on_demand.contains("load_writing_runtime("));
}

#[test]
fn both_writing_commands_await_the_blocking_dictionary_loader() {
    let source = include_str!("../../../src-tauri/src/commands/writing.rs");
    let loader = source.split("fn load_writing_dictionary<").nth(1).unwrap();
    let loader = loader.split("#[tauri::command]").next().unwrap();
    assert!(loader.contains("spawn_blocking("));
    let initial = source.split("fn writing_start_evaluation(").nth(1).unwrap();
    let initial = initial.split("#[tauri::command]").next().unwrap();
    let on_demand = source.split("fn generate_lexical<R:").nth(1).unwrap();
    let on_demand = on_demand.split("#[tauri::command]").next().unwrap();
    assert!(initial.contains("load_writing_dictionary(&app).await"));
    assert!(on_demand.contains("load_writing_dictionary(app).await"));
}

#[tokio::test]
async fn writing_dictionary_loader_returns_the_cached_bundle_or_none() {
    use tauri::test::{mock_builder, mock_context, noop_assets};

    let directory = tempfile::tempdir().unwrap();
    let bundle = directory.path().join("dictionary.js");
    std::fs::write(&bundle, r#"const dictionary = { entries: [{"w":"effective","t":"useful"}] };"#)
        .unwrap();
    let app = mock_builder()
        .manage(BundledDictionaryState::new(bundle.clone()))
        .build(mock_context(noop_assets()))
        .unwrap();
    let first = load_writing_dictionary(app.handle()).await.unwrap();
    assert!(first.get("effective").is_some());
    std::fs::write(bundle, "invalid bundle").unwrap();
    let cached = load_writing_dictionary(app.handle()).await.unwrap();
    assert!(std::ptr::eq(first, cached));

    let app = mock_builder()
        .manage(BundledDictionaryState::new(directory.path().join("missing.js")))
        .build(mock_context(noop_assets()))
        .unwrap();
    assert!(load_writing_dictionary(app.handle()).await.is_none());
}

#[test]
fn writing_lexical_work_shares_a_lock_only_with_the_same_attempt() {
    let work = WritingLexicalWork::default();
    let first = work.attempt_lock("attempt-1");
    let other_call = work.attempt_lock("attempt-1");
    let other_attempt = work.attempt_lock("attempt-2");
    let guard = first.try_lock().unwrap();
    assert!(other_call.try_lock().is_err());
    assert!(other_attempt.try_lock().is_ok());
    drop(guard);
    assert!(other_call.try_lock().is_ok());
}
