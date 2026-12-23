//! Jiufen papers, alone or mixed with local ones, in the shared suite.

use super::*;
use crate::app::state::test_support::test_db;
use crate::commands::suite;
use crate::jiufen::{practice, EXAM};
use std::sync::{Arc, Mutex as StdMutex};

#[derive(Default)]
struct Server {
    /// Submitted bodies by unit; the receipt is `r-{unit}`.
    bodies: std::collections::HashMap<String, Value>,
    posts: Vec<String>,
    /// The next POST for this unit is stored but its response is lost.
    lose_receipt: Option<String>,
    /// The result of this unit can never be read back.
    unreadable: Option<&'static str>,
    /// `(path, token)` of a signed diagram in every paper.
    diagram: Option<(&'static str, &'static str)>,
    changed_unit: Option<&'static str>,
    before_exam: Option<Box<dyn FnOnce() + Send>>,
}

/// `unit-l3` is the listening paper of Part 3; `unit-r2b` a second reading Part 2.
fn unit_exam(unit: &str) -> Value {
    let mut exam: Value = serde_json::from_str(EXAM).unwrap();
    let code = unit.trim_start_matches("unit-");
    let listening = code.starts_with('l');
    // `wrong` is listed as Part 1 but the site returns Part 2.
    let part: u8 = if code == "wrong" { 2 } else { code[1..2].parse().unwrap() };
    exam["data"]["id"] = json!(unit);
    exam["data"]["channel"] = json!(if listening { "listening" } else { "reading" });
    exam["data"]["parts"][0]["partNum"] = json!(part);
    exam["data"]["parts"][0]["label"] = json!(format!("Part {part}"));
    exam
}

fn review_of(unit: &str, body: &Value) -> Value {
    let mut details = vec![];
    for part in body["parts"].as_array().unwrap() {
        for group in part["groups"].as_array().unwrap() {
            for q in group["questions"].as_array().unwrap() {
                details.push(json!({"partId":part["id"],"questionGroupId":group["id"],"qNumber":q["qNumber"],
                    "questionId":q["id"],"userAnswer":q["userAnswer"],"score":0,"rightAnswer":"x","bookmarked":false}));
            }
        }
    }
    json!({"code":200,"data":{"attempt":{"id":format!("r-{unit}"),"unitId":unit,"userId":"account-01",
        "status":"submitted","totalCount":details.len(),"correctCount":0,
        "createdAt":if unit.starts_with("unit-l") { "2026-12-01 08:00:00" } else { "2026-12-01T00:00:00Z" },
        "submittedAt":if unit.starts_with("unit-l") { "2026-12-01 08:20:00" } else { "2026-12-01T00:20:00Z" }
    },"details":details}})
}

fn transport(server: Arc<StdMutex<Server>>) -> test_transport::Transport {
    test_transport::Transport::new(move |path, body| {
        let server = server.clone();
        async move {
            let mut server = server.lock().unwrap();
            if path == "/practice/v1/attempts" {
                let body = body.unwrap();
                let unit = body["unitId"].as_str().unwrap().to_owned();
                server.posts.push(unit.clone());
                if let Some(accepted) = server.bodies.get(&unit) {
                    assert_eq!(&body, accepted, "a retry resends the frozen request");
                } else {
                    server.bodies.insert(unit.clone(), body);
                }
                if server.lose_receipt.as_deref() == Some(&unit) {
                    server.lose_receipt = None;
                    return Err(Failure::Message("injected lost response".into()));
                }
                return Ok(json!({"code":200,"data":{"resultId":format!("r-{unit}")}}));
            }
            if let Some(unit) = path.strip_prefix("/practice/v1/results/r-").and_then(|p| p.strip_suffix("/review")) {
                if server.unreadable == Some(unit) {
                    return Err(Failure::Message("injected missing result".into()));
                }
                return Ok(review_of(unit, &server.bodies[unit]));
            }
            if path.starts_with("/practice/v1/question-analysis?") {
                return Ok(json!({"code":200,"data":{}}));
            }
            if let Some(unit) = path.strip_prefix("/practice/v1/units/").and_then(|p| p.strip_suffix("/exam")) {
                if let Some(change) = server.before_exam.take() {
                    change();
                }
                let mut exam = unit_exam(unit);
                if server.changed_unit == Some(unit) {
                    exam["data"]["parts"][0]["groups"][0]["imageUrl"] =
                        json!("https://static.9fnnn.com/replaced.png");
                } else if let Some((image, token)) = server.diagram {
                    exam["data"]["parts"][0]["groups"][0]["imageUrl"] =
                        json!(format!("https://static.9fnnn.com/{image}.png?token={token}"));
                }
                return Ok(exam);
            }
            panic!("unexpected remote request: {path}");
        }
    })
}

