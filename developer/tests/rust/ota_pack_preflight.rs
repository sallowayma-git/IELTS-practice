//! Exercise the desktop extractor and database importers on the exact
//! compressed bytes that the publisher is about to put on the channel.

use std::error::Error;
use std::fs;
use std::path::Path;

use ielts_db::{DbOpenOptions, ReadingPackImport};
use ielts_ota::manifest::{validate_pack, ContentPack};
use ielts_ota::pack::{read_marker, ContentStore, WRITING_CATALOG_FILE};
use sha2::{Digest, Sha256};

fn preflight(metadata: &Path) -> Result<(), Box<dyn Error>> {
    let pack: ContentPack = serde_json::from_slice(&fs::read(metadata)?)?;
    validate_pack(&pack)?;
    let archive = metadata.with_file_name(&pack.file);
    if archive.metadata()?.len() != pack.size {
        return Err("content size differs from manifest".into());
    }
    let bytes = fs::read(archive)?;
    if bytes.len() as u64 != pack.size || hex::encode(Sha256::digest(&bytes)) != pack.sha256 {
        return Err("content digest differs from manifest".into());
    }
    let temp = tempfile::tempdir()?;
    let store = ContentStore::new(temp.path().join("content"));
    let dir = store.install(&pack.id, pack.version, &bytes)?;
    drop(bytes);
    let marker = read_marker(&dir).ok_or("missing pack marker")?;
    if marker.min_app_version != pack.min_app_version {
        return Err("pack marker minAppVersion differs from manifest".into());
    }
    let mut db = ielts_db::open_connection(&DbOpenOptions::create(temp.path().join("preflight.db")))?;
    ielts_db::migrate(&mut db)?;
    match pack.id.as_str() {
        "reading" => {
            ielts_db::seed_builtin_reading_pack_for_ota(&db, &dir, ReadingPackImport::Live)?;
        }
        "writing-topics" => {
            ielts_db::seed_builtin_writing_catalog(&db, &dir.join(WRITING_CATALOG_FILE))?;
        }
        _ => return Err(format!("unknown content slot {}", pack.id).into()),
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    let Some(metadata) = std::env::args_os().nth(1) else {
        eprintln!("expected pack metadata path");
        return std::process::ExitCode::FAILURE;
    };
    if let Err(error) = preflight(Path::new(&metadata)) {
        eprintln!("client rejected OTA pack: {error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}
