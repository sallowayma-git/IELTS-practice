//! Pre-destructive and periodic snapshots.
//!
//! Before an operation that rewrites or erases user data, the caller takes a
//! whole-database snapshot with `VACUUM INTO` and aborts the operation if the
//! snapshot fails (fail closed): it answers "what was there just before that
//! happened". [`snapshot_daily`] adds the periodic net: one automatic snapshot
//! per local day, kept for the newest 7 days and then one per week for 4 weeks.
//! [`sync_mirror`] needs no connection: it copies the newest automatic snapshot
//! into `<mirror>/IELTS EVO Snapshots/<computer>/`, a user-chosen directory
//! (another disk, a synced folder). Only that subfolder is ever rotated; the
//! user's own files next to it are never touched.
//!
//! Files are `pre-<op>-<unix-ms>.db` in the app's `backups` directory. Only the
//! newest [`SNAPSHOT_KEEP`] of each other operation are kept, with future-dated copies
//! ranked after copies at or before the current time. User-made JSON
//! backups in the same directory are never touched (the pattern does not match
//! them). A database with chart files: restore the SQLite file together with its sibling
//! chart-files directory, or use the in-app restore flow.
//!
//! The snapshot is written to `<name>.db.tmp`, verified, flushed and then
//! renamed, so a `pre-*.db` file is always a complete database.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, Local, TimeZone};
use rusqlite::{Connection, OpenFlags};

use super::integrity::quick_check;
use crate::sqlite::{DbError, DbResult};

/// How many pre-destructive snapshots are kept.
pub const SNAPSHOT_KEEP: usize = 3;

/// Manual restore points must fit the same limit as backup import grants.
pub const MAX_BACKUP_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
#[error("Backup exceeds the {0} MiB Settings restore limit")]
struct RestoreLimit(u64);

pub fn restore_limit_error() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::FileTooLarge, RestoreLimit(MAX_BACKUP_BYTES / 1024 / 1024))
}

pub fn is_restore_limit(error: &DbError) -> bool {
    matches!(error, DbError::Io(io) if io.get_ref().is_some_and(|cause| cause.is::<RestoreLimit>()))
}

/// The automatic series, as it appears in file names.
pub const AUTO_SNAPSHOT: &str = "daily";
const AUTO_DAYS: usize = 7;
const AUTO_WEEKS: usize = 4;

const PREFIX: &str = "pre-";
const SUFFIX: &str = ".db";
const TMP_SUFFIX: &str = ".db.tmp";

/// Snapshot `conn`'s database into `dir` for the operation named `op`
/// (lowercase letters, digits and `-`). Returns the snapshot path.
///
/// Must be called outside a transaction (`VACUUM` cannot run inside one); the
/// snapshot is of committed state.
pub fn snapshot_before(conn: &Connection, dir: &Path, op: &str) -> DbResult<PathBuf> {
    snapshot_at(conn, dir, op, chrono::Utc::now().timestamp_millis())
}

/// [`snapshot_before`] with the stamp injected, so every stamp of one run comes
/// from one clock reading (and tests control time).
fn snapshot_at(conn: &Connection, dir: &Path, op: &str, stamp_ms: i64) -> DbResult<PathBuf> {
    if op.is_empty()
        || op.len() > 32
        || !op
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(DbError::Validation(format!("invalid snapshot name {op:?}")));
    }
    if !conn.is_autocommit() {
        return Err(DbError::Message(
            "a snapshot cannot be taken inside a transaction".into(),
        ));
    }
    fs::create_dir_all(dir)?;

    let name = format!("{PREFIX}{op}-{stamp_ms}");
    let target = dir.join(format!("{name}{SUFFIX}"));
    let temp = dir.join(format!("{name}{TMP_SUFFIX}"));
    if target.exists() || temp.exists() {
        return Err(DbError::Message(format!(
            "snapshot {name} already exists; refusing to overwrite it"
        )));
    }

    let result = write_snapshot(conn, &temp, &target, op);
    if result.is_err() {
        let _ = fs::remove_file(&temp);
        remove_sidecars(&temp);
    }
    result?;
    // The snapshot is on disk and verified; failing to tidy old ones must not
    // turn a successful safety copy into an error.
    if let Err(error) = rotate(dir, stamp_ms) {
        tracing::warn!(%error, "snapshot rotation failed; the new snapshot is kept");
    }
    Ok(target)
}