fn account(owner: &str, server: &Arc<StdMutex<Server>>) -> Account {
    let mut session = Session::parse(&json!({"user":{"id":owner},"token":"fixture-only"})).unwrap();
    session.transport = Some(transport(server.clone()));
    Account(Mutex::new(Some(session)), Mutex::new(()))
}

fn catalog(db: &AppDb) {
    let unit = |id: &str, channel: &str, parts: &[&str]| {
        json!({"id":id,"title":id,"channel":channel,"parts":parts,"available":true})
    };
    let mut rows = vec![
        unit("unit-r1", "reading", &["P1"]),
        unit("unit-r2", "reading", &["P2"]),
        unit("unit-r2b", "reading", &["P2"]),
        unit("unit-r3", "reading", &["P3"]),
        unit("unit-wrong", "reading", &["P1"]),
        unit("unit-multi", "reading", &["P1", "P2"]),
    ];
    for part in 1..=4 {
        rows.push(unit(&format!("unit-l{part}"), "listening", &[&format!("P{part}")]));
    }
    let key = format!(
        "catalog-v1-{}",
        hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b"account-01"))
    );
    db.with_conn(|c| ielts_db::settings::upsert_setting(c, NS, &key, &json!(rows))).unwrap();
}

/// `local-*` ids are local assets, everything else is a Jiufen unit. No ids is random.
async fn prepared(account: &Account, db: &AppDb, activity: &str, units: &[&str]) -> Result<Value, String> {
    let mode = if units.is_empty() { "random" } else { "custom" };
    let selections: Vec<Value> = units
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let provider = if id.starts_with("local-") { "local" } else { "jiufen" };
            json!({"provider":provider,"assetId":id,"part":format!("P{}", index + 1),"title":id})
        })
        .collect();
    let cmd = serde_json::from_value(json!({"activity":activity,"selectionMode":mode,"selections":selections})).unwrap();
    let preview = serde_json::from_value(json!({})).unwrap();
    Ok(serde_json::to_value(practice::suite::prepare(account, db, cmd, preview).await?).unwrap())
}

async fn compose(account: &Account, db: &AppDb, activity: &str, units: &[&str]) -> Result<Vec<Value>, String> {
    Ok(prepared(account, db, activity, units).await?["sequence"].as_array().unwrap().clone())
}

fn local_reading(db: &AppDb, dir: &std::path::Path, part: u8) -> String {
    let id = format!("local-p{part}");
    let path = dir.join(format!("{id}.json"));
    let category = format!("P{part}");
    let body = json!({"examId":id,"category":category,"meta":{"category":category},
        "answerKey":{"q1":"A"},"interactionModel":{},"questionGroups":[]});
    std::fs::write(&path, serde_json::to_vec(&body).unwrap()).unwrap();
    db.with_conn(|c| ielts_db::import_asset_payload_file(c, &path).map(drop)).unwrap();
    id
}

fn signed_out() -> Account {
    Account(Mutex::new(None), Mutex::new(()))
}

fn save_draft(db: &AppDb, suite_id: &str, asset_id: &str) {
    db.with_conn(|conn| {
        ielts_db::save_suite_passage_draft(conn, &serde_json::from_value(json!({
            "suiteId":suite_id,"assetId":asset_id,"answers":{"q1":"A"},"markedQuestions":["q1"],
            "questionTimeline":[{"questionId":"q1","changeCount":1,"visitCount":2,"elapsedMs":5000}],
            "idempotencyKey":format!("draft-{asset_id}")
        })).unwrap())?;
        Ok(())
    })
    .unwrap();
}

fn completed_attempts(db: &AppDb) -> i64 {
    db.with_conn(|c| Ok(c.query_row("SELECT COUNT(*) FROM attempts WHERE status='completed'", [], |r| r.get(0))?))
        .unwrap()
}

/// Exercise the common preview and the final version check at start.
fn start(db: &AppDb, sequence: &[Value], flow: &str) -> ielts_db::ReadingSuiteSession {
    db.with_conn(|conn| {
        let seeds: Vec<ielts_db::SuiteAssetSeed> = serde_json::from_value(json!(sequence)).unwrap();
        let prepared = ielts_db::prepare_suite(conn, &ielts_db::PrepareSuiteCommand {
            frequency_scope: "all".into(),
            source_scope: "all".into(),
            seed: None,
            sequence: seeds,
        })?;
        let fingerprints: std::collections::BTreeMap<_, _> = prepared
            .passages
            .iter()
            .map(|p| (p.asset_id.clone(), p.fingerprint.clone()))
            .collect();
        ielts_db::start_suite(conn, &serde_json::from_value(json!({
            "flowMode":flow,"frequencyScope":"all","selectionMode":"custom","sourceScope":"all",
            "sequence":prepared.sequence,"fingerprints":fingerprints,
            "idempotencyKey":uuid::Uuid::new_v4().to_string(),
        })).unwrap())
    })
    .unwrap()
}

