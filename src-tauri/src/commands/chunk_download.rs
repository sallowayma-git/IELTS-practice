//! Verified ranges of one signed installer. Each request owns a distinct range;
//! a failed source releases its range and retires for this download. Dropping
//! the JoinSet cancels outstanding requests. The caller verifies minisign.
use std::collections::VecDeque;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ielts_ota::{manifest::MAX_INSTALLER_BYTES, InstallerChunks};
use reqwest::{header, Client, StatusCode};
use sha2::{Digest, Sha256};
use tokio::task::{spawn_blocking, JoinSet};

const PARALLEL: usize = 3;
const RETENTION: Duration = Duration::from_secs(7 * 86400);

fn is_hash(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

// Never recurse through links or delete unrelated files in application data.
fn plain(path: &Path) -> Option<fs::Metadata> {
    let meta = path.symlink_metadata().ok()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return None; // reparse point, including junctions
        }
    }
    (!meta.is_symlink()).then_some(meta)
}

pub(super) fn prune(cache: &Path) {
    if !plain(cache).is_some_and(|m| m.is_dir()) {
        return;
    }
    let Ok(dirs) = fs::read_dir(cache) else {
        return;
    };
    for dir in dirs.flatten() {
        if is_hash(&dir.file_name().to_string_lossy()) {
            prune_parts(&dir.path());
        }
    }
}

fn prune_parts(dir: &Path) {
    if !plain(dir).is_some_and(|m| m.is_dir()) {
        return;
    }
    let Ok(parts) = fs::read_dir(dir) else { return };
    for file in parts.flatten() {
        let name = file.file_name();
        let part = name.to_string_lossy();
        let saved = part
            .strip_suffix(".part")
            .is_some_and(|n| n.parse::<u32>().is_ok());
        let interrupted = part.starts_with("range-") && part.ends_with(".partial");
        if !(saved || interrupted) {
            continue;
        }
        let modified = plain(&file.path())
            .filter(fs::Metadata::is_file)
            .and_then(|m| m.modified().ok());
        if modified
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|age| age > RETENTION)
        {
            let _ = fs::remove_file(file.path());
        }
    }
    let _ = fs::remove_dir(dir); // only succeeds for empty directories
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

struct Part {
    start: usize,
    len: usize,
    size: u64,
    hash: String,
    path: PathBuf,
}

impl Part {
    fn restore(&self, buf: &mut [u8]) -> bool {
        if !plain(&self.path).is_some_and(|m| m.is_file() && m.len() == self.len as u64) {
            return false;
        }
        fs::File::open(&self.path)
            .and_then(|mut f| f.read_exact(buf))
            .is_ok()
            && sha256(buf) == self.hash
    }

    fn save(&self, bytes: &[u8]) -> io::Result<()> {
        let mut temp = tempfile::Builder::new()
            .prefix("range-")
            .suffix(".partial")
            .tempfile_in(self.path.parent().unwrap())?;
        temp.write_all(bytes)?;
        temp.persist(&self.path)?;
        Ok(())
    }
}

// A cached file is merely a hint. Rehash each bounded range, including after
// an interrupted previous run. No progress database or bitmap to synchronize.
fn resume(cache: &Path, meta: &InstallerChunks) -> io::Result<(Vec<u8>, VecDeque<Part>)> {
    prune(cache);
    let dir = cache.join(&meta.sha256);
    for path in [cache, &dir] {
        fs::create_dir_all(path)?;
        if !plain(path).is_some_and(|m| m.is_dir()) {
            return Err(io::Error::other("invalid installer cache directory"));
        }
    }
    let mut bytes = vec![0; meta.size as usize];
    let mut pending = VecDeque::new();
    for (index, buf) in bytes.chunks_mut(meta.chunk_size as usize).enumerate() {
        let part = Part {
            start: index * meta.chunk_size as usize,
            len: buf.len(),
            size: meta.size,
            hash: meta.chunk_hashes[index].clone(),
            path: dir.join(format!("{index}.part")),
        };
        if !part.restore(buf) {
            pending.push_back(part);
        }
    }
    Ok((bytes, pending))
}

fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("IELTS-EVO-OTA/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(8))
        .read_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())
}

struct Source {
    url: String,
    // None for an untested mirror, zero for a retired one.
    rate: Option<u64>,
    busy: bool,
}

// Measure untested sources with useful ranges, then prefer high throughput.
// A source four times slower than a working peer stays in reserve.
fn pick(sources: &[Source], best: u64) -> Option<usize> {
    (0..sources.len())
        .filter(|&i| !sources[i].busy && sources[i].rate.is_none_or(|r| r > 0 && r >= best / 4))
        .max_by_key(|&i| (sources[i].rate.unwrap_or(u64::MAX), std::cmp::Reverse(i)))
}

