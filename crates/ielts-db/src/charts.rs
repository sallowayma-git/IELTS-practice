//! Immutable chart bytes live beside the database. The SQL manifest travels
//! with each physical snapshot. Logical exports include each referenced file once.
use crate::sqlite::{DbError, DbResult};
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(crate) const PREFIX: &str = "chart:v1:";
fn invalid() -> DbError {
    DbError::Validation("missing or corrupt writing chart".into())
}
fn directory(c: &Connection) -> Option<PathBuf> {
    c.path()
        .filter(|p| !p.is_empty())
        .and_then(|p| Path::new(p).parent())
        .map(|p| p.join("chart-files"))
}
fn check(bytes: &[u8], digest: &str) -> DbResult<()> {
    if bytes.is_empty()
        || bytes.len() > 5 * 1024 * 1024
        || hex::encode(Sha256::digest(bytes)) != digest
    {
        return Err(invalid());
    }
    Ok(())
}
fn read(dir: &Path, hash: &str) -> DbResult<Vec<u8>> {
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(invalid());
    }
    let path = dir.join(hash);
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.len() > 5 * 1024 * 1024 {
        return Err(invalid());
    }
    let bytes = fs::read(path)?;
    check(&bytes, hash)?;
    Ok(bytes)
}
fn put(dir: &Path, hash: &str, bytes: &[u8]) -> DbResult<()> {
    check(bytes, hash)?;
    if !dir.try_exists()? {
        fs::create_dir_all(dir)?;
        // Never garbage collect a directory we did not create.
        let _ = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(".ielts-chart-store"));
    }
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(invalid());
    }
    let path = dir.join(hash);
    if path.exists() {
        return read(dir, hash).map(drop);
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if let Err(e) = temp.persist_noclobber(path) {
        if e.error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(e.error.into());
        }
        read(dir, hash)?;
    }
    Ok(())
}
pub(crate) fn store(c: &Connection, value: &str) -> DbResult<String> {
    crate::writing::topics::validate_inline_chart_image(value)?;
    let Some(dir) = directory(c) else {
        return Ok(value.to_owned());
    };
    let (header, encoded) = value.split_once(',').ok_or_else(invalid)?;
    let mime = &header[5..header.len() - 7];
    let bytes = STANDARD.decode(encoded).map_err(|_| invalid())?;
    let hash = hex::encode(Sha256::digest(&bytes));
    put(&dir, &hash, &bytes)?;
    c.execute(
        "INSERT INTO chart_files(digest,mime,byte_count) VALUES(?1,?2,?3)
               ON CONFLICT(digest) DO NOTHING",
        params![hash, mime, bytes.len()],
    )?;
    Ok(format!("{PREFIX}{mime}:{hash}"))
}

