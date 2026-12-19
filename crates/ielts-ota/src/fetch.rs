//! Network side: race every source for the signed manifest, then download
//! files from the fastest source first and fall back down the list.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use sha2::{Digest, Sha256};
use tokio::task::JoinSet;
use tokio::time::{timeout_at, Instant};

use crate::manifest::{parse_manifest, OtaManifest, MAX_MANIFEST_BYTES};
use crate::signature::verify_signature;
use crate::sources::{Candidate, SourceConfig};
use crate::OtaError;

pub type Progress<'a> = &'a (dyn Fn(u64, Option<u64>) + Send + Sync);

#[async_trait]
pub trait Transport: Send + Sync + 'static {
    /// GET `url`, refusing bodies over `max_bytes`. `progress` receives the
    /// running byte count and the announced length.
    async fn get(
        &self,
        url: &str,
        max_bytes: u64,
        progress: Progress<'_>,
    ) -> Result<Vec<u8>, String>;
}

#[derive(Debug, Clone)]
pub struct VerifiedManifest {
    pub manifest: OtaManifest,
    /// Source ids that answered with a valid manifest, fastest first.
    pub source_order: Vec<String>,
    pub(crate) signed: SignedManifest,
}

#[derive(Debug, Clone)]
pub(crate) struct SignedManifest {
    pub(crate) body: Vec<u8>,
    pub(crate) signature: String,
}

impl SignedManifest {
    pub(crate) fn verify(&self, pubkey: &str, channel: &str) -> Result<OtaManifest, OtaError> {
        verify_signature(&self.body, &self.signature, pubkey)?;
        let manifest = parse_manifest(&self.body)?;
        if manifest.channel != channel {
            return Err(OtaError::Manifest(format!(
                "unexpected signed OTA channel {:?}",
                manifest.channel
            )));
        }
        Ok(manifest)
    }
}

/// Once the canonical (GitHub) probe has finished and some source answered,
/// wait this long for other slow sources. Until the canonical probe finishes
/// or times out, keep waiting: a fast stale mirror must not hide a release
/// that GitHub already has.
const GRACE: Duration = Duration::from_millis(1500);

pub async fn fetch_manifest(
    transport: Arc<dyn Transport>,
    config: &SourceConfig,
    pubkey: &str,
    channel: &str,
    timeout: Duration,
) -> Result<VerifiedManifest, OtaError> {
    let mut tasks = JoinSet::new();
    let file = config.manifest_file.clone();
    let canonical_id = config
        .sources
        .iter()
        .find(|source| source.template == config.canonical)
        .map(|source| source.id.clone());
    let mut canonical_done = canonical_id.is_none();
    for candidate in config.channel_candidates(&file, &[]) {
        let transport = Arc::clone(&transport);
        let pubkey = pubkey.to_string();
        let channel = channel.to_owned();
        tasks.spawn(async move {
            let result = tokio::time::timeout(
                timeout,
                probe(&*transport, &candidate.url, &pubkey, &channel),
            )
            .await
            .unwrap_or_else(|_| Err("timed out".into()));
            (candidate.source_id, result)
        });
    }

    let mut answers = Vec::new();
    let mut errors = Vec::new();
    let mut deadline: Option<tokio::time::Instant> = None;
    loop {
        let next = match deadline {
            Some(at) => match tokio::time::timeout_at(at, tasks.join_next()).await {
                Ok(next) => next,
                Err(_) => break,
            },
            None => tasks.join_next().await,
        };
        let Some(joined) = next else { break };
        let Ok((source_id, result)) = joined else {
            continue;
        };
        canonical_done |= canonical_id.as_deref() == Some(source_id.as_str());
        match result {
            Ok((manifest, signed)) => answers.push((source_id, manifest, signed)),
            Err(error) => errors.push(format!("{}: {error}", config.label(&source_id))),
        }
        if canonical_done && !answers.is_empty() {
            deadline.get_or_insert_with(|| tokio::time::Instant::now() + GRACE);
        }
    }
    tasks.abort_all();

    let (_, newest, signed) = answers
        .iter()
        .max_by(|(_, a, _), (_, b, _)| a.compare_revision(b))
        .ok_or(OtaError::AllSourcesFailed(errors))?;
    if answers
        .iter()
        .any(|(_, manifest, _)| manifest != newest && manifest.compare_revision(newest).is_eq())
    {
        return Err(OtaError::Manifest(
            "conflicting signed manifests for the latest publication".into(),
        ));
    }
    // Fastest-first, but only sources that serve the newest manifest: a
    // stale mirror would not have the files it names.
    let source_order = answers
        .iter()
        .filter(|(_, manifest, _)| manifest == newest)
        .map(|(id, _, _)| id.clone())
        .collect();
    Ok(VerifiedManifest {
        manifest: newest.clone(),
        source_order,
        signed: signed.clone(),
    })
}

