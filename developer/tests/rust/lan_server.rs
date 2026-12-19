use std::time::Duration;

use serde_json::{json, Value};

use crate::lan::{auth::lock, routes, status};
use super::support::{boot, ends, read_until, AUDIO};

fn body_json(text: &str) -> Value {
    serde_json::from_str(text.trim_start()).unwrap()
}

#[tokio::test]
async fn pairing_succeeds_once_with_a_hardened_cookie() {
    let mut rig = boot().await;
    let wrong = rig.post("/__lan/pair", json!({ "secret": "invalid" }), None).await;
    assert_eq!(wrong.status(), 401);
    assert_eq!(wrong.json::<Value>().await.unwrap()["error"]["code"], "lan.pair-invalid");

    let response = rig.approve(rig.code()).await;
    assert_eq!(response.status(), 200);
    let cookie = response.headers()["set-cookie"].to_str().unwrap().to_owned();
    for part in ["HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(cookie.contains(part), "{cookie}");
    }
    let busy = rig.post("/__lan/pair", json!({ "secret": rig.token() }), None).await;
    assert_eq!(busy.status(), 409);
    assert_eq!(busy.json::<Value>().await.unwrap()["error"]["code"], "lan.busy");
    rig.stop().await;
}

#[tokio::test]
async fn pending_pair_has_no_session_and_a_veto_or_disconnect_frees_the_slot() {
    let mut rig = boot().await;
    let shared = &rig.running.as_ref().unwrap().shared;
    for disconnect in [false, true] {
        let tablet = rig.post("/__lan/pair", json!({ "secret": rig.code() }), None);
        let desktop = async {
            let id = rig.pending_pair().await;
            let state = status::snapshot(shared);
            assert_eq!(state.pending_pair_id.as_deref(), Some(id.as_str()));
            assert!(state.device.is_none() && state.pairing_code.is_none());
            let busy = rig.post("/__lan/pair", json!({ "secret": rig.token() }), None).await;
            assert_eq!(busy.status(), 409);
            let denied = rig.post("/__lan/invoke", json!({ "cmd": "echo" }), Some(&id)).await;
            assert_eq!(denied.status(), 401);
            assert_eq!(rig.get("/__lan/shim.js", Some(&id)).send().await.unwrap().status(), 401);
            assert_eq!(rig.host.call_count(), 0);
            if disconnect {
                shared.revoke();
            } else {
                lock(&shared.auth).resolve_pair(&id, false);
            }
        };
        let (response, ()) = tokio::join!(tablet, desktop);
        assert_eq!(response.status(), 412);
        assert!(!response.headers().contains_key("set-cookie"));
        assert_eq!(response.json::<Value>().await.unwrap()["error"]["code"], "lan.desktop-not-ready");
        assert!(lock(&shared.auth).pending_id().is_none());
        assert!(lock(&shared.auth).session().is_none());
    }
    assert_eq!(rig.approve(rig.code()).await.status(), 200);
    rig.stop().await;
}

#[tokio::test]
async fn a_timed_out_or_cancelled_http_request_cannot_be_approved_later() {
    let mut rig = boot().await;
    let shared = &rig.running.as_ref().unwrap().shared;
    for abandon in [false, true] {
        let code = rig.code();
        let request = lock(&shared.auth).pair(&code, std::time::Instant::now()).unwrap();
        let id = request.id.clone();
        if abandon {
            let wait = routes::wait_for_desktop(shared, request, "iPad", Duration::from_secs(30));
            tokio::select! {
                biased;
                _ = wait => panic!("granted without a desktop decision"),
                _ = tokio::task::yield_now() => {}
            }
        } else {
            let response = routes::wait_for_desktop(shared, request, "iPad", Duration::ZERO).await;
            assert_eq!(response.status(), 412);
            assert!(!response.headers().contains_key("set-cookie"));
        }
        let mut auth = lock(&shared.auth);
        assert!(auth.pending_id().is_none());
        auth.resolve_pair(&id, true);
        assert!(auth.session().is_none());
    }
    assert_eq!(rig.approve(rig.code()).await.status(), 200);
    rig.stop().await;
}

#[tokio::test]
async fn the_qr_token_pairs_too() {
    let mut rig = boot().await;
    let response = rig.approve(rig.token()).await;
    assert_eq!(response.status(), 200);
    rig.stop().await;
}

