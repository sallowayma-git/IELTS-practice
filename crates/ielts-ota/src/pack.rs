//! Content packs on disk.
//!
//! ```text
//! <root>/<id>/<version>/...        an extracted pack (immutable once named)
//! <root>/<id>/<version>-repair-<n>/...    another copy of the same version
//! <root>/<id>/<version>/ota-pack.json
//! <root>/<id>/active.json          which version the app should load
//! <root>/<id>/.staging-*           extraction in progress (deleted on prune)
//! ```
//!
//! Every pack directory, bundled or downloaded, carries `ota-pack.json`
//! (`{"id","version","minAppVersion"}`), so choosing between the bundled
//! pack and a downloaded one is one version comparison.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use semver::Version;
use serde::{Deserialize, Serialize};

use crate::manifest::{is_safe_name, parse_version};
use crate::OtaError;

pub const MARKER_FILE: &str = "ota-pack.json";
pub const WRITING_CATALOG_FILE: &str = "bc-task2-2024-12_2025-01.catalog.json";
const ACTIVE_FILE: &str = "active.json";
const MAX_ENTRIES: usize = 20_000;
const MAX_EXTRACTED_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackMarker {
    pub id: String,
    pub version: u64,
    #[serde(default)]
    pub min_app_version: Option<String>,
}

