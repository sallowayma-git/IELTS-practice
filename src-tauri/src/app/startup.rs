//! Everything the app writes to the database while starting up. A damaged
//! database is opened read-only (see `AppDb::writable`); none of this runs for
//! it, so the app still starts and can show the recovery steps.

use tauri::Manager;

use super::state::{AppDb, AppPaths};
use crate::commands;

/// Before the Tauri builder: recover agent threads. Daily leases and catch-up
/// are recovered together on the worker's first tick after Ready.
pub(crate) fn pre_setup_writes(db: &AppDb) {
    // M12-02: mark threads whose latest checkpoint is non-terminal as
    // interrupted. Write tools are never auto-replayed; the user must retry.
    if let Err(err) = db.with_conn(ielts_db::restart_recovery) {
        tracing::warn!(error = %err, "agent thread startup recovery failed");
    }
}

/// In `setup`: content seeding and recovery of interrupted work.
pub(crate) fn setup_writes(
    app: &tauri::AppHandle,
    paths: &AppPaths,
    db: &AppDb,
) -> Result<(), Box<dyn std::error::Error>> {
    // Bundled packs, or a newer signed content pack installed by OTA.
    commands::ota::seed_content_at_startup(app, paths, db)?;
    seed_listening_pack(&app.path().resource_dir()?.join("listening"), db);
    restore_authored_files(paths, db);
    recover_interrupted_work(db);
    heal_recall_index_in_background(app);
    Ok(())
}

/// A database restored from another machine brings the learner's papers without
/// their payload files. A failure leaves the rest of the app usable.
pub(crate) fn restore_authored_files(paths: &AppPaths, db: &AppDb) {
    match db.with_conn(|conn| ielts_db::authoring::rewrite_files(conn, &paths.authored)) {
        Ok(0) => {}
        Ok(count) => tracing::info!(count, "restored authored paper files"),
        Err(err) => tracing::error!(error = %err, "failed to restore authored paper files"),
    }
}

/// The listening pack is optional: a build without it stays usable, and a bad
/// pack is logged instead of aborting startup.
fn seed_listening_pack(pack: &std::path::Path, db: &AppDb) {
    if !pack.join("manifest.json").is_file() {
        tracing::info!(path = %pack.display(), "listening resource pack absent; skipping seed");
        return;
    }
    match db.with_conn(|conn| ielts_db::seed_builtin_listening_pack(conn, pack)) {
        Ok(assets) => tracing::info!(assets, "validated and indexed bundled listening resources"),
        Err(err) => tracing::error!(error = %err, "failed to seed bundled listening resources"),
    }
}

/// The recall index is a projection; a count mismatch with its sources means a
/// write escaped the triggers, and the projection is simply rebuilt. The check
/// scans the recall view, so it runs off the setup thread; it takes the same
/// connection lock as every other writer, one short call at a time.
fn heal_recall_index_in_background(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let db = app.state::<AppDb>();
        match db.with_conn(ielts_db::recall::ensure_recall_index_consistent) {
            Ok(rebuilt) => tracing::info!(rebuilt, elapsed_ms = started.elapsed().as_millis() as u64, "checked the recall index"),
            Err(err) => tracing::error!(error = %err, "failed to check the recall index"),
        }
    });
}

fn recover_interrupted_work(db: &AppDb) {
    match db.with_conn(ielts_db::coach::companion::recover_interrupted) {
        Ok(count) if count > 0 => tracing::warn!(count, "marked interrupted Companion turns"),
        Ok(_) => {}
        Err(error) => tracing::error!(%error, "failed to recover Companion turns"),
    }
    match db.with_conn(|conn| ielts_db::recover_interrupted_sessions(conn)) {
        Ok(n) if n > 0 => tracing::warn!(count = n, "marked interrupted evaluation sessions"),
        Ok(_) => {}
        Err(err) => tracing::error!(error = %err, "failed to recover evaluation sessions"),
    }
    match db.with_conn(ielts_db::recover_interrupted_dream_runs) {
        Ok(n) if n > 0 => tracing::warn!(count = n, "marked interrupted dream runs"),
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
}