async fn submit(account: &Account, db: &AppDb, suite_id: &str, asset_id: Option<&str>) -> Result<Value, String> {
    let version = db.with_conn(|c| ielts_db::get_suite_session(c, suite_id)).unwrap().updated_at;
    Ok(serde_json::to_value(suite::submit_suite(account, db, suite_id, asset_id, None, &version).await?).unwrap())
}

fn history(db: &AppDb, attempt_id: &str) -> ielts_domain::dto::AttemptRecord {
    db.with_conn(|c| Ok(ielts_db::get_history_detail(c, attempt_id)?.attempt)).unwrap()
}

#[tokio::test]
async fn a_lost_reading_receipt_books_nothing_until_the_retry_completes_the_paper() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "reading", &["unit-r1", "unit-r2", "unit-r3"]).await.unwrap();
    let session = start(&db, &sequence, "simulation");
    let id = session.session_id.as_str();
    let first = session.sequence[0].asset_id.clone();
    db.with_conn(|conn| {
        ielts_db::save_suite_passage_draft(conn, &serde_json::from_value(json!({
            "suiteId":id,"assetId":first,"answers":{},"markedQuestions":["q1"],"idempotencyKey":"draft"
        })).unwrap())?;
        Ok(())
    })
    .unwrap();

    assert!(submit(&current, &db, id, Some(&first)).await.is_err(), "simulation hands in the whole paper");
    assert!(server.lock().unwrap().posts.is_empty());

    server.lock().unwrap().lose_receipt = Some("unit-r2".into());
    let partial = submit(&current, &db, id, None).await.unwrap();
    assert_eq!(partial["failed"]["category"], "P2");
    // P1 is graded on the site, but no score may show before the paper is in.
    assert!(partial["submitted"].as_array().unwrap().is_empty());
    assert_eq!(partial["suite"]["aggregate"]["submittedPassages"], 0);
    assert_eq!(completed_attempts(&db), 0);
    let sealed = practice::review(&current, &db, &first, &format!("reading-{id}-p1")).await.unwrap_err();
    assert_eq!(sealed, "模拟套题全部交卷后才能查看复盘");
    let review = db.with_conn(|c| ielts_db::get_suite_review(c, id)).unwrap();
    assert!(review["passages"][0]["entry"]["scoreInfo"].is_null());
    let cancel = db.with_conn(|c| ielts_db::cancel_suite(c, id)).unwrap_err();
    assert!(cancel.to_string().contains("请先重试交卷"), "{cancel}");

    let done = submit(&current, &db, id, None).await.unwrap();
    assert!(done["failed"].is_null(), "{done}");
    assert_eq!(done["submitted"].as_array().unwrap().len(), 3);
    assert_eq!(done["suite"]["status"], "completed");
    assert_eq!(server.lock().unwrap().posts, ["unit-r1", "unit-r2", "unit-r2", "unit-r3"]);

    let booked = history(&db, &format!("reading-{id}-p1"));
    assert_eq!(booked.mode, ielts_domain::AttemptMode::Suite);
    assert_eq!(booked.suite_id.as_deref(), Some(id));
    assert!(booked.answers.iter().any(|a| a.question_id == "q1" && a.marked));
    let attempts: i64 = db
        .with_conn(|c| Ok(c.query_row("SELECT COUNT(*) FROM attempts", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(attempts, 3, "no attempt is booked twice");
    // Suite comparisons group by the submitted revision.
    let revision: String = db
        .with_conn(|c| Ok(c.query_row("SELECT submitted_asset_fingerprint FROM attempts WHERE id=?1", [&booked.id], |r| r.get(0))?))
        .unwrap();
    assert_eq!(revision, session.workflow.as_ref().unwrap().passages[0].fingerprint);
    ielts_db::transient_assets::clear_provider("jiufen");
    server.lock().unwrap().changed_unit = Some("unit-r2");
    let restored = suite::review(&current, &db, id).await.unwrap();
    assert_eq!(restored["passages"][0]["resourceAvailable"], true);
    assert_eq!(restored["passages"][1]["resourceAvailable"], false);
    assert!(!restored["passages"][1]["detail"].is_null());
    assert_eq!(restored["passages"][2]["resourceAvailable"], true);
    assert!(practice::suite::verify_restart(&current, &db, id).await.is_err());
    server.lock().unwrap().changed_unit = None;
    let review = practice::review(&current, &db, &first, &booked.id).await.unwrap();
    assert_eq!(review["answerKey"]["q1"], "x");
    assert!(review["reviewExplanations"].is_object());
}

#[tokio::test]
async fn giving_up_books_what_the_site_graded_and_opens_those_parts() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "reading", &["unit-r1", "unit-r2", "unit-r3"]).await.unwrap();
    let session = start(&db, &sequence, "simulation");
    let id = session.session_id.as_str();
    server.lock().unwrap().lose_receipt = Some("unit-r2".into());
    submit(&current, &db, id, None).await.unwrap();

    let other = account("account-02", &server);
    assert!(suite::cancel(&current, &db, id, true, None, Some(&[])).await.is_err());
    let refused = suite::cancel(&other, &db, id, false, None, None).await.unwrap_err();
    assert_eq!(refused.code, "modes.suite_unsettled");
    assert_eq!(completed_attempts(&db), 0);

    let cancelled = suite::cancel(&current, &db, id, false, None, None).await.unwrap();
    assert_eq!(cancelled.status, ielts_domain::SuiteStatus::Cancelled);
    assert_eq!(completed_attempts(&db), 2);
    assert_eq!(server.lock().unwrap().posts, ["unit-r1", "unit-r2", "unit-r2"]);
    let first = session.sequence[0].asset_id.as_str();
    let review = practice::review(&current, &db, first, &format!("reading-{id}-p1")).await.unwrap();
    assert_eq!(review["answerKey"]["q1"], "x");
}

