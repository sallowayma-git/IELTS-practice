use super::{check_installer_endpoint, select_installer, OtaState};
use ielts_ota::{
    fetch::{fetch_manifest, Progress, Transport},
    manifest::parse_manifest,
    publication_store::PublicationStore,
    sources::SourceConfig,
};
use std::{cell::RefCell, sync::Arc, time::Duration};
use tauri_plugin_updater::UpdaterExt;

fn b_policy() -> AppDecision {
    AppDecision {
        tier: AppTier::Ota,
        current_version: "1.0.0".into(),
        latest_version: "1.2.0".into(),
        forced: false,
    }
}

#[tokio::test]
async fn installer_selection_passes_stale_empty_and_wrong_signature_manifests() {
    let hosts = [
        "stale.example",
        "empty.example",
        "wrong-sig.example",
        "matching.example",
        "unused.example",
    ];
    let endpoints = hosts
        .map(|host| format!("https://{host}/latest.json").parse().unwrap())
        .to_vec();
    let hits = RefCell::new(Vec::new());
    let update = select_installer(
        endpoints,
        |url| {
            let host = url.host_str().unwrap().to_owned();
            hits.borrow_mut().push(host.clone());
            std::future::ready(Ok(match host.as_str() {
                "stale.example" => Some(("1.0.0", "app-a")),
                "empty.example" => None,
                "wrong-sig.example" => Some(("1.2.0", "unbound")),
                "matching.example" => Some(("1.2.0", "app-b")),
                _ => panic!("queried an endpoint after finding the signed installer"),
            }))
        },
        |target| *target,
        &b_policy(),
        &["app-b".into()],
    )
    .await
    .unwrap();
    assert_eq!(update, ("1.2.0", "app-b"));
    assert_eq!(*hits.borrow(), hosts[..4]);
}

#[tokio::test]
async fn lagging_installer_manifest_surfaces_a_retry_for_the_signed_version() {
    let error = select_installer(
        vec!["https://stale.example/latest.json".parse().unwrap()],
        |_| std::future::ready(Ok(Some(("1.1.0", "app-a")))),
        |target| *target,
        &b_policy(),
        &["app-b".into()],
    )
    .await
    .unwrap_err();
    assert!(error.contains("1.2.0") && error.contains("稍后重试"));
}

#[tokio::test]
async fn signed_updater_bytes_select_the_appimage_after_skipping_a_mismatched_source() {
    exercise_appimage_selection(|signed_digest, _| signed_digest.to_owned())
        .await
        .unwrap();
}

#[tokio::test]
async fn appimage_fixture_reports_an_incorrect_first_source_selection() {
    use sha2::{Digest, Sha256};

    // Treat the first response as authorized to reproduce a wrong selection.
    let error = exercise_appimage_selection(|_, first_response| {
        hex::encode(Sha256::digest(first_response))
    })
    .await
    .unwrap_err();
    assert_eq!(
        error,
        concat!(
            "expected installer https://updates.example.invalid/Atlas_1.2.0_amd64.AppImage, ",
            "selected https://updates.example.invalid/Atlas_1.2.0_amd64.deb",
        ),
    );
}

