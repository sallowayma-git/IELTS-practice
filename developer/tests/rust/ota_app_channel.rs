use super::{check_installer_endpoint, select_installer, OtaState};
use ielts_ota::{fetch::VerifiedManifest, manifest::parse_manifest};
use std::cell::RefCell;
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

fn refresh_signed_fixture(
    state: &OtaState,
    sequence: u64,
    version: &str,
    signature: &str,
    min_ota: &str,
) -> Result<OtaStatus, String> {
    // The network verifier has its own signed-byte tests. Model its output
    // here to drive the same policy cache and reconciliation as the commands.
    let manifest = parse_manifest(
        json!({
            "schemaVersion": 1,
            "channel": "stable",
            "publication": {"sequence": sequence, "updaterSha256": FIXTURE_DIGEST},
            "app": {
                "version": version,
                "installerSignatures": [signature],
                "minOtaVersion": min_ota,
            },
        })
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let current = semver::Version::new(1, 0, 0);
    let status = OtaStatus {
        configured: true,
        current_version: current.to_string(),
        app: Some(decide_app(&current, &manifest.app)),
        installer_signatures: manifest.app.installer_signatures.clone(),
        updater_sha256: manifest.updater_sha256().map(str::to_owned),
        prepared_version: None,
        notes: None,
        download_pages: Vec::new(),
        content: Vec::new(),
        source: None,
        message: String::new(),
    };
    state.remember(VerifiedManifest {
        manifest,
        source_order: Vec::new(),
    })?;
    Ok(status)
}

#[test]
fn an_older_signed_policy_preserves_the_staged_file_and_blocks_apply_until_a_retry() {
    let ota = OtaState::default();
    refresh_signed_fixture(&ota, 10, "1.1.0", "app-a", "1.0.0").unwrap();
    refresh_signed_fixture(&ota, 11, "1.2.0", "app-b", "1.0.0").unwrap();
    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path().to_owned();
    let mut pending = Some(file);
    let staged_target: fn(&tempfile::NamedTempFile) -> (&str, &str, &str) =
        |_| ("1.2.0", "app-b", FIXTURE_DIGEST);

    for (sequence, version, signature) in [
        (10, "1.1.0", "app-a"),
        (10, "1.2.0", "app-b"),
        (11, "1.2.0", "conflicting"),
    ] {
        let refreshed = refresh_signed_fixture(&ota, sequence, version, signature, "1.0.0");
        assert!(reconcile_prepared(&mut pending, refreshed, staged_target).is_err());
        assert!(path.exists());
    }

    let refreshed = refresh_signed_fixture(&ota, 11, "1.2.0", "app-b", "1.0.0");
    let status = reconcile_prepared(&mut pending, refreshed, staged_target).unwrap();
    assert_eq!(status.prepared_version.as_deref(), Some("1.2.0"));
    apply_prepared(&mut pending, |_| Ok(())).unwrap();
    assert!(!path.exists());
}

#[test]
fn a_newer_signed_policy_retires_an_unauthorized_file_and_cannot_be_replayed_back() {
    for (version, signature, min_ota) in [
        ("1.0.0", "app-a", "1.0.0"),       // withdrawal
        ("1.2.0", "replacement", "1.0.0"), // signature change
        ("1.2.0", "app-b", "1.1.0"),       // new reinstall floor
        ("1.3.0", "app-c", "1.0.0"),       // next release
    ] {
        let ota = OtaState::default();
        refresh_signed_fixture(&ota, 11, "1.2.0", "app-b", "1.0.0").unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_owned();
        let mut pending = Some(file);
        let refreshed = refresh_signed_fixture(&ota, 12, version, signature, min_ota);
        let status = reconcile_prepared(&mut pending, refreshed, |_| {
            ("1.2.0", "app-b", FIXTURE_DIGEST)
        }).unwrap();
        assert!(status.prepared_version.is_none());
        assert!(!path.exists());
        assert!(refresh_signed_fixture(&ota, 11, "1.2.0", "app-b", "1.0.0").is_err());
    }
}

#[test]
fn content_publication_preserves_the_staged_installer_until_its_manifest_changes() {
    let ota = OtaState::default();
    let mut pending = Some(("1.2.0", "app-b", FIXTURE_DIGEST));
    refresh_signed_fixture(&ota, 11, "1.2.0", "app-b", "1.0.0").unwrap();
    let content_refresh = refresh_signed_fixture(&ota, 12, "1.2.0", "app-b", "1.0.0");
    let status = reconcile_prepared(&mut pending, content_refresh, |target| *target).unwrap();
    assert_eq!(status.prepared_version.as_deref(), Some("1.2.0"));

    let mut metadata_refresh = refresh_signed_fixture(&ota, 13, "1.2.0", "app-b", "1.0.0").unwrap();
    metadata_refresh.updater_sha256 = Some("b".repeat(64));
    let status = reconcile_prepared(&mut pending, Ok(metadata_refresh), |target| *target).unwrap();
    assert!(status.prepared_version.is_none());
    assert!(pending.is_none());
}