#[tokio::test]
async fn blank_listening_parts_submit_and_only_the_review_carries_the_transcript() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "listening", &[]).await.unwrap();
    assert_eq!(sequence.len(), 4);
    let session = start(&db, &sequence, "classic");
    let id = session.session_id.as_str();
    let assets: Vec<String> = session.sequence.iter().map(|p| p.asset_id.clone()).collect();

    let paper = practice::asset_payload(&current, &db, &assets[0]).await.unwrap();
    assert!(paper.payload.get("studyMaterial").is_none());
    let view = db
        .with_conn(|c| ielts_db::listening::assets::load_listening_payload_for_view(c, &assets[0]))
        .unwrap();
    assert!(view.get("studyMaterial").is_none());
    assert!(practice::study_material(&current, &db, &assets[0], "listening", None, false).await.is_err());

    assert!(submit(&current, &db, id, None).await.is_err(), "classic hands in one part at a time");
    for asset in &assets {
        let done = submit(&current, &db, id, Some(asset)).await.unwrap();
        assert!(done["failed"].is_null(), "{done}");
    }
    let suite = db.with_conn(|c| ielts_db::get_suite_session(c, id)).unwrap();
    assert_eq!(suite.status, ielts_domain::SuiteStatus::Completed);
    assert_eq!(server.lock().unwrap().posts.len(), 4);
    let attempt_id = format!("listening-{id}-p1");
    let stamp: (String, String) = db.with_conn(|conn| {
        Ok(conn.query_row("SELECT submitted_at,completed_at FROM attempts WHERE id=?1",
                          [&attempt_id], |row| Ok((row.get(0)?, row.get(1)?)))?)
    }).unwrap();
    use chrono::TimeZone;
    let expected = chrono::Local.with_ymd_and_hms(2026, 12, 1, 8, 20, 0).earliest().unwrap();
    assert_eq!(chrono::DateTime::parse_from_rfc3339(&stamp.0).unwrap(), expected);
    assert_eq!(stamp.1, stamp.0);
    assert!(history(&db, &attempt_id).answers.iter().all(|a| a.answer == json!("")));
    let review = practice::review(&current, &db, &assets[0], &attempt_id).await.unwrap();
    assert_eq!(review["answerKey"]["q1"], "x");
    assert!(review["studyMaterial"].is_object());
}

#[tokio::test]
async fn composition_rejects_multi_part_and_mismatched_units_and_submission_rejects_other_accounts() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    for units in [["unit-multi", "unit-r2", "unit-r3"], ["unit-wrong", "unit-r2", "unit-r3"]] {
        assert!(compose(&current, &db, "reading", &units).await.is_err(), "{units:?}");
    }
    let sequence = compose(&current, &db, "reading", &["unit-r1", "unit-r2", "unit-r3"]).await.unwrap();
    let session = start(&db, &sequence, "simulation");
    let other = account("account-02", &server);
    let refused = submit(&other, &db, &session.session_id, None).await.unwrap();
    assert!(!refused["failed"].is_null());
    assert!(refused["submitted"].as_array().unwrap().is_empty());
    assert!(server.lock().unwrap().posts.is_empty());
}