#[tokio::test]
async fn five_wrong_attempts_lock_then_rotate_the_secrets() {
    let mut rig = boot().await;
    let (code, token) = (rig.code(), rig.token());
    for _ in 0..4 {
        assert_eq!(rig.post("/__lan/pair", json!({ "secret": "nope" }), None).await.status(), 401);
    }
    let locked = rig.post("/__lan/pair", json!({ "secret": "nope" }), None).await;
    assert_eq!(locked.status(), 429);
    assert_eq!(locked.json::<Value>().await.unwrap()["error"]["code"], "lan.pair-locked");
    assert_eq!(rig.post("/__lan/pair", json!({ "secret": code }), None).await.status(), 429);

    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_ne!(rig.code(), code, "the timer rotates without another request");
    assert_ne!(rig.token(), token);
    assert_eq!(rig.post("/__lan/pair", json!({ "secret": code }), None).await.status(), 401);
    assert_eq!(rig.approve(rig.code()).await.status(), 200);
    rig.stop().await;
}

#[tokio::test]
async fn nothing_but_the_pairing_page_works_without_a_session() {
    let mut rig = boot().await;
    let root = rig.get("/", None).send().await.unwrap();
    assert_eq!((root.status().as_u16(), root.headers()["location"].to_str().unwrap()), (302, "/pair"));
    for path in ["/__lan/shim.js", "/__lan/events", "/__lan/audio/a%20b", "/app.js"] {
        let response = rig.get(path, None).send().await.unwrap();
        assert_eq!(response.status(), 401, "{path}");
        assert_eq!(response.json::<Value>().await.unwrap()["error"]["code"], "lan.session-lost");
    }
    let invoke = rig.post("/__lan/invoke", json!({ "cmd": "echo", "args": {} }), Some("forged")).await;
    assert_eq!(invoke.status(), 401);
    for path in ["/pair", "/__lan/pair.js", "/__lan/pair.css"] {
        assert_eq!(rig.get(path, None).send().await.unwrap().status(), 200, "{path}");
    }
    rig.stop().await;
}

#[tokio::test]
async fn a_paired_browser_skips_the_pairing_page_and_private_pages_are_not_cached() {
    let mut rig = boot().await;
    let cookie = rig.pair().await;
    let page = rig.get("/pair", Some(&cookie)).send().await.unwrap();
    assert_eq!((page.status().as_u16(), page.headers()["location"].to_str().unwrap()), (302, "/"));
    for path in ["/", "/__lan/shim.js"] {
        let response = rig.get(path, Some(&cookie)).send().await.unwrap();
        assert_eq!(response.headers()["cache-control"], "no-store", "{path}");
        if path == "/__lan/shim.js" {
            let zone = json!(iana_time_zone::get_timezone().ok());
            assert!(response.text().await.unwrap().contains(&format!("window.__LAN_TIME_ZONE__ = {zone};")));
        }
    }
    assert_eq!(rig.get("/pair", None).send().await.unwrap().headers()["cache-control"], "no-store");
    rig.stop().await;
}

#[tokio::test]
async fn foreign_hosts_and_origins_are_refused() {
    let mut rig = boot().await;
    let port = rig.port;
    for host in [format!("evil.example:{port}"), format!("127.0.0.1:{}", port.wrapping_add(1)), "127.0.0.1".into()] {
        let response = rig.get("/pair", None).header("host", &host).send().await.unwrap();
        assert_eq!(response.status(), 400, "{host}");
    }
    let local = rig.get("/pair", None).header("host", format!("localhost:{port}")).send().await.unwrap();
    assert_eq!(local.status(), 200);

    let url = format!("{}/__lan/pair", rig.base);
    let secret = json!({ "secret": "nope" });
    let cross = rig.client.post(&url).header("origin", "http://evil.example").json(&secret).send().await.unwrap();
    assert_eq!(cross.status(), 403);
    let same = rig.client.post(&url).header("origin", &rig.base).json(&secret).send().await.unwrap();
    assert_eq!(same.status(), 401);
    let form = rig.client.post(&url).header("content-type", "text/plain").body(secret.to_string()).send().await.unwrap();
    assert_eq!(form.status(), 415);
    rig.stop().await;
}