async fn exercise_appimage_selection(
    select_digest: impl FnOnce(&str, &[u8]) -> String,
) -> Result<(), String> {
    use ielts_ota::signature::verify_signature;
    use tauri::test::{mock_builder, mock_context, noop_assets};

    let pubkey = include_str!("fixtures/ota-updater/test.pub");
    let signed_policy = include_bytes!("fixtures/ota-updater/ota.json");
    let signed_latest = include_bytes!("fixtures/ota-updater/latest.json");
    let signature = include_str!("fixtures/ota-updater/ota.json.sig");
    verify_signature(signed_policy, signature, pubkey).unwrap();
    let channel = parse_manifest(signed_policy).unwrap();
    let expected_digest = channel.updater_sha256().unwrap();
    let policy = decide_app(&semver::Version::new(1, 0, 0), &channel.app);
    let mut other_latest: serde_json::Value = serde_json::from_slice(signed_latest).unwrap();
    let appimage = other_latest["platforms"]["linux-x86_64-appimage"].clone();
    let deb = other_latest["platforms"]["linux-x86_64-deb"].clone();
    verify_signature(
        b"Inert AppImage test payload",
        appimage["signature"].as_str().unwrap(),
        pubkey,
    ).unwrap();
    verify_signature(
        b"Inert DEB test payload",
        deb["signature"].as_str().unwrap(),
        pubkey,
    ).unwrap();
    assert!(require_install_target(
        &policy,
        &channel.app.installer_signatures,
        "1.2.0",
        deb["signature"].as_str().unwrap(),
    ).is_ok());
    other_latest["platforms"]["linux-x86_64-appimage"] = deb;
    let mismatched = serde_json::to_vec(&other_latest).unwrap();
    let expected_digest = select_digest(expected_digest, &mismatched);

    let mut context = mock_context(noop_assets());
    context.config_mut().plugins.0.insert(
        "updater".into(),
        json!({"pubkey": pubkey, "dangerousInsecureTransportProtocol": true}),
    );
    let app = mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().target("linux-x86_64-appimage").build())
        .build(context)
        .unwrap();
    let (selection, responses_served) = with_updater_fixture(
        [
            ("/mismatched/latest.json", &mismatched),
            ("/mirror/latest.json", signed_latest),
        ],
        |urls| {
            select_installer(
                urls,
                |url| {
                    check_installer_endpoint(app.updater_builder().no_proxy(), url, &expected_digest)
                },
                |update| (&update.version, &update.signature),
                &policy,
                &channel.app.installer_signatures,
            )
        },
    )
    .await;
    let update = selection?;
    let expected_url = appimage["url"].as_str().unwrap();
    if update.download_url.as_str() != expected_url {
        return Err(format!(
            "expected installer {expected_url}, selected {}",
            update.download_url
        ));
    }
    assert_eq!(update.signature, appimage["signature"].as_str().unwrap());
    assert_eq!(responses_served, 2, "expected a request to each update source");
    update.verify_download(b"Inert AppImage test payload").unwrap();
    assert!(update.verify_download(b"Inert DEB test payload").is_err());
    // A mirror that ignores Range must still work through the signed whole-file path.
    let cache = tempfile::tempdir().unwrap();
    let progress = tauri::ipc::Channel::new(|_| Ok(()));
    let mut update = update;
    let (bytes, requests) = with_updater_fixture(
        [("/wrong", b"Inert DEB test payload"), ("/correct", b"Inert AppImage test payload")],
        |urls| super::download_installer(&mut update, urls, None, cache.path(), &progress),
    ).await;
    assert_eq!(requests, 2);
    assert_eq!(bytes.unwrap(), b"Inert AppImage test payload");
    Ok(())
}

async fn with_updater_fixture<T, F>(
    responses: [(&str, &[u8]); 2],
    run: impl FnOnce(Vec<tauri::Url>) -> F,
) -> (T, usize)
where
    F: std::future::Future<Output = T>,
{
    use std::cell::Cell;
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let urls = responses
        .iter()
        .map(|(path, _)| format!("http://{address}{path}").parse().unwrap())
        .collect();
    let responses_served = Cell::new(0);
    let serve = async {
        for (path, body) in responses {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut line = String::new();
            reader.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), format!("GET {path} HTTP/1.1"));
            while line != "\r\n" {
                line.clear();
                assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
            }
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len(),
            );
            stream.write_all(headers.as_bytes()).await.unwrap();
            stream.write_all(body).await.unwrap();
            responses_served.set(responses_served.get() + 1);
        }
    };

    let selection = tokio::time::timeout(Duration::from_secs(5), async {
        let client = run(urls);
        tokio::pin!(client);
        // Dropping the server future cancels accept or socket I/O if the client finishes early.
        tokio::select! {
            result = &mut client => result,
            () = serve => client.await,
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "updater fixture timed out after serving {} requests",
            responses_served.get()
        )
    });
    (selection, responses_served.get())
}

struct SignedFixture {
    body: String,
    signature: String,
}

#[async_trait::async_trait]
impl Transport for SignedFixture {
    async fn get(
        &self,
        url: &str,
        max_bytes: u64,
        _progress: Progress<'_>,
    ) -> Result<Vec<u8>, String> {
        let response = match url {
            "https://fixtures.example.invalid/ota.json" => &self.body,
            "https://fixtures.example.invalid/ota.json.sig" => &self.signature,
            _ => return Err(format!("unexpected fixture URL {url}")),
        };
        assert!(response.len() as u64 <= max_bytes);
        Ok(response.as_bytes().to_vec())
    }
}