#[tokio::test]
async fn mixed_simulation_checks_every_version_before_the_first_post() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let local = local_reading(&db, temp.path(), 3);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "reading", &["unit-r1", "unit-r2", &local]).await.unwrap();
    let session = start(&db, &sequence, "simulation");
    let id = session.session_id.as_str();
    save_draft(&db, id, &local);

    assert!(suite::submit_suite(&current, &db, id, None, None, "stale").await.is_err());
    assert!(suite::cancel(&current, &db, id, true, Some("stale"), None).await.is_err());
    server.lock().unwrap().changed_unit = Some("unit-r2");
    let changed = submit(&current, &db, id, None).await.unwrap();
    assert_eq!(changed["failed"]["category"], "P2");
    server.lock().unwrap().changed_unit = None;
    let second = &session.sequence[1].asset_id;
    save_answer(&db, id, second, "A").unwrap();
    let mut invalid = history(&db, &format!("reading-{id}-p2"));
    invalid.answers.iter_mut().find(|a| a.question_id == "q1").unwrap().answer = json!(123);
    db.with_conn(|c| ielts_db::upsert_attempt(c, &invalid)).unwrap();
    let malformed = submit(&current, &db, id, None).await.unwrap();
    assert_eq!(malformed["failed"]["category"], "P2");
    save_answer(&db, id, second, "B").unwrap();

    std::fs::write(temp.path().join(format!("{local}.json")), b"{}").unwrap();
    let missing = submit(&current, &db, id, None).await.unwrap();
    assert_eq!(missing["failed"]["category"], "P3");
    assert!(server.lock().unwrap().posts.is_empty());
    assert!(sent_assets(&db, id).is_empty());
    assert_eq!(completed_attempts(&db), 0);
}

#[tokio::test]
async fn mixed_simulation_books_every_part_together_and_retries_only_what_was_not_sent() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let local = local_reading(&db, temp.path(), 3);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "reading", &["unit-r1", "unit-r2", &local]).await.unwrap();
    let session = start(&db, &sequence, "simulation");
    let id = session.session_id.as_str();
    save_draft(&db, id, &local);

    // Another account: the site's parts are refused, and the paper stays whole.
    let other = account("account-02", &server);
    let refused = submit(&other, &db, id, None).await.unwrap();
    assert!(refused["submitted"].as_array().unwrap().is_empty());
    assert_eq!(refused["failed"]["category"], "P1");
    assert!(server.lock().unwrap().posts.is_empty());
    assert_eq!(completed_attempts(&db), 0);

    server.lock().unwrap().lose_receipt = Some("unit-r2".into());
    let partial = submit(&current, &db, id, None).await.unwrap();
    assert_eq!(partial["failed"]["category"], "P2");
    assert_eq!(partial["suite"]["aggregate"]["submittedPassages"], 0);
    assert_eq!(completed_attempts(&db), 0);
    assert!(save_answer(&db, id, &local, "late").is_err(), "unsent local part is sealed too");
    let done = submit(&current, &db, id, None).await.unwrap();
    assert!(done["failed"].is_null(), "{done}");
    assert_eq!(done["suite"]["status"], "completed");
    assert_eq!(server.lock().unwrap().posts, ["unit-r1", "unit-r2", "unit-r2"]);
    assert_eq!(completed_attempts(&db), 3, "no part is booked twice");
    let booked = history(&db, &format!("reading-{id}-p3"));
    assert_eq!(booked.correct_count, Some(1.0));
    assert!(booked.answers.iter().any(|a| a.question_id == "q1" && a.marked));
}

#[tokio::test]
async fn mixed_classic_grades_a_local_part_without_an_account_and_keeps_its_revisions() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let local = local_reading(&db, temp.path(), 1);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "reading", &[&local, "unit-r2", "unit-r3"]).await.unwrap();
    let session = start(&db, &sequence, "classic");
    let id = session.session_id.as_str();
    save_draft(&db, id, &local);

    let revisions = serde_json::from_value(json!({"q1":{"answer":"B","elapsedMs":1000}})).unwrap();
    let done = serde_json::to_value(
        suite::submit_suite(&signed_out(), &db, id, Some(&local), Some(&revisions),
            &db.with_conn(|c| ielts_db::get_suite_session(c, id)).unwrap().updated_at).await.unwrap(),
    )
    .unwrap();
    assert!(done["failed"].is_null(), "{done}");
    let attempt_id = format!("reading-{id}-p1");
    let receipt: String = db
        .with_conn(|c| Ok(c.query_row("SELECT response_json FROM attempt_idempotency WHERE attempt_id=?1", [&attempt_id], |r| r.get(0))?))
        .unwrap();
    assert!(receipt.contains("\"revisions\""));

    let jiufen = session.sequence[1].asset_id.clone();
    let refused = submit(&signed_out(), &db, id, Some(&jiufen)).await.unwrap();
    assert!(!refused["failed"].is_null());
    let done = submit(&current, &db, id, Some(&jiufen)).await.unwrap();
    assert!(done["failed"].is_null(), "{done}");
    assert_eq!(done["suite"]["aggregate"]["submittedPassages"], 2);
}