pub fn read_marker(dir: &Path) -> Option<PackMarker> {
    let raw = fs::read(dir.join(MARKER_FILE)).ok()?;
    serde_json::from_slice(&raw).ok()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActiveRecord {
    version: u64,
    sha256: String,
    // Old markers always point at the plain numeric directory. Never take a
    // path from the marker, even when selecting a replacement of that version.
    #[serde(default)]
    copy: u32,
}

fn installation_name(version: u64, copy: u32) -> String {
    match copy {
        0 => version.to_string(),
        n => format!("{version}-repair-{n}"),
    }
}

fn installation_id(name: &str) -> Option<(u64, u32)> {
    let (version, copy) = name.split_once("-repair-").unwrap_or((name, "0"));
    let version = version.parse().ok()?;
    let copy = copy.parse().ok()?;
    (installation_name(version, copy) == name).then_some((version, copy))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PackOrigin {
    Bundled,
    Downloaded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPack {
    pub dir: PathBuf,
    pub version: u64,
    pub origin: PackOrigin,
}

#[derive(Debug, Clone)]
pub struct ContentStore {
    root: PathBuf,
}

/// The temporary directory owns all extracted files until the caller commits.
/// Dropping an interrupted batch cannot change any active directory or marker.
pub struct StagedPack {
    staging: tempfile::TempDir,
    slot: PathBuf,
    version: u64,
}

impl StagedPack {
    pub fn publish(self) -> Result<PathBuf, OtaError> {
        for copy in 0..=u32::MAX {
            let target = self.slot.join(installation_name(self.version, copy));
            if target.try_exists()? {
                continue;
            }
            fs::rename(self.staging.path(), &target)?;
            let _ = self.staging.keep();
            return Ok(target);
        }
        Err(OtaError::Pack("no free pack directory".into()))
    }
}

impl ContentStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn slot(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    pub fn version_dir(&self, id: &str, version: u64) -> PathBuf {
        self.slot(id).join(version.to_string())
    }

    fn active_record(&self, id: &str) -> io::Result<Option<ActiveRecord>> {
        match fs::read(self.slot(id).join(ACTIVE_FILE)) {
            Ok(raw) => Ok(serde_json::from_slice(&raw).ok()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The downloaded pack the app should load, if any and still valid.
    fn active(&self, id: &str, app: &Version) -> Option<ResolvedPack> {
        let record = self.active_record(id).ok()??;
        let dir = self.slot(id).join(installation_name(record.version, record.copy));
        let marker = read_marker(&dir)?;
        let compatible = marker
            .min_app_version
            .as_deref()
            .is_none_or(|floor| parse_version(floor).is_ok_and(|floor| *app >= floor));
        (marker.id == id && marker.version == record.version && compatible).then_some(
            ResolvedPack {
                dir,
                version: record.version,
                origin: PackOrigin::Downloaded,
            },
        )
    }

    /// Version named by `active.json`, whether or not it currently wins.
    pub fn active_version(&self, id: &str) -> Option<u64> {
        self.active_record(id).ok()?.map(|record| record.version)
    }

    /// Bundled pack unless a newer, compatible download is active. A newer
    /// app that bundles newer content wins over an older download.
    pub fn resolve(&self, id: &str, bundled_dir: &Path, app: &Version) -> ResolvedPack {
        let bundled = ResolvedPack {
            dir: bundled_dir.to_path_buf(),
            version: read_marker(bundled_dir).map_or(0, |marker| marker.version),
            origin: PackOrigin::Bundled,
        };
        match self.active(id, app) {
            Some(downloaded) if downloaded.version > bundled.version => downloaded,
            _ => bundled,
        }
    }

    /// Publish into an unused directory. A previous copy can still back
    /// download-only exams after a fallback, even with no active marker.
    pub fn install(&self, id: &str, version: u64, archive: &[u8]) -> Result<PathBuf, OtaError> {
        self.stage(id, version, archive, || false)?.publish()
    }

    pub fn stage(
        &self,
        id: &str,
        version: u64,
        archive: &[u8],
        cancelled: impl Fn() -> bool,
    ) -> Result<StagedPack, OtaError> {
        if !is_safe_name(id) {
            return Err(OtaError::Pack(format!("invalid pack id {id:?}")));
        }
        let slot = self.slot(id);
        fs::create_dir_all(&slot)?;
        let staging = tempfile::Builder::new().prefix(".staging-").tempdir_in(&slot)?;
        extract(archive, staging.path(), cancelled)?;
        let marker = read_marker(staging.path())
            .ok_or_else(|| OtaError::Pack(format!("pack has no valid {MARKER_FILE}")))?;
        if marker.id != id || marker.version != version {
            return Err(OtaError::Pack(format!(
                "pack marker says {}@{}, manifest says {id}@{version}",
                marker.id, marker.version
            )));
        }
        Ok(StagedPack { staging, slot, version })
    }

    /// Activate a legacy, plain numeric directory.
    pub fn activate(&self, id: &str, version: u64, sha256: &str) -> Result<(), OtaError> {
        self.write_active(id, version, sha256, 0)
    }

    fn write_active(&self, id: &str, version: u64, sha256: &str, copy: u32) -> Result<(), OtaError> {
        let slot = self.slot(id);
        let record = ActiveRecord {
            version,
            sha256: sha256.into(),
            copy,
        };
        let tmp = slot.join(format!("{ACTIVE_FILE}.tmp"));
        fs::write(
            &tmp,
            serde_json::to_vec_pretty(&record).map_err(io::Error::other)?,
        )?;
        fs::rename(&tmp, slot.join(ACTIVE_FILE))?;
        Ok(())
    }

    /// Make the marker durable before changing the database. If the importer
    /// fails, its own transaction rolls back and we restore the old marker.
    /// Callers must retain the candidate directory on error in case restoring
    /// the marker also fails.
    pub fn activate_and_apply<T>(
        &self,
        id: &str,
        version: u64,
        sha256: &str,
        dir: &Path,
        apply: impl FnOnce() -> Result<T, OtaError>,
    ) -> Result<T, OtaError> {
        let (_, copy) = dir.file_name()
            .and_then(|part| part.to_str())
            .and_then(installation_id)
            .filter(|(v, _)| *v == version && dir.parent() == Some(self.slot(id).as_path()))
            .ok_or_else(|| OtaError::Pack("invalid activation directory".into()))?;
        let active = self.slot(id).join(ACTIVE_FILE);
        let previous = match fs::read(&active) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        self.write_active(id, version, sha256, copy)?;
        match apply() {
            Ok(value) => Ok(value),
            Err(error) => {
                let restored = match previous {
                    Some(bytes) => {
                        let tmp = self.slot(id).join(format!("{ACTIVE_FILE}.tmp"));
                        fs::write(&tmp, bytes).and_then(|()| fs::rename(tmp, &active))
                    }
                    None => fs::remove_file(&active),
                };
                restored.map_err(|restore| OtaError::Pack(format!(
                    "{error}; failed to restore the previous activation: {restore}"
                )))?;
                Err(error)
            }
        }
    }

    /// Keep each directory still referenced by the database, even after its
    /// active marker was removed or a newer bundle became the default.
    pub fn prune_unreferenced(
        &self,
        id: &str,
        content_refs: &[PathBuf],
    ) -> Result<usize, OtaError> {
        let slot = self.slot(id);
        let mut retained = HashSet::new();
        if let Some(record) = self.active_record(id)? {
            retained.insert(slot.join(installation_name(record.version, record.copy)));
        }
        for path in content_refs {
            if let Some(Component::Normal(name)) = path.strip_prefix(&slot).ok()
                .and_then(|relative| relative.components().next())
            {
                retained.insert(slot.join(name));
            }
        }
        let Ok(entries) = fs::read_dir(&slot) else {
            return Ok(0);
        };
        let mut removed = 0;
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let managed = name.to_str().is_some_and(|name| {
                name.starts_with(".staging-") || installation_id(name).is_some()
            });
            if managed && !retained.contains(&entry.path()) && entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Forget the active download (the app falls back to the bundled pack).
    pub fn deactivate(&self, id: &str) -> Result<(), OtaError> {
        match fs::remove_file(self.slot(id).join(ACTIVE_FILE)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

struct CancellableReader<R, F>(R, F);

impl<R: Read, F: Fn() -> bool> Read for CancellableReader<R, F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if (self.1)() {
            return Err(io::Error::other("pack extraction cancelled"));
        }
        self.0.read(buffer)
    }
}

/// Extract regular files and directories only; every path must stay inside
/// `dest` (no absolute paths, `..`, links or devices).
fn extract(archive: &[u8], dest: &Path, cancelled: impl Fn() -> bool) -> Result<(), OtaError> {
    fs::create_dir_all(dest)?;
    let mut tar = tar::Archive::new(CancellableReader(GzDecoder::new(archive), cancelled));
    let mut budget = MAX_EXTRACTED_BYTES;
    for (index, entry) in tar.entries()?.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(OtaError::Pack("pack has too many entries".into()));
        }
        let mut entry = entry?;
        let relative = safe_relative(&entry.path()?)?;
        let target = dest.join(&relative);
        match entry.header().entry_type() {
            tar::EntryType::Directory => fs::create_dir_all(&target)?,
            tar::EntryType::Regular => {
                if entry.size() > budget {
                    return Err(OtaError::Pack("pack expands beyond the size limit".into()));
                }
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut file = fs::File::create(&target)?;
                let copied = io::copy(&mut (&mut entry).take(budget + 1), &mut file)?;
                if copied != entry.size() {
                    return Err(OtaError::Pack("incomplete pack entry".into()));
                }
                budget = budget
                    .checked_sub(copied)
                    .ok_or_else(|| OtaError::Pack("pack expands beyond the size limit".into()))?;
            }
            other => return Err(OtaError::Pack(format!("unsupported entry type {other:?}"))),
        }
    }
    Ok(())
}

fn safe_relative(path: &Path) -> Result<PathBuf, OtaError> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) if !part.to_string_lossy().contains('\\') => out.push(part),
            Component::CurDir => {}
            _ => {
                return Err(OtaError::Pack(format!(
                    "unsafe path in pack: {}",
                    path.display()
                )))
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(OtaError::Pack("empty path in pack".into()));
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};

    pub(crate) fn tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (path, body) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            header.set_entry_type(tar::EntryType::Regular);
            // set_path refuses `..`; write the raw name so the extractor's
            // own checks are what the traversal tests exercise.
            let name = &mut header.as_old_mut().name;
            name[..path.len()].copy_from_slice(path.as_bytes());
            header.set_cksum();
            builder.append(&header, *body).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    fn marker(id: &str, version: u64, min_app: Option<&str>) -> Vec<u8> {
        serde_json::to_vec(&PackMarker {
            id: id.into(),
            version,
            min_app_version: min_app.map(Into::into),
        })
        .unwrap()
    }

    fn v(value: &str) -> Version {
        Version::parse(value).unwrap()
    }

    fn bundled(root: &Path, version: u64) -> PathBuf {
        let dir = root.join("bundled");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(MARKER_FILE), marker("reading", version, None)).unwrap();
        dir
    }

    #[test]
    fn install_activate_resolve_and_prune() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path().join("ota"));
        let bundled_dir = bundled(temp.path(), 10);
        assert_eq!(
            store.resolve("reading", &bundled_dir, &v("0.1.0")).origin,
            PackOrigin::Bundled
        );

        let archive = tar_gz(&[
            (MARKER_FILE, &marker("reading", 11, None)),
            ("payloads/a.json", b"{}"),
        ]);
        let dir = store.install("reading", 11, &archive).unwrap();
        assert!(dir.join("payloads/a.json").is_file());
        // Installed but not active yet.
        assert_eq!(
            store.resolve("reading", &bundled_dir, &v("0.1.0")).version,
            10
        );

        store.activate("reading", 11, "abc").unwrap();
        let resolved = store.resolve("reading", &bundled_dir, &v("0.1.0"));
        assert_eq!(
            (resolved.version, resolved.origin),
            (11, PackOrigin::Downloaded)
        );

        // A newer app bundling newer content wins over the old download.
        let newer_bundle = bundled(&temp.path().join("new"), 12);
        assert_eq!(
            store.resolve("reading", &newer_bundle, &v("0.1.0")).origin,
            PackOrigin::Bundled
        );

        fs::create_dir_all(temp.path().join("ota/reading/9")).unwrap();
        fs::create_dir_all(temp.path().join("ota/reading/.staging-12-1")).unwrap();
        assert_eq!(store.prune_unreferenced("reading", &[]).unwrap(), 2);
        assert!(dir.is_dir());

        store.deactivate("reading").unwrap();
        assert_eq!(
            store.resolve("reading", &bundled_dir, &v("0.1.0")).origin,
            PackOrigin::Bundled
        );
    }

    #[test]
    fn activation_failure_never_runs_the_importer() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path());
        fs::create_dir_all(temp.path().join("reading/active.json.tmp")).unwrap();
        let ran = std::cell::Cell::new(false);
        let next = store.version_dir("reading", 2);
        assert!(store.activate_and_apply("reading", 2, "hash", &next, || {
            ran.set(true);
            Ok(())
        }).is_err());
        assert!(!ran.get());
        assert_eq!(store.active_version("reading"), None);
    }

    #[test]
    fn importer_failure_restores_the_previous_marker() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path());
        fs::create_dir_all(temp.path().join("reading")).unwrap();
        store.activate("reading", 1, "old").unwrap();
        let before = fs::read(temp.path().join("reading/active.json")).unwrap();
        let next = store.version_dir("reading", 2);
        let result: Result<(), OtaError> = store.activate_and_apply("reading", 2, "new", &next, || {
            Err(OtaError::Pack("import rejected".into()))
        });
        assert!(result.is_err());
        assert_eq!(store.active_version("reading"), Some(1));
        assert_eq!(fs::read(temp.path().join("reading/active.json")).unwrap(), before);
    }

    #[test]
    fn failed_first_import_removes_its_activation_marker() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path());
        fs::create_dir_all(temp.path().join("reading")).unwrap();
        let next = store.version_dir("reading", 2);
        let result: Result<(), OtaError> = store.activate_and_apply("reading", 2, "new", &next, || {
            Err(OtaError::Pack("import rejected".into()))
        });
        assert!(result.is_err());
        assert_eq!(store.active_version("reading"), None);
    }

    #[test]
    fn pruning_retains_inactive_versions_with_live_file_references() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path());
        for version in [1, 2, 3] {
            fs::create_dir_all(temp.path().join(format!("reading/{version}"))).unwrap();
        }
        let refs = vec![temp.path().join("reading/2/new-exam.json")];
        store.activate("reading", 3, "active").unwrap();
        assert_eq!(store.prune_unreferenced("reading", &refs).unwrap(), 1);
        assert!(temp.path().join("reading/2").is_dir());
        assert!(temp.path().join("reading/3").is_dir());
        assert!(!temp.path().join("reading/1").exists());
    }

    #[test]
    fn repair_keeps_legacy_and_replacement_paths_distinct_even_on_restart() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path());
        let bundle = bundled(temp.path(), 1);
        let archive = tar_gz(&[
            (MARKER_FILE, &marker("reading", 2, None)),
            ("b.json", b"good"),
        ]);
        let old = store.install("reading", 2, &archive).unwrap();
        let active = temp.path().join("reading/active.json");
        fs::write(&active, br#"{"version":2,"sha256":"old"}"#).unwrap();
        assert_eq!(store.resolve("reading", &bundle, &v("1.0.0")).dir, old);
        fs::write(old.join("b.json"), b"original").unwrap();
        store.deactivate("reading").unwrap();
        let refs = [old.join("b.json")];
        // Interruption before marker replacement leaves the old reference live.
        let abandoned = store.install("reading", 2, &archive).unwrap();
        assert_ne!(old, abandoned);
        assert_eq!(store.prune_unreferenced("reading", &refs).unwrap(), 1);
        assert!(!abandoned.exists());
        let repair = store.install("reading", 2, &archive).unwrap();
        store.activate_and_apply("reading", 2, "verified", &repair, || Ok(())).unwrap();
        let restarted = ContentStore::new(temp.path());
        assert_eq!(restarted.resolve("reading", &bundle, &v("1.0.0")).dir, repair);
        assert_eq!(restarted.prune_unreferenced("reading", &refs).unwrap(), 0);
        assert_eq!(fs::read(&refs[0]).unwrap(), b"original");
        assert_eq!(fs::read(repair.join("b.json")).unwrap(), b"good");
        // A failed second repair restores the exact copy, not just its version.
        let failed = store.install("reading", 2, &archive).unwrap();
        let rejected: Result<(), _> = store.activate_and_apply("reading", 2, "retry", &failed, || {
            Err(OtaError::Pack("blocked".into()))
        });
        assert!(rejected.is_err());
        assert_eq!(store.resolve("reading", &bundle, &v("1.0.0")).dir, repair);
        assert_eq!(store.prune_unreferenced("reading", &[]).unwrap(), 2);
        assert!(repair.is_dir());
        assert!(!old.exists());
        assert!(!failed.exists());
        fs::write(active, br#"{"version":2,"sha256":"bad","copy":"../outside"}"#).unwrap();
        assert_eq!(store.resolve("reading", &bundle, &v("1.0.0")).dir, bundle);
    }

    #[test]
    fn cancelled_extraction_and_unconfirmed_batch_do_not_publish_or_replace_files() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path());
        let archive = tar_gz(&[(MARKER_FILE, &marker("reading", 2, None)), ("a.json", b"new")]);
        let old = store.install("reading", 2, &archive).unwrap();
        store.activate("reading", 2, "old").unwrap();
        fs::write(old.join("a.json"), b"old").unwrap();
        assert!(store.stage("reading", 2, &archive, || true).is_err());
        drop(store.stage("reading", 2, &archive, || false).unwrap());
        assert_eq!(fs::read(old.join("a.json")).unwrap(), b"old");
        assert_eq!(store.active_version("reading"), Some(2));
        assert_eq!(fs::read_dir(temp.path().join("reading")).unwrap().count(), 2);
    }

    #[test]
    fn incompatible_download_falls_back_to_bundle() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path().join("ota"));
        let bundled_dir = bundled(temp.path(), 1);
        let archive = tar_gz(&[(MARKER_FILE, &marker("reading", 2, Some("9.0.0")))]);
        store.install("reading", 2, &archive).unwrap();
        store.activate("reading", 2, "x").unwrap();
        assert_eq!(
            store.resolve("reading", &bundled_dir, &v("1.0.0")).origin,
            PackOrigin::Bundled
        );
    }

    #[test]
    fn rejects_traversal_wrong_marker_and_missing_marker() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path().join("ota"));
        let traversal = tar_gz(&[
            (MARKER_FILE, &marker("reading", 3, None)),
            ("../escape.txt", b"x"),
        ]);
        assert!(store.install("reading", 3, &traversal).is_err());
        assert!(!temp.path().join("ota/escape.txt").exists());

        let wrong = tar_gz(&[(MARKER_FILE, &marker("writing-topics", 3, None))]);
        assert!(store.install("reading", 3, &wrong).is_err());
        assert!(store
            .install("reading", 3, &tar_gz(&[("a.json", b"{}")]))
            .is_err());
        assert!(store.install("../x", 3, &tar_gz(&[])).is_err());
        // Failed installs leave nothing behind.
        let left: Vec<_> = fs::read_dir(temp.path().join("ota/reading"))
            .unwrap()
            .collect();
        assert!(left.is_empty());
    }

    #[test]
    fn safe_relative_rules() {
        assert!(safe_relative(Path::new("a/b.json")).is_ok());
        assert!(safe_relative(Path::new("./a")).is_ok());
        assert!(safe_relative(Path::new("/etc/passwd")).is_err());
        assert!(safe_relative(Path::new("a/../../b")).is_err());
        assert!(safe_relative(Path::new("a\\..\\b")).is_err());
        assert!(safe_relative(Path::new("")).is_err());
    }
}

#[cfg(test)]
mod python_pack_tests {
    use super::*;

    /// Built by `developer/tests/ci/ota_channel.py` (PAX, long file name):
    /// the publishing tool and the client must agree on the format.
    #[test]
    fn installs_a_pack_built_by_the_release_tool() {
        let temp = tempfile::tempdir().unwrap();
        let store = ContentStore::new(temp.path());
        let archive = include_bytes!("../tests/fixtures/python-pack.tar.gz");
        let dir = store.install("reading", 42, archive).unwrap();
        assert!(dir.join("manifest.json").is_file());
        assert!(dir
            .join("payloads")
            .join(format!("{}.json", "x".repeat(120)))
            .is_file());
    }
}