pub(crate) fn reference(value: &str) -> DbResult<(&str, &str)> {
    let (mime, hash) = value
        .strip_prefix(PREFIX)
        .and_then(|s| s.split_once(':'))
        .ok_or_else(invalid)?;
    if !matches!(
        mime,
        "image/png" | "image/jpeg" | "image/jpg" | "image/webp"
    ) || hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalid());
    }
    Ok((mime, hash))
}
pub(crate) fn expand(c: &Connection, value: String) -> DbResult<String> {
    if !value.starts_with(PREFIX) {
        return Ok(value);
    }
    let (mime, hash) = reference(&value)?;
    let n: usize = c.query_row(
        "SELECT byte_count FROM chart_files WHERE digest=?1",
        [hash],
        |r| r.get(0),
    )?;
    let bytes = read(&directory(c).ok_or_else(invalid)?, hash)?;
    if n != bytes.len() {
        return Err(invalid());
    }
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}
/// Databases of schema 9 and 10, and development builds of 11, have no manifest.
pub(crate) fn has_manifest(c: &Connection) -> DbResult<bool> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='chart_files')",
        [],
        |r| r.get(0),
    )?)
}
fn manifest(c: &Connection) -> DbResult<Vec<(String, usize)>> {
    if !has_manifest(c)? {
        return Ok(Vec::new());
    }
    let missing: bool = c.query_row(
        "SELECT EXISTS(
        SELECT 1 FROM (SELECT chart_image_snapshot AS ref FROM attempts
                        UNION ALL SELECT image_path FROM writing_topics)
        WHERE ref GLOB 'chart:v1:*' AND NOT EXISTS(
            SELECT 1 FROM chart_files WHERE digest=substr(ref,-64)))",
        [],
        |r| r.get(0),
    )?;
    if missing {
        return Err(invalid());
    }
    let mut q = c.prepare("SELECT digest,byte_count FROM chart_files")?;
    let data = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(data)
}
pub(crate) fn verify_files(c: &Connection) -> DbResult<()> {
    for (hash, n) in manifest(c)? {
        if read(&directory(c).ok_or_else(invalid)?, &hash)?.len() != n {
            return Err(invalid());
        }
    }
    Ok(())
}
pub(crate) fn export(c: &Connection) -> DbResult<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for (hash, n) in manifest(c)? {
        let bytes = read(&directory(c).ok_or_else(invalid)?, &hash)?;
        if n != bytes.len() {
            return Err(invalid());
        }
        out.insert(hash, STANDARD.encode(bytes));
    }
    Ok(out)
}
pub(crate) fn install(c: &Connection, files: &BTreeMap<String, String>, dry: bool) -> DbResult<()> {
    let rows = manifest(c)?;
    if rows.len() != files.len() {
        return Err(invalid());
    }
    for (hash, n) in rows {
        let bytes = STANDARD
            .decode(files.get(&hash).ok_or_else(invalid)?)
            .map_err(|_| invalid())?;
        check(&bytes, &hash)?;
        if n != bytes.len() {
            return Err(invalid());
        }
        if !dry {
            put(&directory(c).ok_or_else(invalid)?, &hash, &bytes)?;
        }
    }
    Ok(())
}
pub(crate) fn copy(c: &Connection, dest: &Path) -> DbResult<()> {
    for (hash, n) in manifest(c)? {
        let bytes = read(&directory(c).ok_or_else(invalid)?, &hash)?;
        if n != bytes.len() {
            return Err(invalid());
        }
        put(&dest.join("chart-files"), &hash, &bytes)?;
    }
    Ok(())
}

/// Only the manifest in a live database can be reduced. Retained snapshots
/// keep their own immutable manifests and copies in their own directory.
pub(crate) fn prune_manifest(c: &Connection) -> DbResult<()> {
    c.execute("DELETE FROM chart_files WHERE digest NOT IN (
        SELECT substr(chart_image_snapshot,-64) FROM attempts WHERE chart_image_snapshot GLOB 'chart:v1:*'
        UNION SELECT substr(image_path,-64) FROM writing_topics WHERE image_path GLOB 'chart:v1:*')",[])?;
    Ok(())
}

/// All databases sharing a directory must be readable. An interrupted restore
/// or an unfamiliar database file means we cannot prove the file is unused.
pub(crate) fn collect(dir: &Path) -> DbResult<()> {
    let files = dir.join("chart-files");
    if !files.try_exists()? || !fs::symlink_metadata(&files)?.is_dir() {
        return Ok(());
    }
    if !files.join(".ielts-chart-store").is_file() {
        return Ok(());
    }
    let mut keep = std::collections::HashSet::new();
    let mut found = false;
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "tmp") {
            return Ok(());
        }
        if !path.extension().is_some_and(|ext| ext == "db") {
            continue;
        }
        if !path.symlink_metadata()?.is_file() {
            return Ok(());
        }
        let c = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        for (hash, _) in manifest(&c)? {
            keep.insert(hash);
        }
        found = true;
    }
    if !found {
        return Ok(());
    }
    for entry in fs::read_dir(&files)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(hash) = name.to_str() else { continue };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) || keep.contains(hash) {
            continue;
        }
        let meta = entry.path().symlink_metadata()?;
        if !meta.is_file() || meta.modified()?.elapsed().unwrap_or_default().as_secs() < 30 * 86400
        {
            continue;
        }
        // Only names matching the actual content qualify for removal.
        if read(&files, hash).is_ok() {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}
