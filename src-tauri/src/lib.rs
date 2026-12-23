//! Tauri 2 shell for IELTS EVO.
//!
//! Phase 2: boot Vue UI; diagnostics / paths.
//! Phase 4: unified history, settings, backup, secret-ref commands.

pub(crate) mod agent;
pub(crate) mod ai;
pub(crate) mod cognitive_runtime;
pub mod app;
pub mod commands;
pub mod lan;
mod device_sync;
#[path = "../../plug/jiufen/host.rs"]
mod jiufen;
#[allow(dead_code)]
#[path = "../../plug/idictation/host.rs"]
mod idictation;
mod local_dictation_audio;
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

    use app::state::{AppDb, AppPaths, IntegrityStatus};

    let context = tauri::generate_context!();
    let paths = AppPaths::discover();
    let failure = match AppDb::open(&paths) {
        Ok(db) => match db.integrity() {
            IntegrityStatus::Ok => {
                run_with_database(paths, db, context);
                return;
            }
            IntegrityStatus::Corrupt { detail } => detail.clone(),
        },
        Err(error) => error.to_string(),
    };
    tracing::error!(%failure, "opening database recovery instead of normal startup");
    let logs = paths.logs.clone();
    if let Err(error) = app::recovery::run(paths, failure, context) {
        app::fatal::report_startup_failure(&logs, &error.to_string());
    }
}

