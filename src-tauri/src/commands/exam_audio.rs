//! The recording a learner picks for a listening paper of their own.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use ielts_db::{DbError, DbResult};
use ielts_domain::authored::PaperAudio;
use ielts_domain::{CommandResponse, ErrorEnvelope};
use sha2::{Digest, Sha256};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

use crate::app::state::AppPaths;

const EXTENSIONS: [&str; 3] = ["mp3", "m4a", "wav"];

fn failure(message: impl Into<String>) -> ErrorEnvelope {
    ErrorEnvelope::new("authoring.audio", message, false)
}

/// `null` when the learner closes the dialog.
#[tauri::command(async)]
pub fn authoring_pick_audio(app: tauri::AppHandle) -> CommandResponse<Option<PaperAudio>> {
    let Some(file) = app.dialog().file().add_filter("Audio", &EXTENSIONS).blocking_pick_file() else {
        return CommandResponse::success(None);
    };
    let path = match file.into_path() {
        Ok(path) => path,
        Err(error) => return CommandResponse::failure(failure(error.to_string())),
    };
    let dir = app.state::<AppPaths>().authored.join("audio");
    match store(&path, &dir) {
        Ok(audio) => CommandResponse::success(Some(audio)),
        Err(DbError::Validation(message)) => CommandResponse::failure(failure(message)),
        Err(error) => CommandResponse::failure(error.into_envelope("authoring.audio")),
    }
}

/// Copy the recording under its content hash, so picking it again after a
/// restore gives the same name and every published version plays again.
fn store(source: &Path, dir: &Path) -> DbResult<PaperAudio> {
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|value| EXTENSIONS.contains(&value.as_str()))
        .ok_or_else(|| DbError::Validation("请选择 MP3、M4A 或 WAV 音频".into()))?;
    let size = fs::metadata(source)?.len();
    if size == 0 || size > ielts_db::MAX_LISTENING_AUDIO_BYTES {
        return Err(DbError::Validation(format!(
            "音频是空文件，或超过 {} MB",
            ielts_db::MAX_LISTENING_AUDIO_BYTES / (1024 * 1024)
        )));
    }
    fs::create_dir_all(dir)?;
    let partial = dir.join(format!("{}.partial", uuid::Uuid::new_v4()));
    let stored = copy_hashed(source, &partial).and_then(|digest| {
        let file = format!("{digest}.{extension}");
        fs::rename(&partial, dir.join(&file))?;
        Ok(file)
    });
    if stored.is_err() {
        let _ = fs::remove_file(&partial);
    }
    Ok(PaperAudio {
        file: stored?,
        name: source.file_name().unwrap_or_default().to_string_lossy().into_owned(),
    })
}

fn copy_hashed(source: &Path, target: &Path) -> DbResult<String> {
    let mut reader = BufReader::new(File::open(source)?);
    let mut writer = BufWriter::new(File::create(target)?);
    let mut digest = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
        writer.write_all(&buffer[..read])?;
    }
    writer.flush()?;
    Ok(hex::encode(digest.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_by_content_and_refuses_other_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("audio");
        let source = temp.path().join("Test 1.MP3");
        fs::write(&source, b"sound").unwrap();

        let first = store(&source, &dir).unwrap();
        assert_eq!(first.name, "Test 1.MP3");
        assert!(first.file.ends_with(".mp3"));
        assert_eq!(fs::read(dir.join(&first.file)).unwrap(), b"sound");
        assert_eq!(store(&source, &dir).unwrap().file, first.file);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);

        let other = temp.path().join("notes.txt");
        fs::write(&other, b"text").unwrap();
        assert!(store(&other, &dir).is_err());
        let empty = temp.path().join("empty.wav");
        fs::write(&empty, b"").unwrap();
        assert!(store(&empty, &dir).is_err());
    }
}