#[tokio::test]
async fn an_all_local_suite_needs_no_account_and_still_submits_atomically() {
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    let ids: Vec<String> = (1..=3).map(|part| local_reading(&db, temp.path(), part)).collect();
    let units: Vec<&str> = ids.iter().map(String::as_str).collect();
    let sequence = compose(&signed_out(), &db, "reading", &units).await.unwrap();
    let session = start(&db, &sequence, "simulation");
    let done = db
        .with_conn(|c| ielts_db::submit_suite_all(c, &ielts_db::SubmitSuiteCommand {
            suite_id: session.session_id.clone(),
            idempotency_key: "all".into(),
        }))
        .unwrap();
    assert_eq!(done.status, ielts_domain::SuiteStatus::Completed);
    assert_eq!(completed_attempts(&db), 3);
}

#[tokio::test]
async fn random_composition_prefers_unpractised_units_and_falls_back_when_a_pull_fails() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let expected = compose(&current, &db, "reading", &["unit-r1", "unit-r2b", "unit-r3"]).await.unwrap();
    for unit in ["unit-r1", "unit-r2"] {
        db.with_conn(|c| {
            ielts_db::practice_library::update_flags(c, ielts_db::practice_library::UpdateLibraryFlags {
                activity: ielts_domain::Activity::Reading,
                asset_id: format!("jiufen:reading:{unit}"),
                is_favorite: None,
                is_manually_done: Some(true),
            })
            .map(drop)
        })
        .unwrap();
    }
    // P1: the only fresh unit cannot be pulled, so the practised one is reused.
    // P2: the fresh unit beats the practised one.
    let random = prepared(&current, &db, "reading", &[]).await.unwrap();
    assert_eq!(random["sequence"], json!(expected));
    assert_eq!(random["repeatedCategories"], json!(["P1"]));
}

#[tokio::test]
async fn a_re_signed_diagram_still_submits_after_a_restart_but_a_new_one_does_not() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server { diagram: Some(("map", "old")), ..Default::default() }));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "reading", &["unit-r1", "unit-r2", "unit-r3"]).await.unwrap();
    let session = start(&db, &sequence, "classic");
    let id = session.session_id.as_str();
    let assets: Vec<String> = session.sequence.iter().map(|p| p.asset_id.clone()).collect();

    ielts_db::transient_assets::clear_provider("jiufen");
    server.lock().unwrap().diagram = Some(("map", "new"));
    let done = submit(&current, &db, id, Some(&assets[0])).await.unwrap();
    assert!(done["failed"].is_null(), "{done}");

    ielts_db::transient_assets::clear_provider("jiufen");
    server.lock().unwrap().diagram = Some(("other", "new"));
    let changed = submit(&current, &db, id, Some(&assets[1])).await.unwrap();
    assert!(!changed["failed"].is_null());
    assert_eq!(server.lock().unwrap().posts, ["unit-r1"]);
    // Nothing is waiting on the site, so the suite can still be given up.
    db.with_conn(|c| ielts_db::cancel_suite(c, id)).unwrap();
}

fn save_answer(db: &AppDb, suite_id: &str, asset_id: &str, answer: &str) -> ielts_db::DbResult<()> {
    db.with_conn(|conn| {
        ielts_db::save_suite_passage_draft(conn, &serde_json::from_value(json!({
            "suiteId":suite_id,"assetId":asset_id,"answers":{"q1":answer},
            "idempotencyKey":uuid::Uuid::new_v4().to_string()
        })).unwrap())?;
        Ok(())
    })
}

fn sent_assets(db: &AppDb, suite_id: &str) -> Vec<String> {
    db.with_conn(|c| Ok(ielts_db::get_suite_session(c, suite_id)?.sent_asset_ids)).unwrap()
}

#[tokio::test]
async fn changing_a_later_answer_during_the_source_check_aborts_before_posting() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = Arc::new(test_db(temp.path()));
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "listening", &["unit-l1", "unit-l2", "unit-l3", "unit-l4"]).await.unwrap();
    let session = start(&db, &sequence, "simulation");
    let id = session.session_id.clone();
    let last = session.sequence[3].asset_id.clone();
    save_answer(&db, &id, &last, "A").unwrap();
    let other = db.clone();
    server.lock().unwrap().before_exam = Some(Box::new(move || {
        // The answered count, question and duration stay the same.
        save_answer(&other, &id, &last, "B").unwrap();
    }));
    let result = submit(&current, &db, &session.session_id, None).await.unwrap();
    assert_eq!(result["failed"]["category"], "P1");
    assert!(server.lock().unwrap().posts.is_empty());
    assert!(sent_assets(&db, &session.session_id).is_empty());
}