async fn refresh_signed_fixture(
    state: &OtaState,
    store: &PublicationStore,
    name: &str,
) -> Result<OtaStatus, String> {
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/ota-updater/publications.json")).unwrap();
    let pubkey = fixtures["pubkey"].as_str().unwrap();
    let fixture = &fixtures[name];
    let transport = Arc::new(SignedFixture {
        body: fixture[0].as_str().unwrap().to_owned(),
        signature: fixture[1].as_str().unwrap().to_owned(),
    });
    let config = SourceConfig::parse(br#"{
        "canonical": "https://fixtures.example.invalid/{file}",
        "manifestFile": "ota.json",
        "updaterFile": "latest.json",
        "sources": [{"id": "fixture", "label": "Fixture", "template": "https://fixtures.example.invalid/{file}"}]
    }"#).unwrap();
    let verified = fetch_manifest(transport, &config, pubkey, "stable", Duration::from_secs(1))
        .await
        .unwrap();
    let manifest = &verified.manifest;
    let current = semver::Version::new(1, 0, 0);
    let status = OtaStatus {
        configured: true,
        current_version: current.to_string(),
        app: Some(decide_app(&current, &manifest.app)),
        installer_signatures: manifest.app.installer_signatures.clone(),
        installer_chunks: manifest.app.installer_chunks.clone(),
        updater_sha256: manifest.updater_sha256().map(str::to_owned),
        prepared_version: None,
        notes: None,
        download_pages: Vec::new(),
        content: Vec::new(),
        source: None,
        message: String::new(),
    };
    state.remember(store, pubkey, verified)?;
    Ok(status)
}

#[tokio::test]
async fn an_older_signed_policy_preserves_the_staged_file_and_blocks_apply_until_a_retry() {
    let root = tempfile::tempdir().unwrap();
    let store = PublicationStore::new(root.path());
    let ota = OtaState::default();
    refresh_signed_fixture(&ota, &store, "old").await.unwrap();
    refresh_signed_fixture(&ota, &store, "offered").await.unwrap();
    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path().to_owned();
    let mut pending = Some(file);
    let staged_target: fn(&tempfile::NamedTempFile) -> (&str, &str, &str) =
        |_| ("1.2.0", "app-b", FIXTURE_DIGEST);

    for fixture in ["old", "stale_installer_release", "same_sequence_conflict"] {
        let refreshed = refresh_signed_fixture(&ota, &store, fixture).await;
        assert!(reconcile_prepared(&mut pending, refreshed, staged_target).is_err());
        assert!(path.exists());
    }

    let refreshed = refresh_signed_fixture(&ota, &store, "offered").await;
    let status = reconcile_prepared(&mut pending, refreshed, staged_target).unwrap();
    assert_eq!(status.prepared_version.as_deref(), Some("1.2.0"));
    apply_prepared(&mut pending, |_| Ok(())).unwrap();
    assert!(!path.exists());
}

#[tokio::test]
async fn a_newer_signed_policy_retires_an_unauthorized_file_and_cannot_be_replayed_back() {
    for fixture in ["withdrawal", "replacement", "reinstall", "next_release"] {
        let root = tempfile::tempdir().unwrap();
        let store = PublicationStore::new(root.path());
        let ota = OtaState::default();
        refresh_signed_fixture(&ota, &store, "offered").await.unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_owned();
        let mut pending = Some(file);
        let refreshed = refresh_signed_fixture(&ota, &store, fixture).await;
        let status = reconcile_prepared(&mut pending, refreshed, |_| {
            ("1.2.0", "app-b", FIXTURE_DIGEST)
        }).unwrap();
        assert!(status.prepared_version.is_none());
        assert!(!path.exists());

        drop(ota);
        drop(store);
        let restarted = OtaState::default();
        let reopened = PublicationStore::new(root.path());
        assert!(refresh_signed_fixture(&restarted, &reopened, "offered").await.is_err());
    }
}

#[tokio::test]
async fn content_publication_preserves_the_staged_installer_until_its_manifest_changes() {
    let root = tempfile::tempdir().unwrap();
    let store = PublicationStore::new(root.path());
    let ota = OtaState::default();
    let mut pending = Some(("1.2.0", "app-b", FIXTURE_DIGEST));
    refresh_signed_fixture(&ota, &store, "offered").await.unwrap();
    let content_refresh = refresh_signed_fixture(&ota, &store, "content").await;
    let status = reconcile_prepared(&mut pending, content_refresh, |target| *target).unwrap();
    assert_eq!(status.prepared_version.as_deref(), Some("1.2.0"));

    let metadata_refresh = refresh_signed_fixture(&ota, &store, "metadata").await;
    let status = reconcile_prepared(&mut pending, metadata_refresh, |target| *target).unwrap();
    assert!(status.prepared_version.is_none());
    assert!(pending.is_none());
}
