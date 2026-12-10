pub(crate) mod application_store;
pub(crate) mod audio_protocol;
pub(crate) mod backup_safety;
pub(crate) mod clock;
pub mod logging;
pub(crate) mod run_audit;
pub(crate) mod startup;
pub(crate) mod daily_worker;
pub mod fatal;
pub(crate) mod recovery;
pub mod state;

/// Set when history or imported data changed past days, so the daily worker
/// re-runs its idempotent closed-day catch-up on its next tick instead of
/// waiting for midnight or a relaunch.
static DAILY_RESCAN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn request_daily_rescan() {
    DAILY_RESCAN.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn take_daily_rescan() -> bool {
    DAILY_RESCAN.swap(false, std::sync::atomic::Ordering::Relaxed)
}
