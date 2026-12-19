#[tokio::test]
async fn an_idle_body_falls_back_to_a_second_local_source() {
    use sha2::{Digest, Sha256};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut request = [0; 1024];
        let (mut stalled, _) = listener.accept().await.unwrap();
        stalled.read(&mut request).await.unwrap();
        stalled.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\ny").await.unwrap();
        // Keep the first response open until fallback has actually occurred.
        let (mut healthy, _) = listener.accept().await.unwrap();
        healthy.read(&mut request).await.unwrap();
        healthy.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nyes").await.unwrap();
        drop(stalled);
    });
    let sources = ["stalled", "healthy"].map(|id| Candidate {
        source_id: id.to_owned(),
        url: format!("http://{address}/{id}"),
    });
    let transport = HttpTransport::with_timeouts(
        Duration::from_secs(30), Duration::from_millis(500),
    ).unwrap();
    let sha = hex::encode(Sha256::digest(b"yes"));
    let progress = Mutex::new(Vec::new());
    let deadline = Instant::now() + Duration::from_secs(5);
    let (body, source) = download_verified(&transport, &sources, &sha, 3, deadline, &|done, _| {
        progress.lock().unwrap().push(done);
    }).await.unwrap();
    server.await.unwrap();
    assert_eq!(source, "healthy");
    assert_eq!(body, b"yes");
    assert!(progress.lock().unwrap().starts_with(&[0, 1, 0]));
}

#[tokio::test]
async fn cancelling_a_stalled_download_drops_the_request_and_preserves_the_bank() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;

    #[derive(Default)]
    struct Stalled {
        started: Notify,
        requests: AtomicUsize,
    }

    #[async_trait]
    impl Transport for Stalled {
        async fn get(&self, _: &str, max: u64, progress: Progress<'_>) -> Result<Vec<u8>, String> {
            self.requests.fetch_add(1, Ordering::Relaxed);
            progress(1, Some(max));
            self.started.notify_one();
            std::future::pending().await
        }
    }

    let temp = tempfile::tempdir().unwrap();
    let db = crate::app::state::test_support::test_db(temp.path());
    let store = ContentStore::new(temp.path().join("content"));
    let old = store.version_dir("reading", 1);
    reading_fixture(&old, 1, &["a"]);
    seed_slot(&db, "reading", &old, ReadingPackImport::Startup).unwrap();
    store.activate("reading", 1, "old").unwrap();
    let before = reading_rows(&db);
    let state = OtaState::default();
    let transfer = state.begin_content().unwrap();
    let transport = Stalled::default();
    let events = Channel::new(|_| Ok(()));
    let download = ContentDownload {
        transfer: &transfer,
        transport: &transport,
        store: &store,
        deadline: Instant::now() + DOWNLOAD_BUDGET,
        events: &events,
    };
    let pack: ContentPack = serde_json::from_value(serde_json::json!({
        "id": "reading", "version": 2, "file": "pack.tar.gz",
        "size": 100, "sha256": "a".repeat(64),
    })).unwrap();
    let sources = SourceConfig::parse(BUNDLED_SOURCES.as_bytes()).unwrap()
        .channel_candidates(&pack.file, &[]);
    tokio::time::timeout(Duration::from_secs(2), async {
        let (outcome, _) = tokio::join!(download.prepare(&pack, &sources), async {
            transport.started.notified().await;
            assert!(state.control_content(&transfer.id, ContentAction::Cancel).unwrap());
        });
        assert!(outcome.is_err());
    }).await.unwrap();
    assert_eq!(transport.requests.load(Ordering::Relaxed), 1);
    assert!(!transfer.advance(ContentPhase::Ready));
    assert_eq!(store.active_version("reading"), Some(1));
    assert_eq!(reading_rows(&db), before);
    assert!(!store.version_dir("reading", 2).exists());
    db.with_conn(|conn| ielts_db::load_verified_reading_payload(conn, "a")).unwrap();
}

#[tokio::test]
async fn only_the_current_ready_transfer_can_switch_and_only_once() {
    let state = OtaState::default();
    let first = state.begin_content().unwrap();
    let previous_id = first.id.clone();
    assert!(state.begin_content().is_err());
    assert!(!state.control_content(&first.id, ContentAction::Install).unwrap());
    assert!(first.advance(ContentPhase::Ready));
    assert!(state.control_content(&first.id, ContentAction::Cancel).unwrap());
    assert!(!first.wait_for_activation(Duration::from_secs(1)).await.unwrap());
    assert!(!state.control_content(&first.id, ContentAction::Install).unwrap());
    drop(first);

    let second = state.begin_content().unwrap();
    assert!(!state.control_content(&previous_id, ContentAction::Cancel).unwrap());
    assert!(second.advance(ContentPhase::Ready));
    assert!(!state.control_content(&previous_id, ContentAction::Install).unwrap());
    assert!(state.control_content(&second.id, ContentAction::Install).unwrap());
    assert!(second.wait_for_activation(Duration::from_secs(1)).await.unwrap());
    assert!(!state.control_content(&second.id, ContentAction::Cancel).unwrap());
    assert!(!state.control_content(&second.id, ContentAction::Install).unwrap());
    drop(second);

    let abandoned = state.begin_content().unwrap();
    assert!(abandoned.advance(ContentPhase::Ready));
    assert!(abandoned.wait_for_activation(Duration::ZERO).await.is_err());
    assert!(!state.control_content(&abandoned.id, ContentAction::Install).unwrap());
}