#[tokio::test]
async fn a_sent_simulation_seals_unsent_parts_and_keeps_legacy_edits_on_retry() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "reading", &["unit-r1", "unit-r2", "unit-r3"]).await.unwrap();
    let session = start(&db, &sequence, "simulation");
    let id = session.session_id.as_str();
    let assets: Vec<String> = session.sequence.iter().map(|p| p.asset_id.clone()).collect();
    assert!(session.sent_asset_ids.is_empty());
    save_answer(&db, id, &assets[1], "A").unwrap();

    server.lock().unwrap().lose_receipt = Some("unit-r2".into());
    let partial = submit(&current, &db, id, None).await.unwrap();
    assert_eq!(partial["suite"]["sentAssetIds"], json!([assets[0], assets[1]]));
    assert_eq!(sent_assets(&db, id), assets[..2]);

    // P1 was unopened. Its request belongs to the suite even without a draft.
    let single = serde_json::from_value(json!({
        "assetId": assets[0], "attemptId": format!("reading-{id}-p1"), "channel": "reading",
        "answers": {}, "markedQuestions": [], "recoverOnly": true
    })).unwrap();
    assert!(practice::submit(&current, &db, single).await.is_err());
    assert_eq!(sent_assets(&db, id), assets[..2]);
    for asset in &assets {
        assert!(save_answer(&db, id, asset, "late").is_err());
    }
    // A draft changed before this guard was introduced must still be recovered.
    let mut older = history(&db, &format!("reading-{id}-p2"));
    older.answers.iter_mut().find(|a| a.question_id == "q1").unwrap().answer = json!("B");
    db.with_conn(|c| ielts_db::upsert_attempt(c, &older)).unwrap();
    let done = submit(&current, &db, id, None).await.unwrap();
    assert!(done["failed"].is_null(), "{done}");
    assert_eq!(done["suite"]["sentAssetIds"], json!([]));
    let recovered = done["submitted"][1]["recoveredDraftId"].as_str().unwrap();
    assert!(done["submitted"][0].get("recoveredDraftId").is_none());
    let q1 = |attempt: &str| {
        history(&db, attempt).answers.into_iter().find(|a| a.question_id == "q1").unwrap().answer
    };
    assert_eq!(q1(&format!("reading-{id}-p2")), json!("A"));
    assert_eq!(q1(recovered), json!("B"));
    let replay = submit(&current, &db, id, None).await.unwrap();
    assert_eq!(replay["submitted"], done["submitted"]);
}

#[tokio::test]
async fn a_forced_cancel_leaves_behind_only_what_cannot_be_fetched() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "reading", &["unit-r1", "unit-r2", "unit-r3"]).await.unwrap();
    let session = start(&db, &sequence, "classic");
    let id = session.session_id.as_str();
    let assets: Vec<String> = session.sequence.iter().map(|p| p.asset_id.clone()).collect();
    submit(&current, &db, id, Some(&assets[2])).await.unwrap();
    // The first sent part is lost for good; the one after it can still be fetched.
    save_answer(&db, id, &assets[0], "A").unwrap();
    server.lock().unwrap().unreadable = Some("unit-r1");
    submit(&current, &db, id, Some(&assets[0])).await.unwrap();
    assert!(save_answer(&db, id, &assets[0], "late").is_err());
    save_answer(&db, id, &assets[1], "B").unwrap();
    server.lock().unwrap().lose_receipt = Some("unit-r2".into());
    submit(&current, &db, id, Some(&assets[1])).await.unwrap();
    assert_eq!(sent_assets(&db, id), assets[..2]);

    let refused = suite::cancel(&current, &db, id, false, None, None).await.unwrap_err();
    assert_eq!(refused.code, "modes.suite_unsettled");
    assert_eq!(completed_attempts(&db), 1);
    let cancelled = suite::cancel(&current, &db, id, true, None, None).await.unwrap();
    assert_eq!(cancelled.status, ielts_domain::SuiteStatus::Cancelled);
    assert_eq!(completed_attempts(&db), 2);
    assert_eq!(server.lock().unwrap().posts, ["unit-r3", "unit-r1", "unit-r2", "unit-r2"]);

    // The request left behind blocks neither clearing nor deleting.
    db.with_conn(|c| {
        assert_eq!(ielts_db::count_clearable_history(c, None)?, 0);
        ielts_db::delete_history_attempts(c, &[id.to_string()])?;
        assert!(ielts_db::get_suite_session(c, id).is_err());
        let left: i64 = c.query_row(
            "SELECT COUNT(*) FROM settings WHERE namespace='jiufen.online' AND key LIKE '%' || ?1 || '%'",
            [id],
            |r| r.get(0),
        )?;
        assert_eq!(left, 0);
        Ok(())
    })
    .unwrap();
}