fn rate(bytes: usize, elapsed: Duration) -> u64 {
    (bytes as f64 / elapsed.as_secs_f64().max(0.001)).max(1.0) as u64
}

async fn fetch(
    client: &Client,
    url: &str,
    part: &Part,
    best: &AtomicU64,
    previous: Option<u64>,
) -> Result<Vec<u8>, &'static str> {
    let start = Instant::now();
    let span = format!("{}-{}", part.start, part.start + part.len - 1);
    let mut response = client
        .get(url)
        .header(header::RANGE, format!("bytes={span}"))
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|_| "connection failed")?;
    let expected = format!("bytes {span}/{}", part.size);
    if response.status() != StatusCode::PARTIAL_CONTENT
        || response
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            != Some(&expected)
        || response
            .content_length()
            .is_some_and(|len| len != part.len as u64)
    {
        return Err("incorrect range response");
    }
    let mut bytes = Vec::with_capacity(part.len);
    while let Some(buf) = response.chunk().await.map_err(|_| "transfer failed")? {
        if buf.len() > part.len - bytes.len() {
            return Err("oversized range");
        }
        bytes.extend_from_slice(&buf);
        let fastest = best.load(Ordering::Relaxed);
        if bytes.len() < part.len
            && start.elapsed() > Duration::from_secs(5)
            && previous != Some(fastest)
            && rate(bytes.len(), start.elapsed()) < fastest / 4
        {
            return Err("slower than an available mirror");
        }
    }
    if bytes.len() != part.len || sha256(&bytes) != part.hash {
        return Err("invalid range digest");
    }
    Ok(bytes)
}

pub(super) async fn download(
    urls: Vec<String>,
    meta: &InstallerChunks,
    cache: &Path,
    progress: impl Fn(u64) + Send + Sync,
) -> Result<Vec<u8>, String> {
    transfer(client()?, urls, meta, cache, progress).await
}

async fn transfer(
    client: Client,
    urls: Vec<String>,
    meta: &InstallerChunks,
    cache: &Path,
    progress: impl Fn(u64) + Send + Sync,
) -> Result<Vec<u8>, String> {
    if !is_hash(&meta.sha256)
        || !(1..=MAX_INSTALLER_BYTES).contains(&meta.size)
        || !(1..=8 * 1024 * 1024).contains(&meta.chunk_size)
        || meta.size.div_ceil(meta.chunk_size) != meta.chunk_hashes.len() as u64
    {
        return Err("invalid installer dimensions".into());
    }
    let (dir, plan) = (cache.to_owned(), meta.clone());
    let (mut bytes, mut pending) = spawn_blocking(move || resume(&dir, &plan))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let mut done = meta.size - pending.iter().map(|p| p.len as u64).sum::<u64>();
    progress(done);
    let mut sources: Vec<_> = urls
        .into_iter()
        .map(|url| Source {
            url,
            rate: None,
            busy: false,
        })
        .collect();
    let mut jobs = JoinSet::new();
    let best = Arc::new(AtomicU64::new(0));
    while done < meta.size {
        let fastest = sources.iter().filter_map(|s| s.rate).max().unwrap_or(0);
        best.store(fastest, Ordering::Relaxed);
        while jobs.len() < PARALLEL && !pending.is_empty() {
            let Some(i) = pick(&sources, fastest) else {
                break;
            };
            sources[i].busy = true;
            let part = pending.pop_front().unwrap();
            let (client, best) = (client.clone(), best.clone());
            let (url, previous) = (sources[i].url.clone(), sources[i].rate);
            jobs.spawn(async move {
                let start = Instant::now();
                let result = fetch(&client, &url, &part, &best, previous).await;
                (i, part, result, start.elapsed())
            });
        }
        let (i, part, result, elapsed) = jobs
            .join_next()
            .await
            .ok_or("no working range source")?
            .map_err(|e| e.to_string())?;
        sources[i].busy = false;
        let data = match result {
            Ok(data) => data,
            Err(reason) => {
                tracing::warn!(source = i, reason, "retiring installer range source");
                sources[i].rate = Some(0);
                pending.push_front(part);
                continue;
            }
        };
        sources[i].rate = Some(rate(part.len, elapsed));
        bytes[part.start..part.start + part.len].copy_from_slice(&data);
        done += part.len as u64;
        spawn_blocking(move || part.save(&data))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        progress(done);
    }
    let expected = meta.sha256.clone();
    spawn_blocking(move || {
        if sha256(&bytes) != expected {
            return Err("installer SHA-256 mismatch".into());
        }
        Ok(bytes)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("../../../developer/tests/rust/chunk_download.rs");
}