fn check_snapshot_size(op: &str, bytes: u64) -> DbResult<()> {
    if op == "manual" && bytes > MAX_BACKUP_BYTES {
        return Err(restore_limit_error().into());
    }
    Ok(())
}

fn write_snapshot(conn: &Connection, temp: &Path, target: &Path, op: &str) -> DbResult<()> {
    let temp_str = temp
        .to_str()
        .ok_or_else(|| DbError::Message("snapshot path is not valid UTF-8".into()))?;
    conn.execute("VACUUM INTO ?1", [temp_str])?;
    check_snapshot_size(op, fs::metadata(temp)?.len())?;
    if op == "manual" {
        redact_manual_copy(temp)?;
        check_snapshot_size(op, fs::metadata(temp)?.len())?;
    }
    verify(conn, temp)?;
    crate::charts::copy(conn, target.parent().ok_or_else(|| DbError::Validation("invalid backup folder".into()))?)?;
    // The data must be on disk before the name says it is a snapshot.
    fs::OpenOptions::new().write(true).open(temp)?.sync_all()?;
    remove_sidecars(temp);
    fs::rename(temp, target)?;
    Ok(())
}

/// Only user-created restore points are exports. Pre-operation and periodic
/// snapshots remain exact recovery images. Never open the live DB for writes.
fn redact_manual_copy(temp: &Path) -> DbResult<()> {
    let copy = Connection::open_with_flags(temp, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    if !copy.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='memory_items')",
        [], |row| row.get::<_, bool>(0),
    )? {
        return Ok(());
    }
    let tx = copy.unchecked_transaction()?;
    crate::memory::redaction::redact_existing(&tx)?;
    tx.commit()?;
    if copy.query_row("SELECT total_changes()>0", [], |row| row.get::<_, bool>(0))? {
        // Remove superseded index entries and free pages before publication.
        copy.execute_batch("INSERT INTO recall_fts(recall_fts) VALUES('rebuild'); VACUUM;")?;
    }
    Ok(())
}

/// The snapshot must be structurally sound and describe the same schema
/// version and attempt count as the database it was taken from.
fn verify(source: &Connection, snapshot: &Path) -> DbResult<()> {
    let probe = Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    if let Some(detail) = quick_check(&probe)? {
        return Err(DbError::Message(format!(
            "snapshot verification failed: {detail}"
        )));
    }
    let count = |conn: &Connection| -> DbResult<(i64, i64)> {
        Ok((
            conn.query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )?,
            conn.query_row("SELECT COUNT(*) FROM attempts", [], |row| row.get(0))
                .unwrap_or(0),
        ))
    };
    if count(source)? != count(&probe)? {
        return Err(DbError::Message(
            "snapshot verification failed: it does not match the database it was taken from".into(),
        ));
    }
    Ok(())
}

fn remove_sidecars(path: &Path) {
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        let _ = fs::remove_file(PathBuf::from(sidecar));
    }
}

/// `pre-<op>-<unix-ms>.db` -> (`op`, stamp). Releases up to 0.1.2 also kept
/// `weekly` copies of a daily file; they belong to the same series.
pub fn op_and_stamp_of(file_name: &str) -> Option<(String, i64)> {
    let stem = file_name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
    let (op, stamp) = stem.rsplit_once('-')?;
    let op = if op == "weekly" { AUTO_SNAPSHOT } else { op };
    Some((op.to_string(), stamp.parse().ok()?))
}

/// Every snapshot in `dir`, per operation, newest first. Files that do not
/// match the naming pattern are ignored.
fn scan(dir: &Path) -> DbResult<BTreeMap<String, Vec<(i64, PathBuf)>>> {
    let mut by_op: BTreeMap<String, Vec<(i64, PathBuf)>> = BTreeMap::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some((op, stamp)) = op_and_stamp_of(&name) {
            by_op.entry(op).or_default().push((stamp, entry.path()));
        }
    }
    for snapshots in by_op.values_mut() {
        snapshots.sort_by(|a, b| b.0.cmp(&a.0));
    }
    Ok(by_op)
}

/// The newest snapshot of `op` in `dir` as (unix-ms stamp, path); `None` when
/// there is none or the directory does not exist.
pub fn latest_snapshot(dir: &Path, op: &str) -> DbResult<Option<(i64, PathBuf)>> {
    if !dir.is_dir() {
        return Ok(None);
    }
    Ok(scan(dir)?.remove(op).and_then(|found| found.into_iter().next()))
}