#[tokio::test]
async fn a_sent_part_can_be_retried_after_the_paper_cache_is_gone() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "reading", &["unit-r1", "unit-r2", "unit-r3"]).await.unwrap();
    let session = start(&db, &sequence, "classic");
    let id = session.session_id.as_str();
    let second = session.sequence[1].asset_id.clone();
    server.lock().unwrap().lose_receipt = Some("unit-r2".into());
    submit(&current, &db, id, Some(&second)).await.unwrap();
    assert_eq!(sent_assets(&db, id), std::slice::from_ref(&second));

    ielts_db::transient_assets::clear_provider("jiufen");
    let done = submit(&current, &db, id, Some(&second)).await.unwrap();
    assert!(done["failed"].is_null(), "{done}");
    assert!(sent_assets(&db, id).is_empty());
    assert_eq!(server.lock().unwrap().posts, ["unit-r2", "unit-r2"]);
}

#[tokio::test]
async fn a_local_suite_is_cancelled_and_deleted_without_an_account() {
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    let ids: Vec<String> = (1..=3).map(|part| local_reading(&db, temp.path(), part)).collect();
    let units: Vec<&str> = ids.iter().map(String::as_str).collect();
    let sequence = compose(&signed_out(), &db, "reading", &units).await.unwrap();
    let session = start(&db, &sequence, "classic");
    let id = session.session_id.as_str();
    save_draft(&db, id, &ids[0]);

    let cancelled = suite::cancel(&signed_out(), &db, id, false, None, None).await.unwrap();
    assert_eq!(cancelled.status, ielts_domain::SuiteStatus::Cancelled);
    assert!(cancelled.sent_asset_ids.is_empty());
    // The unsubmitted draft goes with the ended suite.
    db.with_conn(|c| {
        ielts_db::delete_history_attempts(c, &[id.to_string()])?;
        assert!(ielts_db::get_suite_session(c, id).is_err());
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_custom_paper_must_be_labelled_exactly_one_part() {
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    let ids: Vec<String> = (1..=3).map(|part| local_reading(&db, temp.path(), part)).collect();
    for label in ["", "P1 / P2"] {
        db.with_conn(|c| {
            c.execute("UPDATE practice_assets SET category=?1 WHERE id=?2", [label, ids[0].as_str()])?;
            let cmd = serde_json::from_value(json!({
                "sequence": ids.iter().map(|id| json!({"assetId":id})).collect::<Vec<_>>()
            }))
            .unwrap();
            assert!(ielts_db::prepare_suite(c, &cmd).is_err(), "{label:?}");
            Ok(())
        })
        .unwrap();
    }
}

#[tokio::test]
async fn listening_review_restores_the_transcript_after_a_receipt_retry_without_cached_papers() {
    let _cache = PROVIDER_CACHE.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let db = test_db(temp.path());
    catalog(&db);
    let server = Arc::new(StdMutex::new(Server::default()));
    let current = account("account-01", &server);
    let sequence = compose(&current, &db, "listening", &[]).await.unwrap();
    let session = start(&db, &sequence, "classic");
    let id = session.session_id.as_str();
    let second = session.sequence[1].asset_id.as_str();
    // Eviction while the exam is on screen must not block autosave. The
    // persisted section index still has to reject a position from another part.
    ielts_db::transient_assets::clear_provider("jiufen");
    let save = |part: u8| db.with_conn(|conn| {
        ielts_db::save_suite_passage_draft(conn, &serde_json::from_value(json!({
            "suiteId":id, "assetId":second, "answers":{"q1":"A"},
            "position":{"part":part,"questionId":"q1","audioPositionMs":4500},
            "idempotencyKey":format!("position-{part}")
        })).unwrap())
    });
    assert!(save(1).is_err());
    let saved = save(2).unwrap();
    assert_eq!(saved.suite_session.workflow.unwrap().passages[1].position["audioPositionMs"], 4500);
    server.lock().unwrap().lose_receipt = Some("unit-l2".into());
    let partial = submit(&current, &db, id, Some(second)).await.unwrap();
    assert_eq!(partial["failed"]["category"], "P2");

    // A restart leaves only the saved question map and frozen request.
    drop(current);
    ielts_db::transient_assets::clear_provider("jiufen");
    let restored = account("account-01", &server);
    let done = submit(&restored, &db, id, Some(second)).await.unwrap();
    assert!(done["failed"].is_null(), "{done}");
    let attempt = done["submitted"][0]["attemptId"].as_str().unwrap();
    let review = practice::review(&restored, &db, second, attempt).await.unwrap();
    let part = &review["studyMaterial"]["parts"][0];
    assert_eq!(part["section"], 2);
    let text = &part["paragraphs"][0]["sentences"][0]["text"];
    assert!(text.as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(server.lock().unwrap().posts, ["unit-l2", "unit-l2"]);
}
