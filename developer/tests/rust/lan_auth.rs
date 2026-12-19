use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use crate::lan::auth::{constant_time_eq, Auth, PairError, MAX_WRONG};
use crate::lan::hub::Hub;
use crate::lan::net::{rank, Candidate};

fn auth() -> Auth {
    Auth::new(Duration::from_secs(30))
}

#[test]
fn secrets_have_the_documented_shape() {
    let auth = auth();
    assert_eq!(auth.code().len(), 6);
    assert!(auth.code().bytes().all(|b| b.is_ascii_digit()));
    assert_eq!(auth.token().len(), 64);
    assert_ne!(auth.token(), Auth::new(Duration::ZERO).token());
}

#[test]
fn comparison_is_exact() {
    assert!(constant_time_eq("123456", "123456"));
    assert!(!constant_time_eq("123456", "123457"));
    assert!(!constant_time_eq("12345", "123456"));
    assert!(!constant_time_eq("", "123456"));
    assert!(constant_time_eq("", ""));
}

#[test]
fn code_or_token_pairs_once_and_both_are_consumed() {
    for use_token in [false, true] {
        let mut auth = auth();
        let (code, token) = (auth.code().to_owned(), auth.token().to_owned());
        let secret = if use_token { &token } else { &code };
        let mut request = auth.pair(secret, Instant::now()).unwrap();
        assert!(auth.session().is_none());
        assert!(auth.authorize(&request.id).is_none());
        assert!(auth.finish_pair(&request.id, "iPad").is_none());
        assert_eq!(auth.pair(&code, Instant::now()).unwrap_err(), PairError::Busy);
        auth.resolve_pair(&request.id, true);
        request.approval.try_recv().unwrap();
        let cookie = auth.finish_pair(&request.id, "iPad").unwrap();
        assert!(auth.authorize(&cookie).is_some());
        assert!(auth.authorize("nope").is_none());
        assert_eq!(auth.pair(&code, Instant::now()).unwrap_err(), PairError::Busy);
        assert_ne!(auth.code(), code);
        assert_ne!(auth.token(), token);
    }
}

#[test]
fn five_wrong_guesses_lock_and_a_correct_one_no_longer_helps() {
    let mut auth = auth();
    let now = Instant::now();
    let code = auth.code().to_owned();
    for _ in 1..MAX_WRONG {
        assert_eq!(auth.pair("000000x", now).unwrap_err(), PairError::Invalid);
    }
    assert_eq!(auth.pair("000000x", now).unwrap_err(), PairError::Locked);
    assert_eq!(auth.pair(&code, now).unwrap_err(), PairError::Locked);
    assert!(auth.take_unlock_delay(now).is_some());
    assert!(auth.take_unlock_delay(now).is_none(), "one timer per lock");
}

#[test]
fn cooldown_rotates_code_and_token() {
    let mut auth = auth();
    let now = Instant::now();
    let (code, token) = (auth.code().to_owned(), auth.token().to_owned());
    for _ in 0..MAX_WRONG {
        auth.pair("x", now).unwrap_err();
    }
    assert!(!auth.unlock_if_due(now + Duration::from_secs(29)));
    assert!(auth.unlock_if_due(now + Duration::from_secs(31)));
    assert_ne!(auth.code(), code);
    assert_ne!(auth.token(), token);
    assert_eq!(auth.pair(&code, now + Duration::from_secs(32)).unwrap_err(), PairError::Invalid);
    let fresh = auth.code().to_owned();
    assert!(auth.pair(&fresh, now + Duration::from_secs(32)).is_ok());
}

#[test]
fn a_late_decision_or_abandoned_request_cannot_grant_control() {
    let mut auth = auth();
    let first = auth.pair(&auth.code().to_owned(), Instant::now()).unwrap();
    auth.resolve_pair(&first.id, false);
    let second = auth.pair(&auth.code().to_owned(), Instant::now()).unwrap();
    auth.resolve_pair(&first.id, true);
    auth.resolve_pair(&first.id, false);
    assert_eq!(auth.pending_id(), Some(second.id.as_str()));
    assert!(auth.finish_pair(&second.id, "iPad").is_none());
    drop(second.approval);
    auth.resolve_pair(&second.id, true);
    assert!(auth.pending_id().is_none());
    assert!(auth.session().is_none());

    let third = auth.pair(&auth.code().to_owned(), Instant::now()).unwrap();
    auth.resolve_pair(&third.id, true);
    auth.revoke();
    assert!(auth.finish_pair(&third.id, "iPad").is_none());
    assert!(auth.session().is_none());
}

#[test]
fn revoke_ends_the_session_and_rotates() {
    let mut auth = auth();
    let request = auth.pair(&auth.code().to_owned(), Instant::now()).unwrap();
    auth.resolve_pair(&request.id, true);
    let cookie = auth.finish_pair(&request.id, "iPad").unwrap();
    let session = auth.revoke().expect("was paired");
    assert!(auth.authorize(&cookie).is_none());
    session.hub.close();
    assert!(session.hub.attach(None).is_none());
}

fn candidate(name: &str, ip: [u8; 4]) -> Candidate {
    Candidate { name: name.into(), ip: Ipv4Addr::from(ip) }
}

#[test]
fn addresses_are_ranked_not_hidden() {
    let ranked = rank(
        vec![
            candidate("vEthernet (WSL)", [172, 20, 0, 1]),
            candidate("Loopback", [127, 0, 0, 1]),
            candidate("Ethernet", [169, 254, 3, 4]),
            candidate("Tailscale", [100, 90, 1, 2]),
            candidate("Ethernet 2", [10, 0, 0, 5]),
            candidate("Wi-Fi", [192, 168, 1, 20]),
            candidate("Wi-Fi again", [192, 168, 1, 20]),
            candidate("Public", [8, 8, 4, 4]),
        ],
        Some(Ipv4Addr::new(192, 168, 1, 20)),
    );
    let ips: Vec<String> = ranked.iter().map(|c| c.ip.to_string()).collect();
    assert_eq!(ips, ["192.168.1.20", "10.0.0.5", "8.8.4.4", "172.20.0.1", "100.90.1.2"]);
}

#[test]
fn hub_resumes_from_an_id_and_replays_everything_without_one() {
    let hub = Hub::new();
    for n in 1..=3 {
        hub.push(format!("m{n}"));
    }
    let (all, _rx) = hub.attach(None).unwrap();
    assert_eq!(all.iter().map(|f| f.0).collect::<Vec<_>>(), [1, 2, 3]);
    let (rest, _rx) = hub.attach(Some(2)).unwrap();
    assert_eq!(rest, [(3, "m3".to_owned())]);
}

#[tokio::test]
async fn a_new_stream_replaces_the_old_and_revoke_ends_with_a_message() {
    let hub = Hub::new();
    let (_, mut old) = hub.attach(None).unwrap();
    let (_, mut new) = hub.attach(None).unwrap();
    assert!(old.recv().await.is_none(), "the replaced stream ends");
    assert!(hub.online());
    hub.push("live".into());
    assert_eq!(new.recv().await.unwrap().1, "live");
    hub.close();
    assert_eq!(new.recv().await.unwrap().1, r#"{"type":"revoked"}"#);
    assert!(new.recv().await.is_none());
    assert!(!hub.online());
}

#[tokio::test]
async fn the_replay_buffer_is_bounded() {
    let hub = Hub::new();
    for n in 0..6000 {
        hub.push(n.to_string());
    }
    let (frames, _rx) = hub.attach(None).unwrap();
    assert!(frames.len() <= 4096);
    assert_eq!(frames.last().unwrap().0, 6000);
}