fn run_with_database(
    paths: app::state::AppPaths,
    db: app::state::AppDb,
    context: tauri::Context<tauri::Wry>,
) {
    app::startup::pre_setup_writes(&db);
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
        .register_asynchronous_uri_scheme_protocol(app::audio_protocol::SCHEME, app::audio_protocol::handle)
        .manage(paths)
        .manage(db)
        .manage(vault)
        .manage(jiufen::service::Account::default())
        .manage(commands::online_suite::OnlineSuiteWork::default())
        .manage(commands::writing::WritingLexicalWork::default())
        .manage(idictation::service::Account::default())
        .manage(agent::WorkspaceGrants::default())
        .manage(commands::agent::WorkspaceConversations::default())
        .manage(agent::AgentCancelRegistry::default())
        .manage(commands::backup::BackupImportGrants::default())
        .manage(commands::history::ClearHistoryTokens::default())
        .manage(commands::enrichment::ExpressionReports::default())
        .manage(commands::diagnostics::UpdaterRuntimeState::default())
        .manage(commands::ota::OtaState::default())
        .manage(cognitive_runtime::RuntimeManager::default())
        .manage(lan::Lan::default())
        .manage(device_sync::SyncService::default())
        .channel_interceptor(lan::interceptor)
        .invoke_handler(tauri::generate_handler![
            device_sync::device_sync,
            lan::commands::lan_status,
            lan::commands::lan_start,
            lan::commands::lan_stop,
            lan::commands::lan_disconnect,
            lan::commands::lan_resolve_pair,
            app::recovery::db_recovery_status,
            app::recovery::db_recovery_open_directory,
            app::recovery::db_recovery_retry,
            app::recovery::db_recovery_verify_backup,
            app::recovery::db_recovery_restore,
            commands::ai::ai_test_provider,
            commands::ai::vocab_generate_story,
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
            commands::agent::study_plan_run,
            commands::agent_thread::agent_thread_create,
            commands::agent_thread::agent_thread_append_message,
            commands::agent_thread::agent_thread_list,
            commands::agent_thread::agent_thread_list_messages,
            commands::agent_thread::agent_thread_archive,
            commands::agent_thread::agent_approval_list,
            commands::agent_thread::agent_approval_decide,
            commands::agent_thread::study_plan_list_items,
            commands::agent_thread::study_plan_get_latest,
            commands::checklist::checklist,
            commands::authoring::authoring,
            commands::exam_audio::authoring_pick_audio,
            commands::practice_sets::practice_sets,
            commands::exam_import::exam_import_run,
            commands::exam_import::exam_import_cancel,
            commands::day_mood::day_moods,
            commands::day_mood::day_mood_set,
            commands::review_queue::review_queue,
            commands::review_queue::review_rate,
            commands::agent_thread::study_plan_mark_done,
            commands::diagnostics::get_app_info,
            commands::diagnostics::open_author_profile,
            commands::diagnostics::open_project_repository,
            commands::diagnostics::install_update,
            commands::diagnostics::pause_update_download,
            commands::diagnostics::restart_after_update,
            commands::ota::ota_check,
            commands::ota::ota_content_control,
            commands::ota::ota_install_content,
            commands::ota::ota_open_download_page,
            commands::history::list_history,
            commands::history::list_history_attempts,
            commands::history::history_activity_days,
            commands::history::get_history_detail,
            commands::history::history_writing_statistics,
            commands::history::history_question_statistics,
            commands::history::mistake_book_get,
            commands::history::mistake_book_save_reason,
            commands::history::mistake_book_delete_reason,
            commands::history::mistake_book_save_entry,
            commands::practice_library::practice_library_progress,
            commands::practice_library::practice_library_update_flags,
            commands::history::export_history,
            commands::history::delete_history_attempts,
            commands::history::history_issue_clear_token,
            commands::history::clear_history,
            commands::learning::learning_compare_attempts,
            commands::learning::learning_observations_get_by_ids,
            commands::learning::learning_events_get_evidence_by_ids,
            commands::memory::cognitive_runtime_status,
            #[cfg(feature = "developer-tools")]
            commands::memory::cognitive_runtime_restart,
            commands::memory::memory_put_explicit_preference,
            commands::memory::memory_list_explicit_preferences,
            commands::memory::memory_delete_explicit_preference,
            commands::memory::memory_context_preview,
            commands::memory::memory_catalog_list,
            commands::memory::memory_forget,
            commands::memory::memory_archive,
            #[cfg(feature = "developer-tools")]
            commands::learning::learning_events_rebuild,
            #[cfg(feature = "developer-tools")]
            commands::learning::learning_events_verify,
            #[cfg(feature = "developer-tools")]
            commands::learning::learning_observations_rebuild,
            #[cfg(feature = "developer-tools")]
            commands::learning::learning_observations_verify,
            commands::learner::learner_model_get_state,
            commands::learner::learner_model_get_review_needs,
            #[cfg(feature = "developer-tools")]
            commands::learner::learner_model_rebuild,
            #[cfg(feature = "developer-tools")]
            commands::learner::learner_model_verify,
            commands::journal::journal_get_daily,
            commands::journal::dream_run_daily,
            commands::journal::background_job_status,
            commands::journal::weekly_report_list,
            commands::journal::weekly_report_current,
            // Round-3 audit (A3): `dream_run_weekly` is deliberately NOT
            // registered here. Weekly consolidation writes active memory and
            // supersedes supports, so it must never accept webview-supplied
            // patterns. The only entry is the host-gated sidecar reverse-RPC
            // handler, which calls `commands::journal::run_weekly_consolidation`.
            commands::journal::memory_record_feedback,
            // Soul preferences: reads and audited writes only, all through
            // `ielts_db::soul`; availability does not depend on the dream features.
            commands::soul::soul_get,
            commands::soul::soul_update,
            commands::soul::soul_undo,
            commands::soul::soul_restore,
            commands::soul::soul_delete_revision,
            commands::settings::list_settings,
            commands::settings::upsert_setting,
            commands::settings::save_model_temperatures,
            commands::settings::set_secret,
            commands::settings::list_secret_refs,
            commands::backup::create_backup,
            commands::backup::create_restore_point,
            commands::backup_status::backup_status_get,
            commands::storage::storage_usage_get,
            commands::storage::storage_compact,
            commands::storage::storage_cleanup,
            commands::backup_status::backup_mirror_dir_set,
            commands::backup_status::backup_mirror_dir_pick,
            commands::backup::list_backups,
            commands::backup::pick_backup_import_path,
            commands::backup::import_backup_path,
            commands::writing::writing_feedback_entries_list,
            commands::writing::writing_feedback_entry_save,
            commands::writing::writing_feedback_entry_delete,
            commands::writing::writing_save_draft,
            commands::writing::writing_get_draft,
            commands::writing::writing_clone_draft,
            commands::writing::writing_submit_attempt,
            commands::writing::writing_start_evaluation,
            commands::writing::writing_list_evaluation_events,
            commands::writing::writing_cancel_evaluation,
            commands::writing::writing_get_evaluation,
            commands::writing::writing_generate_lexical,
            commands::writing_simulation::writing_simulation_start,
            commands::writing_simulation::writing_simulation_get,
            commands::writing_simulation::writing_simulation_list,
            commands::writing_simulation::writing_simulation_save,
            commands::writing_simulation::writing_simulation_submit,
            commands::writing::writing_topic_list,
            commands::writing::writing_topic_get,
            commands::writing::writing_topic_upsert,
            commands::writing::writing_topic_delete,
            commands::writing::writing_topic_import,
            commands::writing::writing_topic_statistics,
            commands::prompt_profiles::prompt_points_list,
            commands::prompt_profiles::prompt_profiles_state,
            commands::prompt_profiles::prompt_profile_item_get,
            commands::prompt_profiles::prompt_profile_item_save,
            commands::prompt_profiles::prompt_profile_create,
            commands::prompt_profiles::prompt_profile_activate,
            commands::prompt_profiles::prompt_profile_rename,
            commands::prompt_profiles::prompt_profile_delete,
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
            idictation::reading::idictation_reading_state,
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
            commands::zyz_import::reading_preview_zyz_import,
            commands::zyz_import::reading_commit_zyz_import,
            commands::reading::reading_save_draft,
            commands::reading::reading_get_open_draft,
            commands::reading::reading_patch_answer,
            commands::reading::reading_submit_attempt,
            commands::listening::listening_list_assets,
            commands::listening::listening_get_asset_payload,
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
            commands::modes::timer_read,
            commands::enrichment::annotation_upsert,
            commands::enrichment::annotation_list,
            commands::enrichment::annotation_delete,
            commands::enrichment::annotation_revalidate,
            commands::enrichment::dictionary_lookup,
            commands::sentence_analysis::sentence_analysis_lookup,
            commands::enrichment::vocab_upsert,
            commands::enrichment::vocab_list,
            commands::enrichment::vocab_expressions,
            commands::enrichment::vocab_expression_progress,
            commands::enrichment::vocab_expression_history,
            commands::enrichment::vocab_expression_results,
            commands::enrichment::vocab_record_answer,
            commands::enrichment::vocab_record_dictation_answer,
            commands::enrichment::vocab_dictation_mistakes,
            commands::enrichment::vocab_dictation_set_known,
            commands::enrichment::vocab_dictation_known_ids,
            commands::enrichment::vocab_dictation_dismiss_mistakes,
            commands::enrichment::vocab_dictation_stats,
            commands::enrichment::vocab_dictation_mistake_facets,
            commands::enrichment::vocab_dictation_word_audio,
            commands::enrichment::vocab_answer_history,
            commands::enrichment::vocab_wordbook_answer_summary,
            commands::enrichment::vocab_delete,
            commands::vocabulary_books::vocab_books,
            commands::vocabulary_books::vocab_remove_list_items,
            commands::vocabulary_books::vocab_initialize_core,
            commands::vocabulary_books::vocab_restore_progress,
            commands::vocabulary_books::vocab_list_metadata,
            commands::vocabulary_books::vocab_merge_wordlist,
            commands::vocabulary_books::vocab_record_listening_spelling,
            commands::vocabulary_books::vocab_book_units,
            commands::vocabulary_books::vocab_book_member_ids,
            commands::vocabulary_books::vocab_book_words,
            commands::enrichment::coach_ensure_thread,
            commands::enrichment::coach_list_messages,
            commands::enrichment::coach_run,
            commands::companion::companion_profile_get,
            commands::companion::companion_profile_set_name,
            commands::companion::companion_threads_list,
            commands::companion::companion_thread_get,
            commands::companion::companion_thread_rename,
            commands::companion::companion_thread_pin,
            commands::companion::companion_thread_delete,
            commands::companion::companion_send,
            commands::companion::companion_cancel,
            commands::companion::companion_schedule_undo,
            commands::companion::companion_goal_undo,
            commands::enrichment::suite_run_ai_review,
            commands::enrichment::coach_forget_preference,
            commands::coach_feedback::coach_record_feedback,
            commands::coach_feedback::coach_list_feedback,
            commands::memory_card::coach_confirm_memory_card,
            commands::memory_card::coach_notebook_preference_queue,
            commands::memory_card::coach_dismiss_memory_card,
            commands::coach_feedback::coach_record_reask_link,
        ])
        .setup(|app| {
            // Register now, parse off the main thread: startup never waits on the 5 MB file.
            let ecdict = app
                .path()
                .resource_dir()?
                .join("wordlists")
                .join("ecdict_reading.bundle.js");
            app.manage(commands::enrichment::BundledDictionaryState::new(ecdict));
            app.manage(commands::sentence_analysis::SentenceAnalysisState::new(
                app.path().resource_dir()?.join("sentence-analysis"),
            ));
            let warm = app.handle().clone();
            std::thread::spawn(move || {
                warm.state::<commands::enrichment::BundledDictionaryState>()
                    .get();
            });
            let paths = app.state::<app::state::AppPaths>();
            let db = app.state::<app::state::AppDb>();
            if db.writable() {
                app::startup::setup_writes(app.handle(), &paths, &db)?;
            }
            tracing::info!(
                app_data = %paths.app_data.display(),
                db = %db.path.display(),
                "IELTS EVO Tauri shell ready"
            );
            Ok(())
        });

    let app = builder
        .build(context)
        .expect("error while building IELTS EVO Tauri application");
    let mut daily_worker: Option<tauri::async_runtime::JoinHandle<()>> = None;
    app.run(move |app, event| {
        // Tauri runs setup at Ready, not at build. Starting earlier races
        // startup recovery, which can interrupt this process's own Dream.
        if matches!(event, tauri::RunEvent::Ready)
            && daily_worker.is_none()
            && app.state::<app::state::AppDb>().writable()
        {
            device_sync::start(app.clone());
            daily_worker = Some(app::daily_worker::start(app.clone()));
        }
        if matches!(event, tauri::RunEvent::Exit) {
            lan::shutdown(app);
            if let Some(worker) = daily_worker.take() {
                worker.abort();
            }
            let runtime = app.state::<cognitive_runtime::RuntimeManager>();
            if let Err(error) = tauri::async_runtime::block_on(runtime.shutdown_at_exit()) {
                tracing::warn!(%error, "failed to shut down Python cognitive runtime cleanly");
            }
        }
    });
}