#[tokio::test]
async fn invoke_round_trips_and_refuses_what_is_not_allowed() {
    let mut rig = boot().await;
    let cookie = rig.pair().await;
    let ok = rig.post("/__lan/invoke", json!({ "cmd": "echo", "args": { "n": 2 } }), Some(&cookie)).await;
    assert_eq!(ok.status(), 200);
    assert_eq!(body_json(&ok.text().await.unwrap()), json!({ "ok": true, "value": { "n": 2 } }));

    let err = rig.post("/__lan/invoke", json!({ "cmd": "fail" }), Some(&cookie)).await;
    assert_eq!(body_json(&err.text().await.unwrap())["error"]["code"], "x.failed");

    let before = rig.host.call_count();
    for cmd in ["lan_stop", "lan_resolve_pair", "plugin:event|listen", "ai_upsert_config"] {
        let denied = rig.post("/__lan/invoke", json!({ "cmd": cmd, "args": {} }), Some(&cookie)).await;
        assert_eq!(denied.status(), 200);
        let reply = body_json(&denied.text().await.unwrap());
        assert_eq!(reply["error"]["code"], "lan.forbidden", "{cmd}");
        assert_eq!(reply["error"]["message"], "该功能请在电脑端使用");
    }
    assert_eq!(rig.host.call_count(), before);
    let bad = rig.client.post(format!("{}/__lan/invoke", rig.base)).header("cookie", format!("lan_session={cookie}"))
        .header("content-type", "application/json").body("{").send().await.unwrap();
    assert_eq!(bad.status(), 400);
    rig.stop().await;
}

#[tokio::test]
async fn a_command_outlives_a_dropped_connection() {
    let mut rig = boot().await;
    let cookie = rig.pair().await;
    let call = rig.client.post(format!("{}/__lan/invoke", rig.base))
        .header("cookie", format!("lan_session={cookie}")).json(&json!({ "cmd": "slow" }))
        .timeout(Duration::from_millis(50)).send().await;
    drop(call);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(rig.host.call_count(), 1);
    rig.stop().await;
}