async fn probe(
    transport: &dyn Transport,
    url: &str,
    pubkey: &str,
    channel: &str,
) -> Result<(OtaManifest, SignedManifest), String> {
    let quiet: Progress<'_> = &|_, _| {};
    let body = transport.get(url, MAX_MANIFEST_BYTES, quiet).await?;
    let signature = transport.get(&format!("{url}.sig"), 4096, quiet).await?;
    let signature =
        String::from_utf8(signature).map_err(|_| "signature is not UTF-8".to_string())?;
    let signed = SignedManifest { body, signature };
    let manifest = signed
        .verify(pubkey, channel)
        .map_err(|error| error.to_string())?;
    Ok((manifest, signed))
}

/// Download from each candidate in turn until one returns exactly `size`
/// bytes hashing to `sha256`. A mirror failure never resets the deadline.
pub async fn download_verified(
    transport: &dyn Transport,
    candidates: &[Candidate],
    sha256: &str,
    size: u64,
    deadline: Instant,
    progress: Progress<'_>,
) -> Result<(Vec<u8>, String), OtaError> {
    let mut errors = Vec::new();
    for candidate in candidates {
        if Instant::now() >= deadline {
            errors.push("content download budget exhausted".into());
            break;
        }
        progress(0, Some(size));
        let get = transport.get(&candidate.url, size, progress);
        let Ok(response) = timeout_at(deadline, get).await else {
            errors.push(format!("{}: content download budget exhausted", candidate.source_id));
            break;
        };
        match response {
            Ok(bytes) if bytes.len() as u64 != size => errors.push(format!(
                "{}: size {} != {size}",
                candidate.source_id,
                bytes.len()
            )),
            Ok(bytes) if hex::encode(Sha256::digest(&bytes)) != sha256 => {
                errors.push(format!("{}: sha256 mismatch", candidate.source_id))
            }
            Ok(bytes) => return Ok((bytes, candidate.source_id.clone())),
            Err(error) => errors.push(format!("{}: {error}", candidate.source_id)),
        }
    }
    Err(OtaError::AllSourcesFailed(errors))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::signature::tests::{TEST_MANIFEST, TEST_MANIFEST_SIG, TEST_PUBKEY};

    const TEST_MANIFEST_NEWER: &[u8] = include_bytes!("../tests/fixtures/ota-newer.json");
    const TEST_MANIFEST_NEWER_SIG: &str = include_str!("../tests/fixtures/ota-newer.json.sig");
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// url -> (delay ms, body); a missing url is a network error.
    #[derive(Default)]
    pub(crate) struct FakeTransport {
        pub routes: HashMap<String, (u64, Vec<u8>)>,
        pub hits: Mutex<Vec<String>>,
    }

    impl FakeTransport {
        pub fn route(mut self, url: &str, delay_ms: u64, body: &[u8]) -> Self {
            self.routes.insert(url.into(), (delay_ms, body.to_vec()));
            self
        }
    }

    #[async_trait]
    impl Transport for FakeTransport {
        async fn get(
            &self,
            url: &str,
            max: u64,
            progress: Progress<'_>,
        ) -> Result<Vec<u8>, String> {
            self.hits.lock().unwrap().push(url.into());
            let (delay, body) = self.routes.get(url).cloned().ok_or("unreachable")?;
            tokio::time::sleep(Duration::from_millis(delay)).await;
            if body.len() as u64 > max {
                return Err("too large".into());
            }
            progress(body.len() as u64, Some(body.len() as u64));
            Ok(body)
        }
    }

    pub(crate) fn config() -> SourceConfig {
        SourceConfig::parse(
            br#"{"canonical":"https://gh/{file}","manifestFile":"ota.json","updaterFile":"latest.json",
                "sources":[{"id":"gh","label":"GitHub","template":"https://gh/{file}"},
                           {"id":"cn","label":"CN","template":"https://cn/{file}"},
                           {"id":"px","label":"Proxy","template":"https://px/{url}"}]}"#,
        )
        .unwrap()
    }

    fn signed(transport: FakeTransport, base: &str, delay: u64) -> FakeTransport {
        transport
            .route(&format!("{base}ota.json"), delay, TEST_MANIFEST)
            .route(
                &format!("{base}ota.json.sig"),
                0,
                TEST_MANIFEST_SIG.as_bytes(),
            )
    }

    #[test]
    fn valid_signature_cannot_authorize_a_different_channel() {
        let signed = SignedManifest {
            body: TEST_MANIFEST.to_vec(),
            signature: TEST_MANIFEST_SIG.to_owned(),
        };
        assert!(signed.verify(TEST_PUBKEY, "stable").is_ok());
        assert!(matches!(
            signed.verify(TEST_PUBKEY, "ielts-evo-ota-stable"),
            Err(OtaError::Manifest(message)) if message.contains("unexpected signed OTA channel")
        ));
    }

    #[tokio::test(flavor = "current_thread", start_paused = true)]
    async fn fastest_valid_source_leads_and_dead_sources_are_skipped() {
        let transport = signed(
            signed(FakeTransport::default(), "https://gh/", 900),
            "https://cn/",
            50,
        );
        let verified = fetch_manifest(
            Arc::new(transport),
            &config(),
            TEST_PUBKEY,
            "stable",
            Duration::from_secs(10),
        )
        .await
        .unwrap();
        assert_eq!(verified.manifest.app.version, "0.2.0");
        assert_eq!(
            verified.source_order,
            vec!["cn".to_string(), "gh".to_string()]
        );
    }

    #[tokio::test(flavor = "current_thread", start_paused = true)]
    async fn fast_stale_mirror_cannot_hide_a_slow_github_release() {
        // cn answers instantly with 0.2.0; GitHub needs 5 s for 0.3.0.
        let transport = signed(FakeTransport::default(), "https://cn/", 10)
            .route("https://gh/ota.json", 5000, TEST_MANIFEST_NEWER)
            .route(
                "https://gh/ota.json.sig",
                0,
                TEST_MANIFEST_NEWER_SIG.as_bytes(),
            );
        let verified = fetch_manifest(
            Arc::new(transport),
            &config(),
            TEST_PUBKEY,
            "stable",
            Duration::from_secs(10),
        )
        .await
        .unwrap();
        assert_eq!(verified.manifest.app.version, "0.3.0");
        assert_eq!(verified.source_order, vec!["gh".to_string()]);
    }

    #[tokio::test(flavor = "current_thread", start_paused = true)]
    async fn tampered_mirror_is_ignored() {
        let mut bad = TEST_MANIFEST.to_vec();
        bad[20] ^= 1;
        let transport = signed(FakeTransport::default(), "https://gh/", 500)
            .route("https://cn/ota.json", 10, &bad)
            .route("https://cn/ota.json.sig", 0, TEST_MANIFEST_SIG.as_bytes());
        let verified = fetch_manifest(
            Arc::new(transport),
            &config(),
            TEST_PUBKEY,
            "stable",
            Duration::from_secs(10),
        )
        .await
        .unwrap();
        assert_eq!(verified.source_order, vec!["gh".to_string()]);
    }

    #[tokio::test(flavor = "current_thread", start_paused = true)]
    async fn all_sources_down_reports_each_failure() {
        let error = fetch_manifest(
            Arc::new(FakeTransport::default()),
            &config(),
            TEST_PUBKEY,
            "stable",
            Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        match error {
            OtaError::AllSourcesFailed(errors) => assert_eq!(errors.len(), 3),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[tokio::test(flavor = "current_thread", start_paused = true)]
    async fn download_falls_back_past_corrupt_and_dead_sources() {
        let good = b"pack-bytes".to_vec();
        let sha = hex::encode(Sha256::digest(&good));
        let transport = FakeTransport::default()
            .route("https://cn/p.tar.gz", 0, b"pack-bytez")
            .route("https://px/https://gh/p.tar.gz", 0, &good);
        let candidates = config().channel_candidates("p.tar.gz", &["cn".into()]);
        let (bytes, source) =
            download_verified(&transport, &candidates, &sha, good.len() as u64,
                Instant::now() + Duration::from_secs(60), &|_, _| {})
                .await
                .unwrap();
        assert_eq!(bytes, good);
        assert_eq!(source, "px");
        assert_eq!(transport.hits.lock().unwrap().len(), 3);
    }

    #[tokio::test(flavor = "current_thread", start_paused = true)]
    async fn every_source_and_subsequent_pack_shares_one_download_budget() {
        let transport = FakeTransport::default()
            .route("https://gh/p", 6_000, b"bad")
            .route("https://cn/p", 6_000, b"yes")
            .route("https://px/https://gh/p", 0, b"yes");
        let candidates = config().channel_candidates("p", &[]);
        let sha = hex::encode(Sha256::digest(b"yes"));
        let deadline = Instant::now() + Duration::from_secs(10);
        for _ in 0..2 {
            let err = download_verified(&transport, &candidates, &sha, 3, deadline, &|_, _| {})
                .await.unwrap_err();
            assert!(err.to_string().contains("budget exhausted"));
            assert!(Instant::now() >= deadline);
            assert!(Instant::now() <= deadline + Duration::from_millis(10));
        }
        assert_eq!(transport.hits.lock().unwrap().len(), 2);
    }
}
