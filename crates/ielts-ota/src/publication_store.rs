//! Durable high-water mark for each signed OTA channel and public key.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};

use crate::{
    fetch::{SignedManifest, VerifiedManifest},
    signature::key_fingerprint,
    OtaError,
};

#[derive(Debug, thiserror::Error)]
pub enum PublicationError {
    #[error("signed OTA publication is older than the saved publication")]
    Rollback,
    #[error("signed OTA publications disagree at the same revision")]
    Conflict,
    #[error("saved OTA publication could not be verified: {0}")]
    Corrupt(OtaError),
    #[error(transparent)]
    Unverified(#[from] OtaError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Database(#[from] rusqlite::Error),
}

pub struct PublicationStore {
    path: PathBuf,
}

impl PublicationStore {
    pub fn new(ota_root: &Path) -> Self {
        Self {
            path: ota_root.join("publications.sqlite3"),
        }
    }

    /// Serializes comparison and durable commit across processes. A stale or
    /// conflicting answer cannot replace the high-water mark.
    pub fn accept(
        &self,
        verified: &VerifiedManifest,
        pubkey: &str,
    ) -> Result<(), PublicationError> {
        let channel = &verified.manifest.channel;
        let candidate = verified.signed.verify(pubkey, channel)?;
        if candidate != verified.manifest {
            return Err(PublicationError::Conflict);
        }
        let trust = key_fingerprint(pubkey)?;
        let mut db = self.open()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let previous: Option<SignedManifest> = tx
            .query_row(
                "SELECT body, signature FROM publication WHERE channel = ?1 AND trust = ?2",
                params![channel, &trust[..]],
                |row| {
                    Ok(SignedManifest {
                        body: row.get(0)?,
                        signature: row.get(1)?,
                    })
                },
            )
            .optional()?;
        if let Some(previous) = previous {
            let manifest = previous
                .verify(pubkey, channel)
                .map_err(PublicationError::Corrupt)?;
            match candidate.compare_revision(&manifest) {
                std::cmp::Ordering::Less => return Err(PublicationError::Rollback),
                std::cmp::Ordering::Equal if candidate != manifest => {
                    return Err(PublicationError::Conflict);
                }
                std::cmp::Ordering::Equal => return Ok(()),
                std::cmp::Ordering::Greater => {}
            }
        }
        if candidate.publication.is_none() {
            // The legacy ordering is heuristic. Only a signed sequence can
            // establish a durable floor for this trust domain.
            return Ok(());
        }
        tx.execute(
            "INSERT INTO publication (channel, trust, body, signature) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(channel, trust) DO UPDATE SET body = excluded.body, signature = excluded.signature",
            params![channel, &trust[..], &verified.signed.body, &verified.signed.signature],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn open(&self) -> Result<Connection, PublicationError> {
        match fs::metadata(&self.path) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => self.initialize()?,
            Err(error) => return Err(error.into()),
        }
        let db = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(Duration::from_secs(3))?;
        // EXTRA also syncs the journal directory after a DELETE journal commit.
        db.pragma_update(None, "synchronous", "EXTRA")?;
        Ok(db)
    }

    fn initialize(&self) -> Result<(), PublicationError> {
        let root = self
            .path
            .parent()
            .expect("publication database has a parent");
        fs::create_dir_all(root)?;
        // Publish a complete database atomically, so an empty or truncated
        // database at the final path always fails closed.
        let stage = tempfile::NamedTempFile::new_in(root)?;
        {
            let db = Connection::open(stage.path())?;
            db.execute_batch(
                "CREATE TABLE publication (
                    channel TEXT NOT NULL,
                    trust BLOB NOT NULL CHECK(length(trust) = 32),
                    body BLOB NOT NULL CHECK(length(body) BETWEEN 1 AND 262144),
                    signature TEXT NOT NULL CHECK(length(signature) BETWEEN 1 AND 4096),
                    PRIMARY KEY (channel, trust)
                ) STRICT",
            )?;
        }
        stage.as_file().sync_all()?;
        match stage.persist_noclobber(&self.path) {
            Ok(_) => Ok(()),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(error.error.into()),
        }
    }
}

#[cfg(test)]
#[path = "../../../developer/tests/rust/ota_publication_store.rs"]
mod tests;
