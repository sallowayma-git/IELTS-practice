use std::sync::{Arc, Barrier};

use serde_json::Value;

use super::*;
use crate::fetch::{
    fetch_manifest,
    tests::{config, FakeTransport},
};

struct SignedPublications(Value);

impl SignedPublications {
    fn new() -> Self {
        Self(serde_json::from_str(include_str!("../fixtures/ota-publications.json")).unwrap())
    }

    fn key(&self, index: usize) -> &str {
        self.0["public_keys"][index].as_str().unwrap()
    }

    fn check(&self, name: &str, key: usize, channel: &str) -> VerifiedManifest {
        let fixture = &self.0[name];
        let signed = SignedManifest {
            body: fixture[0].as_str().unwrap().as_bytes().to_vec(),
            signature: fixture[1].as_str().unwrap().to_owned(),
        };
        VerifiedManifest {
            manifest: signed.verify(self.key(key), channel).unwrap(),
            signed,
            source_order: Vec::new(),
        }
    }

    fn stable(&self, name: &str) -> VerifiedManifest {
        self.check(name, 0, "stable")
    }
}

#[test]
fn after_reopen_a_withdrawal_blocks_replay_and_allows_the_next_release() {
    let samples = SignedPublications::new();
    let key = samples.key(0);
    let root = tempfile::tempdir().unwrap();
    let store = PublicationStore::new(root.path());
    store.accept(&samples.stable("legacy"), key).unwrap();
    store.accept(&samples.stable("allowed"), key).unwrap();
    store.accept(&samples.stable("withdrawn"), key).unwrap();
    drop(store);

    let reopened = PublicationStore::new(root.path());
    assert!(matches!(
        reopened.accept(&samples.stable("allowed"), key),
        Err(PublicationError::Rollback)
    ));
    assert!(matches!(
        reopened.accept(&samples.stable("conflicting"), key),
        Err(PublicationError::Conflict)
    ));
    assert!(matches!(
        reopened.accept(&samples.stable("legacy"), key),
        Err(PublicationError::Rollback)
    ));
    reopened.accept(&samples.stable("withdrawn"), key).unwrap();
    reopened.accept(&samples.stable("upgrade"), key).unwrap();
}

#[test]
fn channel_and_signing_key_have_independent_floors() {
    let samples = SignedPublications::new();
    let root = tempfile::tempdir().unwrap();
    let store = PublicationStore::new(root.path());
    store
        .accept(&samples.stable("withdrawn"), samples.key(0))
        .unwrap();
    store
        .accept(&samples.check("beta", 0, "beta"), samples.key(0))
        .unwrap();
    store
        .accept(&samples.check("rotated", 1, "stable"), samples.key(1))
        .unwrap();
    assert!(matches!(
        store.accept(&samples.stable("allowed"), samples.key(0)),
        Err(PublicationError::Rollback)
    ));
}

#[test]
fn corrupt_or_truncated_storage_cannot_approve_an_update() {
    let samples = SignedPublications::new();
    let key = samples.key(0);
    let root = tempfile::tempdir().unwrap();
    let store = PublicationStore::new(root.path());
    store.accept(&samples.stable("withdrawn"), key).unwrap();
    store
        .open()
        .unwrap()
        .execute("UPDATE publication SET signature = 'a'", [])
        .unwrap();
    assert!(matches!(
        store.accept(&samples.stable("upgrade"), key),
        Err(PublicationError::Corrupt(_))
    ));

    fs::write(&store.path, []).unwrap();
    assert!(matches!(
        store.accept(&samples.stable("allowed"), key),
        Err(PublicationError::Database(_))
    ));
}

#[test]
fn failed_write_keeps_previous_publication_and_can_be_retried() {
    let samples = SignedPublications::new();
    let key = samples.key(0);
    let root = tempfile::tempdir().unwrap();
    let store = PublicationStore::new(root.path());
    store.accept(&samples.stable("allowed"), key).unwrap();
    let db = store.open().unwrap();
    db.execute_batch(
        "CREATE TRIGGER fail_write BEFORE UPDATE ON publication
         BEGIN SELECT RAISE(ABORT, 'simulated write error'); END;",
    )
    .unwrap();

    assert!(matches!(
        store.accept(&samples.stable("withdrawn"), key),
        Err(PublicationError::Database(_))
    ));
    store.accept(&samples.stable("allowed"), key).unwrap();
    db.execute("DROP TRIGGER fail_write", []).unwrap();
    store.accept(&samples.stable("withdrawn"), key).unwrap();
    assert!(matches!(
        store.accept(&samples.stable("allowed"), key),
        Err(PublicationError::Rollback)
    ));
}

#[test]
fn concurrent_writers_cannot_lower_the_floor() {
    let samples = SignedPublications::new();
    let key = samples.key(0);
    let root = tempfile::tempdir().unwrap();
    let barrier = Barrier::new(2);
    let (old, new) = std::thread::scope(|scope| {
        let old = scope.spawn(|| {
            barrier.wait();
            PublicationStore::new(root.path()).accept(&samples.stable("allowed"), key)
        });
        let new = scope.spawn(|| {
            barrier.wait();
            PublicationStore::new(root.path()).accept(&samples.stable("withdrawn"), key)
        });
        (old.join().unwrap(), new.join().unwrap())
    });
    assert!(
        matches!(old, Ok(()) | Err(PublicationError::Rollback)),
        "{old:?}"
    );
    new.unwrap();
    assert!(matches!(
        PublicationStore::new(root.path()).accept(&samples.stable("allowed"), key),
        Err(PublicationError::Rollback)
    ));
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_different_signed_channel_cannot_win_the_probe() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/ota-publications.json")).unwrap();
    let mut transport = FakeTransport::default();
    for (host, name) in [("gh", "beta"), ("cn", "allowed")] {
        let url = format!("https://{host}/ota.json");
        transport = transport
            .route(&url, 0, fixture[name][0].as_str().unwrap().as_bytes())
            .route(
                &format!("{url}.sig"),
                0,
                fixture[name][1].as_str().unwrap().as_bytes(),
            );
    }
    let verified = fetch_manifest(
        Arc::new(transport),
        &config(),
        fixture["public_keys"][0].as_str().unwrap(),
        "stable",
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    assert_eq!(verified.manifest.channel, "stable");
    assert_eq!(verified.source_order, vec!["cn"]);
}

#[test]
fn equivalent_public_key_encodings_keep_the_same_fingerprint() {
    use crate::signature::{
        key_fingerprint,
        tests::{TEST_MANIFEST, TEST_MANIFEST_SIG, TEST_PUBKEY},
        verify_signature,
    };
    use base64::{engine::general_purpose::STANDARD, Engine as _};

    let text = String::from_utf8(STANDARD.decode(TEST_PUBKEY.trim()).unwrap()).unwrap();
    let mut bytes = STANDARD.decode(text.lines().nth(1).unwrap()).unwrap();
    bytes[1] = b'D';
    let alias = STANDARD.encode(format!("alternate comment\n{}\n", STANDARD.encode(bytes)));
    verify_signature(TEST_MANIFEST, TEST_MANIFEST_SIG, &alias).unwrap();
    assert_eq!(
        key_fingerprint(TEST_PUBKEY).unwrap(),
        key_fingerprint(&alias).unwrap()
    );
}