/// Which of one series' snapshots to keep, given newest first. The automatic one
/// keeps a file per day for a week and per week for a month.
fn kept(op: &str, snapshots: &[(i64, PathBuf)]) -> Vec<bool> {
    let (mut days, mut weeks) = (BTreeSet::new(), BTreeSet::new());
    let keep = |(index, (stamp, _)): (usize, &(i64, PathBuf))| {
        if op != AUTO_SNAPSHOT {
            return index < SNAPSHOT_KEEP;
        }
        // An unreadable stamp has no day to stand for.
        let Some(day) = local_date_of(*stamp) else { return false };
        if days.len() < AUTO_DAYS || days.contains(&day) {
            return days.insert(day);
        }
        let week = (day.iso_week().year(), day.iso_week().week());
        weeks.len() < AUTO_WEEKS && weeks.insert(week)
    };
    snapshots.iter().enumerate().map(keep).collect()
}

/// Drop what [`kept`] does not keep of each series, preferring copies at or
/// before `now_ms`, and remove `.tmp` files left behind by a crash. Rotation is
/// per operation, so `clear-history` copies can never evict a `pre-migrate` copy.
/// Files that do not match the naming pattern are never touched.
fn rotate(dir: &Path, now_ms: i64) -> DbResult<()> {
    remove_stale_temp_files(dir)?;
    let mut first_error = None;
    for (op, mut snapshots) in scan(dir)? {
        // Preserve the newest-first order within each group.
        snapshots.sort_by_key(|(stamp, _)| *stamp > now_ms);
        let keep = kept(&op, &snapshots);
        for ((_, path), _) in snapshots.iter().zip(keep).filter(|(_, keep)| !keep) {
            if let Err(error) = fs::remove_file(path) {
                first_error.get_or_insert(DbError::Io(error));
            }
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// On-demand maintenance never rotates safety copies, migration backups,
/// manual exports or temporary files. Only redundant daily copies qualify.
pub fn tidy_daily_backups(dir: &Path) -> DbResult<()> {
    if !dir.try_exists()? || !dir.symlink_metadata()?.is_dir() {
        return Ok(());
    }
    let now = chrono::Utc::now().timestamp_millis();
    let mut daily = scan(dir)?.remove(AUTO_SNAPSHOT).unwrap_or_default();
    daily.retain(|(stamp, _)| *stamp <= now && local_date_of(*stamp).is_some());
    let keep = kept(AUTO_SNAPSHOT, &daily);
    if keep.contains(&false) {
        // Never trade an older working recovery point for a damaged latest one.
        let latest = &daily[0].1;
        if !latest.symlink_metadata()?.is_file() {
            return Err(DbError::Message("invalid daily backup".into()));
        }
        let newest = Connection::open_with_flags(latest, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        newest.query_row("SELECT version FROM schema_migrations LIMIT 1", [], |_| Ok(()))?;
        newest.query_row("SELECT count(*) FROM attempts", [], |_| Ok(()))?;
        if quick_check(&newest)?.is_some() {
            return Err(DbError::Message("daily backup verification failed".into()));
        }
        crate::charts::verify_files(&newest)?;
        for ((_, path), retain) in daily.iter().zip(keep) {
            if !retain && path.symlink_metadata()?.is_file() {
                fs::remove_file(path)?;
            }
        }
    }
    crate::charts::collect(dir)
}

/// Collect only expired unreferenced files in the live chart store.
/// Leave the live manifest to the existing post-snapshot maintenance pass.
pub fn tidy_chart_files(conn: &Connection) -> DbResult<()> {
    let root = conn.path().and_then(|p| Path::new(p).parent())
        .ok_or_else(|| DbError::Message("missing database directory".into()))?;
    crate::charts::collect(root)
}

fn remove_stale_temp_files(dir: &Path) -> DbResult<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(PREFIX) && name.ends_with(TMP_SUFFIX) {
            let _ = fs::remove_file(entry.path());
        }
    }
    Ok(())
}

fn local_date_of(stamp_ms: i64) -> Option<chrono::NaiveDate> {
    Local
        .timestamp_millis_opt(stamp_ms)
        .single()
        .map(|time| time.date_naive())
}

/// The newest automatic snapshot that is not stamped in the future. A stamp from
/// a clock that was once wrong must not suppress today's snapshot.
fn latest_not_after(dir: &Path, now_ms: i64) -> DbResult<Option<(i64, PathBuf)>> {
    if !dir.is_dir() {
        return Ok(None);
    }
    let found = scan(dir)?.remove(AUTO_SNAPSHOT).unwrap_or_default();
    Ok(found.into_iter().find(|(stamp, _)| *stamp <= now_ms))
}

/// Take today's `daily` snapshot unless one already exists for `now`'s local
/// date (`Ok(None)`). This is the only part that needs the connection; the
/// mirror is [`sync_mirror`].
///
/// The caller must not run this against a database known to be damaged:
/// rotation would evict good snapshots.
pub fn snapshot_daily(
    conn: &Connection,
    dir: &Path,
    now: DateTime<Local>,
) -> DbResult<Option<PathBuf>> {
    let now_ms = now.timestamp_millis();
    if let Some((stamp, _)) = latest_not_after(dir, now_ms)? {
        if local_date_of(stamp) == Some(now.date_naive()) {
            return Ok(None);
        }
    }
    let saved = snapshot_at(conn, dir, AUTO_SNAPSHOT, now_ms)?;
    if crate::charts::has_manifest(conn)? {
        let result = crate::charts::prune_manifest(conn).and_then(|()| {
            if let Some(root) = conn.path().and_then(|p| Path::new(p).parent()) {
                crate::charts::collect(root)?;
            }
            crate::charts::collect(dir)
        });
        if let Err(error) = result {
            tracing::warn!(%error, "chart maintenance deferred");
        }
    }
    Ok(Some(saved))
}

const MIRROR_FOLDER: &str = "IELTS EVO Snapshots";

/// This computer's name for the mirror subfolder: `COMPUTERNAME` or `HOSTNAME`,
/// reduced to `[A-Za-z0-9._-]`, so two PCs sharing one mirror never rotate each
/// other's files.
fn computer_name() -> String {
    let raw = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();
    sanitize_computer_name(&raw)
}

fn sanitize_computer_name(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .take(64)
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' })
        .collect();
    if clean.chars().all(|c| c == '.') {
        "this-pc".to_string()
    } else {
        clean
    }
}

/// `<root>/IELTS EVO Snapshots/<this computer>`: the only place this install
/// writes to or deletes from inside the user's mirror folder.
pub fn mirror_subdir(root: &Path) -> PathBuf {
    mirror_subdir_for(root, &computer_name())
}

fn mirror_subdir_for(root: &Path, computer: &str) -> PathBuf {
    root.join(MIRROR_FOLDER).join(computer)
}

/// Copy the newest automatic snapshot into this computer's mirror subfolder when
/// absent there (so a mirror configured late, or reconnected after days, catches
/// up), then rotate the subfolder. `root` itself must already exist.
pub fn sync_mirror(dir: &Path, root: &Path, now: DateTime<Local>) -> DbResult<()> {
    sync_mirror_as(dir, root, now, &computer_name())
}

fn sync_mirror_as(dir: &Path, root: &Path, now: DateTime<Local>, computer: &str) -> DbResult<()> {
    if !root.is_dir() {
        return Err(DbError::Message(format!(
            "mirror folder {} is not available",
            root.display()
        )));
    }
    let sub = mirror_subdir_for(root, computer);
    fs::create_dir_all(&sub)?;
    if let Some((_, file)) = latest_snapshot(dir, AUTO_SNAPSHOT)? {
        copy_if_absent(&file, &sub)?;
    }
    rotate(&sub, now.timestamp_millis())?;
    crate::charts::collect(&sub)
}

fn copy_if_absent(file: &Path, into: &Path) -> DbResult<()> {
    let name = file
        .file_name()
        .ok_or_else(|| DbError::Message("snapshot has no file name".into()))?;
    let target = into.join(name);
    let source = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    crate::charts::copy(&source, into)?;
    drop(source);
    if !target.exists() {
        copy_atomic(file, &target)?;
    }
    Ok(())
}

/// Copy `source` to `target` through a `.tmp` sibling, flushed before the
/// rename, so `target` is either absent or complete.
fn copy_atomic(source: &Path, target: &Path) -> DbResult<PathBuf> {
    let temp = target.with_extension("db.tmp");
    let copied = fs::copy(source, &temp)
        .and_then(|_| fs::OpenOptions::new().write(true).open(&temp)?.sync_all())
        .and_then(|_| fs::rename(&temp, target));
    if let Err(error) = copied {
        let _ = fs::remove_file(&temp);
        return Err(error.into());
    }
    Ok(target.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_manual_snapshots_must_fit_the_restore_limit() {
        assert!(check_snapshot_size("manual", MAX_BACKUP_BYTES - 1).is_ok());
        assert!(check_snapshot_size("manual", MAX_BACKUP_BYTES).is_ok());
        assert!(is_restore_limit(&check_snapshot_size("manual", MAX_BACKUP_BYTES + 1).unwrap_err()));
        assert!(check_snapshot_size("daily", MAX_BACKUP_BYTES + 1).is_ok());
        assert!(check_snapshot_size("migrate", MAX_BACKUP_BYTES + 1).is_ok());
    }

    #[test]
    fn snapshot_names_split_into_operation_and_stamp() {
        assert_eq!(
            op_and_stamp_of("pre-clear-history-1760000000123.db"),
            Some(("clear-history".to_string(), 1760000000123))
        );
        assert_eq!(op_and_stamp_of("pre-migrate.db"), None);
    }

    #[test]
    fn only_snapshot_names_have_a_stamp() {
        let stamp = |name: &str| op_and_stamp_of(name).map(|(_, stamp)| stamp);
        assert_eq!(stamp("pre-restore-1760000000123.db"), Some(1760000000123));
        assert_eq!(stamp("pre-clear-history-5.db"), Some(5));
        for other in [
            "ielts-evo-backup-20261005-101010.json",
            "pre-restore-1760000000123.db.tmp",
            "pre-restore.db",
            "restore-1.db",
        ] {
            assert_eq!(stamp(other), None, "{other}");
        }
    }

    fn seeded_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_migrations(version INTEGER);
             INSERT INTO schema_migrations VALUES (1);
             CREATE TABLE attempts(id INTEGER);",
        )
        .unwrap();
        conn
    }

    fn touch(dir: &Path, op: &str, days_ago: i64) -> PathBuf {
        let stamp = chrono::Utc::now().timestamp_millis() - days_ago * 86_400_000;
        let path = dir.join(format!("pre-{op}-{stamp}.db"));
        fs::write(&path, b"old").unwrap();
        path
    }

    fn count(dir: &Path, op: &str) -> usize {
        scan(dir).unwrap().remove(op).map_or(0, |found| found.len())
    }

    fn touch_at(dir: &Path, op: &str, stamp: i64) -> PathBuf {
        let path = dir.join(format!("pre-{op}-{stamp}.db"));
        fs::write(&path, b"old").unwrap();
        path
    }

    fn mirror_sub(root: &Path, computer: &str) -> PathBuf {
        mirror_subdir_for(root, computer)
    }

    #[test]
    fn a_second_daily_snapshot_on_the_same_day_is_a_no_op() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded_conn();
        let first = snapshot_daily(&conn, dir.path(), Local::now()).unwrap();
        assert!(first.is_some());
        assert!(snapshot_daily(&conn, dir.path(), Local::now()).unwrap().is_none());
        assert_eq!(count(dir.path(), "daily"), 1);
    }

    #[test]
    fn a_week_of_days_then_a_month_of_weeks_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 13, 12, 0, 0).unwrap();
        let conn = seeded_conn();
        for days_ago in (0..60).rev() {
            let day = now - chrono::Duration::days(days_ago);
            snapshot_daily(&conn, dir.path(), day).unwrap().unwrap();
        }
        let days: Vec<_> = scan(dir.path()).unwrap()[AUTO_SNAPSHOT]
            .iter()
            .map(|(stamp, _)| local_date_of(*stamp).unwrap().format("%m-%d").to_string())
            .collect();
        assert_eq!(
            days,
            ["12-13", "12-12", "12-11", "12-10", "12-09", "12-08", "12-07", "12-06", "11-29", "11-22", "11-15"]
        );
    }

    #[test]
    fn weekly_copies_of_older_releases_join_the_same_series() {
        let dir = tempfile::tempdir().unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 13, 12, 0, 0).unwrap();
        let stamp = |days: i64| (now - chrono::Duration::days(days)).timestamp_millis();
        touch_at(dir.path(), "weekly", stamp(0));
        touch_at(dir.path(), "daily", stamp(0) - 5);
        touch_at(dir.path(), "weekly", stamp(40));
        assert!(snapshot_daily(&seeded_conn(), dir.path(), now).unwrap().is_none());
        rotate(dir.path(), stamp(0)).unwrap();
        assert_eq!(count(dir.path(), AUTO_SNAPSHOT), 2, "one per day, and the old week stays");
    }

    #[test]
    fn a_future_stamp_does_not_suppress_the_daily() {
        let dir = tempfile::tempdir().unwrap();
        let now = Local::now();
        touch_at(dir.path(), "daily", now.timestamp_millis() + 30 * 86_400_000);
        let made = snapshot_daily(&seeded_conn(), dir.path(), now).unwrap().unwrap();
        assert_eq!(count(dir.path(), "daily"), 2);
        assert!(made.is_file());
    }

    #[test]
    fn rotation_keeps_the_pre_restore_snapshot_after_clock_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded_conn();
        let now_ms = 1_760_000_000_000;
        let oldest_future = touch_at(dir.path(), "restore", now_ms + 1);
        for offset in 2..=SNAPSHOT_KEEP as i64 {
            touch_at(dir.path(), "restore", now_ms + offset);
        }

        let snapshot = snapshot_at(&conn, dir.path(), "restore", now_ms).unwrap();

        assert!(snapshot.is_file());
        assert!(!oldest_future.exists());
        assert_eq!(count(dir.path(), "restore"), SNAPSHOT_KEEP);
    }

    #[test]
    fn the_mirror_gets_the_new_file_in_its_own_subfolder() {
        let dir = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let sub = mirror_sub(root.path(), "pc-a");
        fs::create_dir_all(&sub).unwrap();
        let conn = seeded_conn();
        let daily = snapshot_daily(&conn, dir.path(), Local::now()).unwrap().unwrap();
        sync_mirror_as(dir.path(), root.path(), Local::now(), "pc-a").unwrap();
        assert!(sub.join(daily.file_name().unwrap()).is_file());
        assert_eq!(count(&sub, AUTO_SNAPSHOT), 1);
    }

    #[test]
    fn a_mirror_configured_after_todays_daily_catches_up_on_the_next_sync() {
        let dir = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let conn = seeded_conn();
        snapshot_daily(&conn, dir.path(), Local::now()).unwrap().unwrap();
        assert!(snapshot_daily(&conn, dir.path(), Local::now()).unwrap().is_none());

        sync_mirror_as(dir.path(), root.path(), Local::now(), "pc").unwrap();
        let sub = mirror_sub(root.path(), "pc");
        assert_eq!(count(&sub, AUTO_SNAPSHOT), 1);
    }

    #[test]
    fn mirror_rotation_never_touches_foreign_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let other_pc = mirror_sub(root.path(), "other-pc");
        fs::create_dir_all(&other_pc).unwrap();
        for age in 1..=9 {
            touch(&other_pc, "daily", age);
            touch(root.path(), "daily", age);
        }
        fs::write(root.path().join("pre-daily-1.db.tmp"), b"keep").unwrap();
        fs::write(root.path().join("notes.txt"), b"keep").unwrap();
        let conn = seeded_conn();
        snapshot_daily(&conn, dir.path(), Local::now()).unwrap().unwrap();
        sync_mirror_as(dir.path(), root.path(), Local::now(), "this-pc").unwrap();
        assert_eq!(count(&other_pc, "daily"), 9);
        assert_eq!(count(root.path(), "daily"), 9);
        assert!(root.path().join("pre-daily-1.db.tmp").is_file());
        assert!(root.path().join("notes.txt").is_file());
    }

    #[test]
    fn a_missing_mirror_is_an_error_and_never_creates_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("no-such-mirror");
        let conn = seeded_conn();
        let daily = snapshot_daily(&conn, dir.path(), Local::now()).unwrap();
        assert!(daily.unwrap().is_file());
        assert!(sync_mirror_as(dir.path(), &missing, Local::now(), "pc").is_err());
        assert!(!missing.exists());
    }

    #[test]
    fn computer_names_are_reduced_to_safe_characters() {
        assert_eq!(sanitize_computer_name("MY PC/<1>"), "MY_PC__1_");
        assert_eq!(sanitize_computer_name(""), "this-pc");
        assert_eq!(sanitize_computer_name(".."), "this-pc");
    }

    #[test]
    fn rotation_never_touches_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let others = ["ielts-evo-backup-20261005-101010.json", "notes.txt", "pre-daily.db", "restore-1.db"];
        for name in others {
            fs::write(dir.path().join(name), b"keep").unwrap();
        }
        for age in 1..=5 {
            touch(dir.path(), "restore", age);
        }
        rotate(dir.path(), chrono::Utc::now().timestamp_millis()).unwrap();
        assert_eq!(count(dir.path(), "restore"), SNAPSHOT_KEEP);
        for name in others {
            assert!(dir.path().join(name).is_file(), "{name}");
        }
    }
}
