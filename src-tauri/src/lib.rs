//! Tauri 2 shell for IELTS Practice.
//!
//! Phase 2: boot Vue UI; diagnostics / paths.
//! Phase 4: unified history, settings, backup, secret-ref commands.

pub(crate) mod agent;
pub(crate) mod ai;
pub(crate) mod cognitive_runtime;
pub mod app;
pub mod commands;
#[path = "../../plug/jiufen/host.rs"]
mod jiufen;
#[allow(dead_code)]
#[path = "../../plug/idictation/host.rs"]
mod idictation;
#[cfg(test)]
mod ipc_acl_tests;

use tauri::Manager;

/// Check the installed sidecar against this executable's compiled identity,
/// without opening a window or touching application data.
pub fn verify_bundled_sidecar() -> Result<(), String> {
    cognitive_runtime::verify_sidecar_hash().map_err(|error| error.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    app::logging::init();

    let paths = app::state::AppPaths::discover();
    if let Err(err) = paths.ensure_layout() {
        tracing::error!(error = %err, "failed to ensure app data layout");
    }

    let db = match app::state::AppDb::open(&paths) {
        Ok(db) => db,
        Err(err) => {
            // Nothing was deleted or rewritten: a failed migration rolls back and
            // a failed snapshot stops the migration before it starts.
            app::fatal::report_startup_failure(&paths.logs, &paths.backups, &err.to_string());
            std::process::exit(1);
        }
    };
    // M7-02/R3: on startup, recover abandoned leases and enqueue missing daily
    // journal windows discovered from canonical activity dates. This does
    // not execute business logic here; the in-app consumer starts after setup
    // has recovered business runs. No OS
    // scheduler is implied, so the app makes no promise about work while closed.
    #[cfg(feature = "daily-dream-v1")]
    {
        let now = chrono::Utc::now().to_rfc3339();
        if let Err(err) = db.with_conn(|conn| {
            let report = ielts_db::background_jobs::startup_recovery_with_catch_up(conn, &now, 300)?;
            if report.journal_jobs_enqueued > 0 {
                tracing::info!(
                    requeued = report.requeued_jobs,
                    journal_jobs = report.journal_jobs_enqueued,
                    "background job startup recovery enqueued canonical catch-up windows"
                );
            }
            Ok::<(), ielts_db::DbError>(())
        }) {
            tracing::warn!(error = %err, "background job startup recovery failed");
        }
    }
    // M12-02: on startup, mark threads whose latest checkpoint is non-terminal
    // as interrupted. Write tools are never auto-replayed; the user must retry
    // explicitly. This only records the interrupted state for the UI.
    #[cfg(feature = "agent-threads-v1")]
    {
        if let Err(err) = db.with_conn(ielts_db::restart_recovery) {
            tracing::warn!(error = %err, "agent thread startup recovery failed");
        }
    }
    let vault = match app::state::AppVault::open(&paths) {
        Ok(v) => v,
        Err(err) => {
            tracing::error!(error = %err, "failed to open secret vault");
            panic!("failed to open secret vault: {err}");
        }
    };

    let builder = tauri::Builder::default()
        .plugin(tauri::plugin::Builder::<tauri::Wry>::new("local-prototype-guard")
            .js_init_script(include_str!("app/prototype-guard.js"))
            .build())
        .on_window_event(|window, event| {
            if window.label() == "idictation-product" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                    let _ = window.set_skip_taskbar(true);
                }
            }
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                if let Some(product) = window.app_handle().get_webview_window("idictation-product") {
                    let _ = product.destroy();
                }
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
                let _ = window.unminimize();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(paths)
        .manage(db)
        .manage(vault)
        .manage(jiufen::service::Account::default())
        .manage(commands::online_suite::OnlineSuiteWork::default())
        .manage(idictation::service::Account::default())
        .manage(agent::WorkspaceGrants::default())
        .manage(agent::AgentCancelRegistry::default())
        .manage(commands::backup::BackupImportGrants::default())
        .manage(commands::history::ClearHistoryTokens::default())
        .manage(commands::diagnostics::UpdaterRuntimeState::default())
        .manage(commands::ota::OtaState::default())
        .manage(cognitive_runtime::RuntimeManager::default())
        .invoke_handler(tauri::generate_handler![
            commands::ai::ai_test_provider,
            ai::subscription::commands::ai_sub_list_plugins,
            ai::subscription::commands::ai_sub_begin_login,
            ai::subscription::commands::ai_sub_login_status,
            ai::subscription::commands::ai_sub_submit_callback,
            ai::subscription::commands::ai_sub_cancel_login,
            ai::subscription::commands::ai_sub_list_accounts,
            ai::subscription::commands::ai_sub_remove_account,
            ai::subscription::commands::ai_sub_list_models,
            ai::subscription::commands::ai_sub_test,
            commands::ai::ai_list_configs,
            commands::ai::ai_upsert_config,
            commands::ai::ai_delete_config,
            commands::ai::ai_set_default_config,
            commands::agent::agent_get_workspace,
            commands::agent::agent_run,
            commands::agent::agent_run_attempt_review,
            commands::agent::agent_get_run,
            commands::agent::agent_cancel_run,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent::study_plan_run,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_thread_create,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_thread_append_message,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_thread_list,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_thread_list_messages,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_thread_archive,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_thread_save_checkpoint,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_thread_load_latest_checkpoint,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_thread_request_cancel,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_approval_list,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::agent_approval_decide,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::study_plan_create,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::study_plan_list_items,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::study_plan_get_latest,
            #[cfg(feature = "agent-threads-v1")]
            commands::agent_thread::study_plan_mark_done,
            commands::diagnostics::get_app_info,
            commands::diagnostics::check_for_updates,
            commands::diagnostics::install_update,
            commands::diagnostics::restart_after_update,
            commands::ota::ota_check,
            commands::ota::ota_install_content,
            commands::ota::ota_open_download_page,
            commands::diagnostics::get_startup_diagnostics,
            commands::diagnostics::get_performance_budgets,
            commands::diagnostics::get_query_plan_baselines,
            commands::paths::get_app_data_paths,
            commands::history::list_history,
            commands::history::list_history_attempts,
            commands::history::get_history_detail,
            commands::history::history_writing_statistics,
            commands::history::history_question_statistics,
            commands::history::export_history,
            commands::history::delete_history_attempt,
            commands::history::delete_history_attempts,
            commands::history::history_issue_clear_token,
            commands::history::clear_history,
            commands::history::history_get_retention_policy,
            commands::history::history_set_retention_policy,
            commands::learning::learning_get_attempt_detail,
            commands::learning::learning_compare_attempts,
            commands::learning::learning_get_question_history,
            commands::learning::learning_search_events,
            #[cfg(feature = "learning-observation-v1")]
            commands::learning::learning_observations_snapshot,
            #[cfg(feature = "learning-observation-v1")]
            commands::learning::learning_observations_get_by_ids,
            #[cfg(feature = "learning-observation-v1")]
            commands::learning::learning_events_get_evidence_by_ids,
            #[cfg(all(feature = "memory-core-v1", feature = "developer-tools"))]
            commands::memory::memory_generate_candidates,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::cognitive_runtime_status,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::cognitive_runtime_health,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::cognitive_runtime_cancel,
            #[cfg(all(feature = "memory-core-v1", feature = "developer-tools"))]
            commands::memory::cognitive_runtime_restart,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::memory_promote_candidate,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::memory_put_explicit_preference,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::memory_list_explicit_preferences,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::memory_delete_explicit_preference,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::memory_context_preview,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::memory_catalog_list,
            #[cfg(feature = "memory-core-v1")]
            commands::memory::memory_forget,
            commands::memory::memory_archive,
            #[cfg(feature = "developer-tools")]
            commands::learning::learning_events_rebuild,
            #[cfg(feature = "developer-tools")]
            commands::learning::learning_events_verify,
            #[cfg(all(feature = "developer-tools", feature = "learning-observation-v1"))]
            commands::learning::learning_observations_rebuild,
            #[cfg(all(feature = "developer-tools", feature = "learning-observation-v1"))]
            commands::learning::learning_observations_verify,
            #[cfg(feature = "learner-model-v1")]
            commands::learner::learner_model_get_state,
            #[cfg(feature = "learner-model-v1")]
            commands::learner::learner_model_get_review_needs,
            #[cfg(all(feature = "developer-tools", feature = "learner-model-v1"))]
            commands::learner::learner_model_rebuild,
            #[cfg(all(feature = "developer-tools", feature = "learner-model-v1"))]
            commands::learner::learner_model_verify,
            #[cfg(feature = "daily-dream-v1")]
            commands::journal::journal_get_daily,
            #[cfg(feature = "daily-dream-v1")]
            commands::journal::journal_rerun,
            #[cfg(feature = "daily-dream-v1")]
            commands::journal::journal_list_versions,
            #[cfg(feature = "daily-dream-v1")]
            commands::journal::dream_run_daily,
            #[cfg(feature = "daily-dream-v1")]
            commands::journal::background_job_status,
            #[cfg(feature = "daily-dream-v1")]
            commands::journal::weekly_report_list,
            commands::journal::weekly_history_list,
            #[cfg(feature = "daily-dream-v1")]
            commands::journal::weekly_report_current,
            // Round-3 audit (A3): `dream_run_weekly` is deliberately NOT
            // registered here. Weekly consolidation writes active memory and
            // supersedes supports, so it must never accept webview-supplied
            // patterns. The only entry is the host-gated sidecar reverse-RPC
            // handler, which calls `commands::journal::run_weekly_consolidation`.
            #[cfg(feature = "daily-dream-v1")]
            commands::journal::memory_record_feedback,
            #[cfg(feature = "daily-dream-v1")]
            commands::journal::consolidation_archive_stale,
            // Soul preferences: reads and audited writes only, all through
            // `ielts_db::soul`; availability does not depend on the dream features.
            commands::soul::soul_get,
            commands::soul::soul_update,
            commands::soul::soul_undo,
            commands::settings::list_settings,
            commands::settings::upsert_setting,
            commands::settings::set_secret,
            commands::settings::list_secret_refs,
            commands::settings::delete_secret,
            commands::backup::create_backup,
            commands::backup::list_backups,
            commands::backup::pick_backup_import_path,
            commands::backup::import_backup_path,
            commands::writing::writing_save_draft,
            commands::writing::writing_get_draft,
            commands::writing::writing_clone_draft,
            commands::writing::writing_submit_attempt,
            commands::writing::writing_start_evaluation,
            commands::writing::writing_list_evaluation_events,
            commands::writing::writing_cancel_evaluation,
            commands::writing::writing_get_evaluation,
            commands::writing::writing_topic_list,
            commands::writing::writing_topic_get,
            commands::writing::writing_topic_upsert,
            commands::writing::writing_topic_delete,
            commands::writing::writing_topic_import,
            commands::writing::writing_topic_statistics,
            commands::writing::writing_prompt_list,
            commands::writing::writing_prompt_get,
            commands::writing::writing_prompt_upsert,
            commands::writing::writing_prompt_import,
            commands::writing::writing_prompt_activate,
            commands::writing::writing_prompt_delete,
            commands::reading::reading_list_assets,
            commands::reading::reading_search_library,
            jiufen::service::jiufen_send_code,
            jiufen::service::jiufen_login,
            jiufen::service::jiufen_restore,
            jiufen::service::jiufen_disconnect,
            jiufen::service::jiufen_is_connected,
            jiufen::catalog::jiufen_library,
            jiufen::practice::jiufen_open_unit,
            jiufen::practice::jiufen_asset_payload,
            jiufen::practice::jiufen_draft_assets,
            jiufen::practice::jiufen_submit,
            jiufen::practice::jiufen_review,
            jiufen::practice::jiufen_listening_audio,
            jiufen::practice::jiufen_study_material,
            idictation::service::idictation_open_login,
            // Settings and libraries share saved-session recovery.
            idictation::service::idictation_connect,
            idictation::service::idictation_disconnect,
            idictation::service::idictation_books,
            idictation::service::idictation_chapters,
            idictation::service::idictation_sync_chapter,
            idictation::reader::idictation_reader_catalog,
            idictation::reader::idictation_open_reader,
            idictation::reader::idictation_reader_payload,
            idictation::reader::idictation_reader_bookmark,
            idictation::reader::idictation_reader_progress,
            idictation::reader_annotations::idictation_reader_annotation,
            idictation::reader::idictation_reader_collections,
            idictation::reader::idictation_open_reader_collection,
            idictation::training::idictation_training_start,
            idictation::training::idictation_training_answer,
            idictation::training::idictation_training_audio,
            idictation::training::idictation_training_finish,
            idictation::training::idictation_training_close,
            idictation::article::idictation_article_books,
            idictation::article::idictation_article_chapters,
            idictation::article::idictation_open_article,
            idictation::article::idictation_article_payload,
            idictation::article::idictation_article_audio,
            idictation::article_dictation::idictation_article_dictation,
            idictation::article_marking::idictation_article_mark,
            idictation::walkman::idictation_walkman_open,
            idictation::article::idictation_article_collections,
            idictation::reading::idictation_reading_catalog,
            idictation::reading::idictation_reading_open,
            idictation::reading::idictation_reading_save,
            idictation::reading::idictation_reading_submit,
            idictation::reading::idictation_reading_review,
            idictation::listening::idictation_listening_catalog,
            idictation::listening::idictation_listening_open,
            idictation::listening::idictation_listening_payload,
            idictation::writing::idictation_writing_catalog,
            idictation::writing::idictation_writing_import,
            idictation::speaking::idictation_speaking_catalog,
            idictation::speaking::idictation_speaking_open,
            idictation::mistakes::idictation_import_mistakes,
            idictation::synonym::idictation_synonym_books,
            idictation::synonym::idictation_synonym_chapters,
            idictation::synonym::idictation_synonym_chapter,
            commands::reading::reading_pick_practice_asset,
            commands::reading::reading_get_similar_practice,
            commands::reading::reading_get_asset_payload,
            commands::reading::reading_get_pdf_data_url,
            commands::reading::reading_export_archive,
            commands::reading::reading_import_archive,
            commands::reading::reading_save_draft,
            commands::reading::reading_get_open_draft,
            commands::reading::reading_patch_answer,
            commands::reading::reading_submit_attempt,
            commands::listening::listening_list_assets,
            commands::listening::listening_get_asset_payload,
            commands::listening::listening_get_audio_data_url,
            commands::listening::listening_save_draft,
            commands::listening::listening_get_open_draft,
            commands::listening::listening_submit_attempt,
            commands::modes::suite_create,
            commands::online_suite::online_suite_create,
            commands::online_suite::online_suite_get,
            commands::online_suite::online_suite_list,
            commands::online_suite::online_suite_retry,
            commands::online_suite::online_suite_save,
            commands::online_suite::online_suite_submit,
            commands::online_suite::online_suite_restart,
            commands::modes::suite_prepare,
            commands::modes::suite_start,
            commands::modes::suite_save_progress,
            commands::modes::suite_submit_all,
            commands::modes::suite_list_active,
            commands::modes::suite_get,
            commands::modes::suite_get_review,
            commands::modes::suite_compare,
            commands::modes::suite_get_ai_review,
            commands::modes::suite_restart,
            commands::modes::reading_suite_owner,
            commands::modes::suite_submit_passage,
            commands::modes::suite_save_passage_draft,
            commands::modes::suite_cancel,
            commands::modes::endless_create,
            commands::modes::endless_get,
            commands::modes::endless_list_active,
            commands::modes::endless_save_passage_draft,
            commands::modes::endless_cancel,
            commands::modes::endless_advance,
            commands::modes::endless_submit,
            commands::modes::memorize_create,
            commands::modes::memorize_finish,
            commands::modes::timer_elapsed_seconds,
            commands::modes::timer_should_auto_submit,
            commands::enrichment::annotation_upsert,
            commands::enrichment::annotation_list,
            commands::enrichment::annotation_delete,
            commands::enrichment::annotation_revalidate,
            commands::enrichment::dictionary_lookup,
            commands::enrichment::dictionary_import,
            commands::enrichment::vocab_upsert,
            commands::enrichment::vocab_list,
            commands::enrichment::vocab_review,
            commands::enrichment::vocab_delete,
            commands::vocabulary_books::vocab_books,
            commands::vocabulary_books::vocab_remove_list_items,
            commands::vocabulary_books::vocab_initialize_core,
            commands::vocabulary_books::vocab_restore_progress,
            commands::vocabulary_books::vocab_merge_wordlist,
            commands::vocabulary_books::vocab_record_listening_spelling,
            commands::vocabulary_books::vocab_book_units,
            commands::vocabulary_books::vocab_book_words,
            commands::enrichment::coach_ensure_thread,
            commands::enrichment::coach_list_messages,
            commands::enrichment::coach_run,
            commands::enrichment::suite_run_ai_review,
            commands::enrichment::coach_forget_preference,
            #[cfg(feature = "learning-observation-v1")]
            commands::coach_feedback::coach_record_feedback,
            #[cfg(feature = "learning-observation-v1")]
            commands::coach_feedback::coach_list_feedback,
            #[cfg(feature = "memory-core-v1")]
            commands::memory_card::coach_confirm_memory_card,
            commands::memory_card::coach_notebook_preference_queue,
            #[cfg(feature = "memory-core-v1")]
            commands::memory_card::coach_dismiss_memory_card,
            #[cfg(feature = "learning-observation-v1")]
            commands::coach_feedback::coach_record_reask_link,
            #[cfg(feature = "learning-observation-v1")]
            commands::coach_feedback::coach_record_strategy_assignment,
        ])
        .setup(|app| {
            // Register now, parse off the main thread: startup never waits on the 5 MB file.
            let ecdict = app
                .path()
                .resource_dir()?
                .join("wordlists")
                .join("ecdict_reading.bundle.js");
            app.manage(commands::enrichment::BundledDictionaryState::new(ecdict));
            let warm = app.handle().clone();
            std::thread::spawn(move || {
                warm.state::<commands::enrichment::BundledDictionaryState>()
                    .get();
            });
            let paths = app.state::<app::state::AppPaths>();
            let db = app.state::<app::state::AppDb>();
            if let Err(error) = jiufen::practice::migrate_local_records(&db) {
                tracing::error!(%error, "jiufen local record migration failed");
            }
            // Bundled packs, or a newer signed content pack installed by OTA.
            commands::ota::seed_content_at_startup(app.handle(), &paths, &db)?;
            // The listening pack is optional: a build without it stays usable,
            // and a bad pack is logged instead of aborting startup.
            let listening_pack = app.path().resource_dir()?.join("listening");
            if listening_pack.join("manifest.json").is_file() {
                match db
                    .with_conn(|conn| ielts_db::seed_builtin_listening_pack(conn, &listening_pack))
                {
                    Ok(assets) => tracing::info!(
                        assets,
                        "validated and indexed bundled listening resources"
                    ),
                    Err(err) => {
                        tracing::error!(error = %err, "failed to seed bundled listening resources")
                    }
                }
            } else {
                tracing::info!(
                    path = %listening_pack.display(),
                    "listening resource pack absent; skipping seed"
                );
            }
            match db.with_conn(|conn| ielts_db::recover_interrupted_sessions(conn)) {
                Ok(n) if n > 0 => {
                    tracing::warn!(count = n, "marked interrupted evaluation sessions")
                }
                Ok(_) => {}
                Err(err) => tracing::error!(error = %err, "failed to recover evaluation sessions"),
            }
            match db.with_conn(ielts_db::recover_interrupted_dream_runs) {
                Ok(n) if n > 0 => {
                    tracing::warn!(count = n, "marked interrupted dream runs")
                }
                Ok(_) => {}
                Err(err) => tracing::error!(error = %err, "failed to recover dream runs"),
            }
            match db.with_conn(ielts_db::recover_interrupted_agent_runs) {
                Ok(report) if report.runs > 0 || report.tool_calls > 0 => tracing::warn!(
                    runs = report.runs,
                    tool_calls = report.tool_calls,
                    "marked interrupted Agent work"
                ),
                Ok(_) => {}
                Err(err) => tracing::error!(error = %err, "failed to recover Agent work"),
            }
            tracing::info!(
                app_data = %paths.app_data.display(),
                db = %paths.v2_db_path().display(),
                "IELTS Practice Tauri shell ready"
            );
            Ok(())
        });

    let app = builder
        .build(tauri::generate_context!())
        .expect("error while building IELTS Practice Tauri application");
    #[cfg(feature = "daily-dream-v1")]
    let mut daily_worker: Option<tauri::async_runtime::JoinHandle<()>> = None;
    app.run(move |app, event| {
        // Tauri runs setup at Ready, not at build. Starting earlier races
        // startup recovery, which can interrupt this process's own Dream.
        #[cfg(feature = "daily-dream-v1")]
        if matches!(event, tauri::RunEvent::Ready) && daily_worker.is_none() {
            daily_worker = Some(app::daily_worker::start(app.clone()));
        }
        if matches!(event, tauri::RunEvent::Exit) {
            #[cfg(feature = "daily-dream-v1")]
            if let Some(worker) = daily_worker.take() {
                worker.abort();
            }
            let runtime = app.state::<cognitive_runtime::RuntimeManager>();
            if let Err(error) = tauri::async_runtime::block_on(runtime.shutdown()) {
                tracing::warn!(%error, "failed to shut down Python cognitive runtime cleanly");
            }
        }
    });
}
