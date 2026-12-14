use std::sync::Mutex;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const BODY: &[u8] = b"abcdefghijk";

fn plan() -> InstallerChunks {
    InstallerChunks {
        signature: "signature".into(),
        size: BODY.len() as u64,
        sha256: sha256(BODY),
        chunk_size: 4,
        chunk_hashes: BODY.chunks(4).map(sha256).collect(),
    }
}

// A loopback mirror with scripted responses. Clients in production always use HTTPS.
async fn server(
    responses: Vec<(&'static str, &'static str)>,
) -> (String, tokio::task::JoinHandle<Vec<String>>) {
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/app", socket.local_addr().unwrap());
    let handle = tokio::spawn(async move {
        let mut ranges = Vec::new();
        for (headers, body) in responses {
            let (conn, _) = socket.accept().await.unwrap();
            let mut reader = BufReader::new(conn);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                    break;
                }
                if let Some(range) = line.to_lowercase().strip_prefix("range: ") {
                    ranges.push(range.trim().to_owned());
                }
            }
            let response = format!(
                "HTTP/1.1 {headers}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            reader
                .get_mut()
                .write_all(response.as_bytes())
                .await
                .unwrap();
        }
        ranges
    });
    (url, handle)
}

const FIRST: &str = "206 Partial Content\r\nContent-Range: bytes 0-3/11";
const SECOND: &str = "206 Partial Content\r\nContent-Range: bytes 4-7/11";
const LAST: &str = "206 Partial Content\r\nContent-Range: bytes 8-10/11";

fn local() -> Client {
    Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap()
}

#[tokio::test]
async fn parallel_ranges_do_not_overlap_and_progress_counts_verified_bytes() {
    let cache = tempfile::tempdir().unwrap();
    let (a, ra) = server(vec![(FIRST, "abcd")]).await;
    let (b, rb) = server(vec![(SECOND, "efgh")]).await;
    let (c, rc) = server(vec![(LAST, "ijk")]).await;
    let progress = Mutex::new(Vec::new());
    let result = transfer(local(), vec![a, b, c], &plan(), cache.path(), |n| {
        progress.lock().unwrap().push(n)
    })
    .await
    .unwrap();
    assert_eq!(result, BODY);
    assert_eq!(ra.await.unwrap(), ["bytes=0-3"]);
    assert_eq!(rb.await.unwrap(), ["bytes=4-7"]);
    assert_eq!(rc.await.unwrap(), ["bytes=8-10"]);
    let values = progress.into_inner().unwrap();
    assert_eq!(values.len(), 4);
    assert!(values.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(values.last(), Some(&11));
}

#[tokio::test]
async fn cancelling_a_stalled_download_leaves_only_the_completed_range() {
    let cache = tempfile::tempdir().unwrap();
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/app", socket.local_addr().unwrap());
    let dir = cache.path().to_owned();
    let task =
        tokio::spawn(async move { transfer(local(), vec![url], &plan(), &dir, |_| {}).await });
    let (mut conn, _) = tokio::time::timeout(Duration::from_secs(5), socket.accept())
        .await
        .unwrap()
        .unwrap();
    let mut request = String::new();
    BufReader::new(&mut conn)
        .read_line(&mut request)
        .await
        .unwrap();
    let response =
        format!("HTTP/1.1 {FIRST}\r\nConnection: close\r\nContent-Length: 4\r\n\r\nabcd");
    conn.write_all(response.as_bytes()).await.unwrap();
    let (_stalled, _) = tokio::time::timeout(Duration::from_secs(5), socket.accept())
        .await
        .unwrap()
        .unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    let (source, requests) = server(vec![(SECOND, "efgh"), (LAST, "ijk")]).await;
    let resumed = transfer(local(), vec![source], &plan(), cache.path(), |_| {})
        .await
        .unwrap();
    assert_eq!(resumed, BODY);
    assert_eq!(requests.await.unwrap(), ["bytes=4-7", "bytes=8-10"]);
}

#[tokio::test]
async fn failed_mirrors_release_their_ranges_and_cached_chunks_are_rechecked() {
    let cache = tempfile::tempdir().unwrap();
    let (a, _) = server(vec![(FIRST, "abcd"), ("200 OK", "abcdefghijk")]).await;
    assert!(transfer(local(), vec![a], &plan(), cache.path(), |_| {})
        .await
        .is_err());
    let (b, rb) = server(vec![(SECOND, "efgh"), (LAST, "ijk")]).await;
    assert_eq!(
        transfer(local(), vec![b], &plan(), cache.path(), |_| {})
            .await
            .unwrap(),
        BODY
    );
    assert_eq!(rb.await.unwrap(), ["bytes=4-7", "bytes=8-10"]);
    let dir = cache.path().join(plan().sha256);
    fs::write(dir.join("1.part"), b"xxxx").unwrap();
    let (bad, _) = server(vec![(SECOND, "xxxx")]).await;
    let (wrong, _) = server(vec![(FIRST, "efgh")]).await;
    let (good, rg) = server(vec![(SECOND, "efgh")]).await;
    let result = transfer(
        local(),
        vec![bad, wrong, good],
        &plan(),
        cache.path(),
        |_| {},
    )
    .await
    .unwrap();
    assert_eq!(result, BODY);
    assert_eq!(rg.await.unwrap(), ["bytes=4-7"]);
    assert_eq!(
        download(vec![], &plan(), cache.path(), |_| {})
            .await
            .unwrap(),
        BODY
    );
    let mut mismatch = plan();
    mismatch.sha256 = "a".repeat(64);
    fs::rename(dir, cache.path().join(&mismatch.sha256)).unwrap();
    let error = download(vec![], &mismatch, cache.path(), |_| {})
        .await
        .unwrap_err();
    assert!(error.contains("SHA-256"));
}

#[test]
fn slow_mirrors_are_reserved_until_faster_sources_fail() {
    let mut sources: Vec<_> = [Some(100), Some(15), Some(30), None]
        .into_iter()
        .map(|rate| Source {
            url: String::new(),
            rate,
            busy: false,
        })
        .collect();
    assert_eq!(pick(&sources, 100), Some(3));
    sources[3].rate = Some(0);
    assert_eq!(pick(&sources, 100), Some(0));
    sources[0].busy = true;
    assert_eq!(pick(&sources, 100), Some(2));
    sources[2].busy = true;
    assert_eq!(pick(&sources, 100), None);
    sources[0].rate = Some(0);
    assert_eq!(pick(&sources, 30), Some(1));
}

#[test]
fn pruning_only_removes_old_download_parts() {
    let cache = tempfile::tempdir().unwrap();
    let dir = cache.path().join(plan().sha256);
    fs::create_dir(&dir).unwrap();
    for path in [
        dir.join("5.part"),
        dir.join("other.db"),
        cache.path().join("2.part"),
    ] {
        let file = fs::File::create(path).unwrap();
        file.set_modified(std::time::SystemTime::now() - RETENTION - Duration::from_secs(10))
            .unwrap();
    }
    fs::write(dir.join("3.part"), b"recent").unwrap();
    prune(cache.path());
    assert!(!dir.join("5.part").exists());
    assert!(dir.join("3.part").exists());
    assert!(dir.join("other.db").exists());
    assert!(cache.path().join("2.part").exists());
}