#[tokio::test]
async fn channel_output_arrives_on_the_event_stream() {
    let mut rig = boot().await;
    let cookie = rig.pair().await;
    let reply = rig.post("/__lan/invoke", json!({ "cmd": "stream", "args": { "onEvent": "__CHANNEL__:3999999999" } }), Some(&cookie)).await;
    assert_eq!(body_json(&reply.text().await.unwrap())["ok"], true);
    // The stream opens after the output was produced; the whole buffer is replayed.
    let mut events = rig.get("/__lan/events", Some(&cookie)).send().await.unwrap();
    let seen = read_until(&mut events, "3999999999").await;
    assert!(seen.contains(r#""type":"channel""#) && seen.contains(r#""message":{"step":1}"#), "{seen}");
    rig.stop().await;
}

#[tokio::test]
async fn the_event_stream_resumes_and_a_new_stream_replaces_the_old() {
    let mut rig = boot().await;
    let cookie = rig.pair().await;
    let hub = rig.hub();
    for n in 1..=3 {
        hub.push(json!({ "type": "event", "event": "daily-journal-updated", "payload": n }).to_string());
    }
    let ids = |text: &str| text.lines().filter_map(|l| l.strip_prefix("id: ")).map(str::to_owned).collect::<Vec<_>>();

    let mut first = rig.get("/__lan/events", Some(&cookie)).send().await.unwrap();
    assert_eq!(first.headers()["content-type"], "text/event-stream");
    assert_eq!(ids(&read_until(&mut first, "id: 3").await), ["1", "2", "3"]);

    let mut by_header = rig.get("/__lan/events", Some(&cookie)).header("last-event-id", "2").send().await.unwrap();
    assert_eq!(ids(&read_until(&mut by_header, "id: 3").await), ["3"]);
    assert!(ends(&mut first).await, "the replaced stream is closed");

    let mut by_query = rig.get("/__lan/events?after=1", Some(&cookie)).send().await.unwrap();
    assert_eq!(ids(&read_until(&mut by_query, "id: 3").await), ["2", "3"]);

    hub.push(json!({ "type": "event", "event": "weekly-journal-updated", "payload": null }).to_string());
    assert!(read_until(&mut by_query, "id: 4").await.contains("weekly-journal-updated"));
    assert!(rig.hub().online());
    rig.stop().await;
}

#[tokio::test]
async fn desktop_events_are_forwarded_to_the_tablet() {
    let mut rig = boot().await;
    let cookie = rig.pair().await;
    let mut events = rig.get("/__lan/events", Some(&cookie)).send().await.unwrap();
    rig.host.emit("daily-journal-updated", json!({ "day": "2026-12-14" }));
    let seen = read_until(&mut events, "2026-12-14").await;
    assert!(seen.contains(r#""event":"daily-journal-updated""#), "{seen}");
    rig.stop().await;
    assert_eq!(rig.host.listening(), 0, "stop unlistens");
}

#[tokio::test]
async fn disconnect_sends_revoked_closes_the_stream_and_frees_the_slot() {
    let mut rig = boot().await;
    let cookie = rig.pair().await;
    let mut events = rig.get("/__lan/events", Some(&cookie)).send().await.unwrap();
    let before = rig.host.states.load(std::sync::atomic::Ordering::SeqCst);
    rig.running.as_ref().unwrap().shared.revoke();
    assert!(read_until(&mut events, r#""type":"revoked""#).await.contains("revoked"));
    assert!(ends(&mut events).await);
    assert!(rig.host.states.load(std::sync::atomic::Ordering::SeqCst) > before);

    let after = rig.post("/__lan/invoke", json!({ "cmd": "echo" }), Some(&cookie)).await;
    assert_eq!(after.status(), 401);
    assert_eq!(rig.approve(rig.code()).await.status(), 200);
    rig.stop().await;
}

#[tokio::test]
async fn stop_ends_open_streams_and_releases_the_port() {
    let mut rig = boot().await;
    let cookie = rig.pair().await;
    let mut events = rig.get("/__lan/events", Some(&cookie)).send().await.unwrap();
    read_until(&mut events, "retry").await;
    rig.stop().await;
    assert!(ends(&mut events).await);
    let rebound = tokio::net::TcpListener::bind(("0.0.0.0", rig.port)).await;
    assert!(rebound.is_ok(), "the port is free again: {rebound:?}");
    drop(rebound);
    assert!(rig.get("/pair", None).send().await.is_err());
}

#[tokio::test]
async fn assets_get_the_shim_and_misses_are_real_404s() {
    let mut rig = boot().await;
    let cookie = rig.pair().await;
    let index = rig.get("/", Some(&cookie)).send().await.unwrap();
    assert_eq!(index.headers()["content-security-policy"], "default-src 'self'");
    let html = index.text().await.unwrap();
    let head = html.find("<HEAD>").unwrap();
    assert!(html[head..].starts_with(r#"<HEAD><script src="/__lan/shim.js"></script><meta"#), "{html}");

    let script = rig.get("/app.js", Some(&cookie)).send().await.unwrap();
    assert_eq!(script.status(), 200);
    assert_eq!(script.headers()["content-type"], "text/javascript");
    for path in ["/missing.js", "/some/route", "/recovery.html", "/recovery", "/other.html"] {
        assert_eq!(rig.get(path, Some(&cookie)).send().await.unwrap().status(), 404, "{path}");
    }
    rig.stop().await;
}

#[tokio::test]
async fn audio_honours_ranges() {
    let mut rig = boot().await;
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), AUDIO).unwrap();
    *rig.host.audio_file.lock().unwrap() = Some(file.path().to_owned());
    let cookie = rig.pair().await;

    let partial = rig.get("/__lan/audio/a%20b", Some(&cookie)).header("range", "bytes=2-5").send().await.unwrap();
    assert_eq!(partial.status(), 206);
    assert_eq!(partial.headers()["content-range"], "bytes 2-5/20");
    assert_eq!(partial.bytes().await.unwrap().as_ref(), b"2345");

    let whole = rig.get("/__lan/audio/a%20b", Some(&cookie)).send().await.unwrap();
    assert_eq!((whole.status().as_u16(), whole.headers()["accept-ranges"].to_str().unwrap()), (200, "bytes"));
    let bad = rig.get("/__lan/audio/a%20b", Some(&cookie)).header("range", "bytes=99-").send().await.unwrap();
    assert_eq!(bad.status(), 416);
    assert_eq!(rig.get("/__lan/audio/other", Some(&cookie)).send().await.unwrap().status(), 404);
    assert_eq!(rig.get("/__lan/audio/a%2Fb", Some(&cookie)).send().await.unwrap().status(), 400);
    rig.stop().await;
}
