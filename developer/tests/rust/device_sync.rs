use super::*;
use ielts_db::{backup, migrate::migrate};
use rusqlite::params;

#[tokio::test]
async fn weekly_permission_waits_for_device_options_and_for_a_saved_resume() {
    let service = SyncService::default();
    assert!(!service.weekly_allowed(), "the default view is not a loaded setting");
    service.loaded_options(Some(&Options { secondary: true, ..Default::default() }));
    assert!(!service.weekly_allowed());
    service.state().view.options.secondary = false;
    assert!(!service.weekly_allowed(), "a resume is still being persisted");
    service.persisted_options(&Options::default());
    tokio::time::timeout(Duration::from_secs(1), service.weekly_resumed()).await.unwrap();
    assert!(service.weekly_allowed());
    service.state().view.options.secondary = true;
    assert!(!service.weekly_allowed(), "pause takes effect before the next worker tick");
    service.persisted_options(&Options::default());
    assert!(!service.weekly_allowed(), "an obsolete save cannot resume a paused device");
    for phase in ["reset", "unavailable"] {
        service.loaded_options(None);
        assert!(service.weekly_allowed(), "a device with no binding is ready");
        service.phase(phase);
        assert!(!service.weekly_allowed());
        assert_eq!(service.state().view.phase, phase);
    }
}

#[test]
fn every_backup_table_has_an_explicit_sync_policy() {
    let included = "sync_revisions sync_schedules sync_focus attempts attempt_answers writing_evaluations learning_events settings";
    let local="receipt_pools chart_files practice_assets prompt_profiles prompt_profile_items attempt_idempotency evaluation_events mode_idempotency agent_runs agent_tool_calls agent_context_snapshots background_jobs agent_checkpoints agent_action_approvals dictionary_entries vocabulary_review_state vocabulary_review_receipts";
    let documents="writing_topics reading_suites attempt_annotations writing_feedback_entries writing_drafts reading_suite_items endless_sessions reading_timer_states coach_threads coach_messages coach_feedback coach_reask_links explicit_user_preferences memory_items daily_journals weekly_digests memory_feedback agent_threads agent_messages study_plans study_plan_items checklist_lists checklist_tasks vocabulary_items vocabulary_memory practice_review_ratings vocabulary_list_metadata vocabulary_answer_log vocabulary_dictation_known vocabulary_dictation_dismissals";
    let authored="authored_exams authored_versions practice_sets practice_set_items practice_set_sessions practice_set_session_items";
    let deferred="writing_simulations remote_reading_suites remote_reading_suite_snapshots remote_reading_suite_parts coach_strategy_assignments_v0 memory_evidence dream_runs memory_mutations soul_revisions memory_relations vocabulary_books vocabulary_book_units vocabulary_book_entries";
    let mut policy: Vec<_> = [included, local, documents, deferred, authored]
        .into_iter()
        .flat_map(str::split_whitespace)
        .collect();
    let mut canonical = backup::CANONICAL_TABLES.to_vec();
    policy.sort_unstable();
    canonical.sort_unstable();
    assert_eq!(policy, canonical);
}
use serde_json::json;
struct Desktop {
    worker: Worker,
    cfg: Config,
    /// How often the worker told open pages that data changed.
    notified: Arc<std::sync::atomic::AtomicUsize>,
    dir: tempfile::TempDir,
}
fn mock_worker(
    writer: Connection,
    path: &std::path::Path,
    backups: std::path::PathBuf,
    notify: Box<dyn Fn() + Send>,
) -> Worker {
    let names_dir = path.parent().unwrap();
    let service = SyncService::default();
    service.state().view.names = names::Names::open(names_dir, &[], None);
    Worker::new(
        Arc::new(Mutex::new(writer)),
        open_connection(&DbOpenOptions::read_only(path)).unwrap(),
        backups,
        names_dir.to_owned(),
        notify,
        |_| {
            Ok(keyring::Entry::new_with_credential(Box::<
                keyring::mock::MockCredential,
            >::default()))
        },
        service,
    )
}
impl Desktop {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("live.db");
        let writer = ielts_db::migrate::open_and_migrate(&path).unwrap();
        let notified = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let tell = notified.clone();
        let notify = Box::new(move || {
            tell.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        let worker = mock_worker(writer, &path, dir.path().join("backups"), notify);
        let cfg = worker.bind().unwrap();
        worker.service.state().view.paired = true;
        Self {
            worker,
            cfg,
            notified,
            dir,
        }
    }
    fn trust(&mut self, other: &Desktop) {
        use ring::signature::KeyPair;
        self.cfg.members.push(Member {
            id: other.cfg.identity.id(),
            signer: hex::encode(other.cfg.identity.signer().unwrap().public_key()),
            target: None,
            last: None,
        });
    }
    fn accept_round(&mut self, listener: &TcpListener, catalog: &mut db::Catalog) -> super::Result<()> {
        self.worker.round(&mut self.cfg, catalog, listener.accept()?.0)
    }
    fn exchange(&mut self, peer: &mut Desktop) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = listener.local_addr().unwrap();
        self.cfg.target = Some(Ipv4Addr::LOCALHOST);
        self.cfg.peer = peer.cfg.identity.id();
        peer.cfg.target = None;
        thread::scope(|scope| {
            let server = scope.spawn(move || {
                peer.worker.round(
                    &mut peer.cfg,
                    &mut db::Catalog::default(),
                    listener.accept().unwrap().0,
                )
            });
            self.worker
                .round(
                    &mut self.cfg,
                    &mut db::Catalog::default(),
                    TcpStream::connect(endpoint).unwrap(),
                )
                .unwrap();
            server.join().unwrap().unwrap();
        });
    }
}
#[test]
fn three_desktops_forward_only_with_mutual_trust_and_preserve_original_signatures() {
    let (mut a, mut b, mut c) = (Desktop::new(), Desktop::new(), Desktop::new());
    a.trust(&b);
    b.trust(&a);
    b.trust(&c);
    c.trust(&b);
    c.trust(&a);
    attempt(&a.worker.writer.lock().unwrap(), "first", "first");
    a.exchange(&mut b);
    b.exchange(&mut c);
    assert!(db::export(&c.worker.read, "a:first").unwrap().is_none());
    a.trust(&c);
    a.exchange(&mut b);
    b.exchange(&mut c);
    let origin = |d: &Desktop| {
        d.worker
            .read
            .query_row(
                "SELECT signer,signature FROM sync_origins WHERE object_key='a:first'",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .unwrap()
    };
    assert_eq!(origin(&b), origin(&c));
    let (signer, proof) = origin(&c);
    let signed = Signed {
        signer,
        proof,
        item: get(&c.worker.read, "a:first"),
    };
    assert!(signed
        .verify(&c.cfg, "a:wrong", &db::digest(&signed.item).unwrap())
        .is_err());
    a.cfg.members.retain(|m| m.id != c.cfg.identity.id());
    attempt(&a.worker.writer.lock().unwrap(), "second", "second");
    a.exchange(&mut b);
    b.exchange(&mut c);
    assert!(db::export(&c.worker.read, "a:second").unwrap().is_none());
}
#[test]
fn sensitive_scope_needs_both_devices_and_never_creates_jobs() {
    let (mut a, mut b) = (Desktop::new(), Desktop::new());
    a.trust(&b);
    b.trust(&a);
    let k = "v:aiMemory:private";
    let original = db::Record::Document {
        body: json!({"id":"private","status":"active","content":"archive"}),
        parents: vec![],
    };
    import_record(
        &a.worker.writer.lock().unwrap(),
        &a.cfg.generation,
        k,
        &db::digest(&original).unwrap(),
        &original,
    )
    .unwrap();
    a.cfg.options.ai = true;
    a.exchange(&mut b);
    assert!(db::export(&b.worker.read, k).unwrap().is_none());
    b.cfg.options.ai = true;
    a.exchange(&mut b);
    assert_eq!(
        db::digest(&get(&a.worker.read, k)).unwrap(),
        db::digest(&get(&b.worker.read, k)).unwrap()
    );
    assert_eq!(
        b.worker
            .read
            .query_row("SELECT count(*) FROM background_jobs", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

fn deliver(c: &Connection, k: &str, item: &db::Record) -> ielts_db::sqlite::DbResult<()> {
    import_record(c, "test", k, &db::digest(item)?, item)
}
fn get(c: &Connection, k: &str) -> db::Record {
    db::export(c, k).unwrap().unwrap()
}
fn draft(c: &Connection) {
    c.execute_batch("INSERT INTO attempts(schema_version,id,activity,mode,status,started_at,created_at,updated_at)
        VALUES(1,'d','writing','freeform','draft','now','now','now');
        INSERT INTO writing_drafts(attempt_id,content_text,updated_at) VALUES('d','one
two','now')").unwrap();
}
fn settle(c: &Connection, k: &str, item: &db::Record) {
    let hash = db::digest(item).unwrap();
    assert_eq!(import_outcome(c, "test", k, &hash, item), db::Outcome::Settled);
}
fn write(c: &Connection, s: &str) {
    c.execute("UPDATE writing_drafts SET content_text=?1 WHERE attempt_id='d'", [s]).unwrap();
}
fn essay(c: &Connection) -> String {
    ielts_db::writing::get_writing_draft(c, "d").unwrap().unwrap().content_text
}
// Changed on purpose: a divergent peer draft no longer needs a review decision;
// it waits, and is merged when the learner opens the draft.
#[test]
fn divergent_draft_waits_then_merges_on_open() {
    let (a, b) = (database(), database());
    draft(&a);
    let k = "v:draft:d";
    let base = get(&a, k);
    db::published(&a, "test", k, &base).unwrap();
    deliver(&b, k, &base).unwrap();
    write(&a, "left\ntwo");
    write(&b, "one\nright");
    settle(&b, k, &get(&a, k));
    assert_eq!(essay(&b), "one\nright");
    assert!(db::adopt_on_open(&b, k).unwrap());
    assert_eq!(essay(&b), "left\nright");
    assert!(!db::adopt_on_open(&b, k).unwrap());
    settle(&b, k, &get(&a, k));
}
#[test]
fn twenty_autosaves_leave_one_pending_and_open_yields_the_newest() {
    let (a, b) = (database(), database());
    draft(&a);
    let k = "v:draft:d";
    let base = get(&a, k);
    db::published(&a, "test", k, &base).unwrap();
    deliver(&b, k, &base).unwrap();
    db::published(&b, "test", k, &get(&b, k)).unwrap();
    for i in 0..20 {
        write(&a, &format!("one\ntwo {i}"));
        let r = get(&a, k);
        settle(&b, k, &r);
        db::published(&a, "test", k, &r).unwrap();
    }
    let pending: i64 = b.query_row("SELECT count(*) FROM sync_revisions WHERE state='pending' AND object_key=?1", [k], |r| r.get(0)).unwrap();
    assert_eq!(pending, 1);
    assert_eq!(essay(&b), "one\ntwo");
    assert!(db::adopt_on_open(&b, k).unwrap());
    assert_eq!(essay(&b), "one\ntwo 19");
}
#[test]
fn deleting_either_stage_blocks_replay_of_the_other() {
    let (a, b) = (database(), database());
    draft(&a);
    attempt(&b, "d", "complete");
    let checkpoint = get(&a, "v:draft:d");
    let done = get(&b, "a:d");
    for c in [&a, &b] {
        assert!(ielts_db::history::delete_attempt(c, "d").unwrap());
    }
    settle(&a, "a:d", &done);
    settle(&b, "v:draft:d", &checkpoint);
    for c in [&a, &b] {
        assert_eq!(
            c.query_row("SELECT count(*) FROM attempts", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

// Changed on purpose: a submission from another device finishes an idle draft
// by itself, keeping the draft's text as a conflict copy when it differed.
#[test]
fn submission_finishes_an_idle_draft_and_keeps_its_text() {
    let (a, b) = (database(), database());
    draft(&a);
    attempt(&b, "d", "submitted");
    let r = get(&b, "a:d");
    assert_eq!(import_outcome(&a, "test", "a:d", &db::digest(&r).unwrap(), &r), db::Outcome::Applied);
    assert_eq!(db::digest(&get(&a, "a:d")).unwrap(), db::digest(&r).unwrap());
    let copies = db::review(&a, 0).unwrap().to_string();
    assert!(copies.contains("\"copy\""));
    assert_eq!(kept(&a), 1);
    expire_all(&a);
    assert_eq!(kept(&a), 0);
}
#[test]
fn submission_waits_while_the_draft_is_being_edited() {
    let (a, b) = (database(), database());
    draft(&a);
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    a.execute("UPDATE writing_drafts SET updated_at=?1", [&now]).unwrap();
    a.execute("UPDATE attempts SET updated_at=?1", [&now]).unwrap();
    attempt(&b, "d", "submitted");
    let r = get(&b, "a:d");
    settle(&a, "a:d", &r);
    assert_eq!(essay(&a), "one\ntwo");
    a.execute("UPDATE writing_drafts SET updated_at='2020-01-01T00:00:00Z'", []).unwrap();
    a.execute("UPDATE attempts SET updated_at='2020-01-01T00:00:00Z'", []).unwrap();
    assert_eq!(db::release_held(&a, "test").unwrap(), 1);
    assert_eq!(db::digest(&get(&a, "a:d")).unwrap(), db::digest(&r).unwrap());
}
#[test]
fn same_day_reviews_converge_and_never_double_advance() {
    use ielts_domain::srs::Grade;
    let (a, b) = (database(), database());
    let k = "v:schedule:word";
    for (c, g) in [(&a, Grade::Easy), (&b, Grade::Forgot)] {
        c.execute_batch("INSERT INTO vocabulary_items(id,term,normalized_term,created_at,updated_at) VALUES('w','word','word','now','now')").unwrap();
        ielts_db::vocab::review_word(c, "w", g, "2026-12-01T12:00:00Z".parse().unwrap()).unwrap();
    }
    let (x, y) = (get(&a, k), get(&b, k));
    deliver(&a, k, &y).unwrap();
    deliver(&b, k, &x).unwrap();
    deliver(&b, k, &x).unwrap();
    deliver(&a, k, &get(&b, k)).unwrap();
    assert_eq!(index(&a).index, index(&b).index);
    for c in [&a, &b] {
        let t: (i64, i64) = c
            .query_row("SELECT last_grade,lapses FROM vocabulary_memory", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(t, (0, 1))
    }
}
#[test]
fn deletion_request_cannot_apply_until_confirmed() {
    let (a, b) = (database(), database());
    for c in [&a, &b] {
        attempt(c, "x", "same")
    }
    ielts_db::history::delete_attempt(&a, "x").unwrap();
    db::resolve(
        &a,
        "test",
        &json!({"key":"a:x","revision":"-","choice":"request"}),
    )
    .unwrap();
    let k = "x:a:x";
    let req = get(&a, k);
    settle(&b, k, &req);
    assert!(db::export(&b, "a:x").unwrap().is_some());
    let mut row = db::review(&b, 0).unwrap()["items"][0].clone();
    assert_eq!(row["kind"], "request");
    row["choice"] = "delete".into();
    db::resolve(&b, "test", &row).unwrap();
    deliver(&b, k, &req).unwrap();
    assert_eq!(index(&b).index["a:x"], db::REMOVED);
}
#[test]
fn deleting_a_local_chat_while_disconnected_purges_the_published_copy() {
    let c = database();
    c.execute_batch("INSERT INTO coach_threads(id,status,created_at,updated_at) VALUES('chat','active','now','now');
        INSERT INTO coach_messages(id,thread_id,role,content,status,created_at)
        VALUES('msg','chat','user','private text','completed','now')").unwrap();
    let k = "v:aiCoach:msg";
    let original = get(&c, k);
    db::published(&c, "test", k, &original).unwrap();
    c.execute_batch("DELETE FROM sync_binding; DELETE FROM sync_changes")
        .unwrap();
    assert!(ielts_db::coach::companion::delete_thread(&c, "chat").unwrap());
    c.execute_batch("INSERT INTO sync_binding VALUES(1,'test',1)")
        .unwrap();
    deliver(&c, k, &original).unwrap();
    assert!(!index(&c).index.contains_key(k));
    assert!(!db::review(&c, 0)
        .unwrap()
        .to_string()
        .contains("private text"));
}

#[test]
fn private_archive_forgetting_prevents_replay() {
    let c = database();
    let k = "v:aiMemory:m";
    let doc = |body| db::Record::Document {
        body,
        parents: vec![],
    };
    let original = doc(json!({"id":"m","content":"private","status":"active"}));
    deliver(&c, k, &original).unwrap();
    assert!(index(&c).index.contains_key(k));
    assert_eq!(
        c.query_row("SELECT count(*) FROM memory_items", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    deliver(&c, k, &doc(json!({"id":"m","status":"deleted"}))).unwrap();
    deliver(&c, k, &original).unwrap();
    assert!(!db::review(&c, 0).unwrap().to_string().contains("private"));
    assert!(!serde_json::to_string(&get(&c, k))
        .unwrap()
        .contains("private"));
}
#[test]
fn checklist_independent_fields_merge() {
    let (a, b) = (database(), database());
    let k = "v:list:mine";
    a.execute_batch("INSERT INTO checklist_lists VALUES('mine','notes','red',0,0,'now','now')")
        .unwrap();
    let base = get(&a, k);
    db::published(&a, "test", k, &base).unwrap();
    deliver(&b, k, &base).unwrap();
    a.execute(
        "UPDATE checklist_lists SET name='study' WHERE id='mine'",
        [],
    )
    .unwrap();
    b.execute(
        "UPDATE checklist_lists SET color='blue' WHERE id='mine'",
        [],
    )
    .unwrap();
    let (x, y) = (get(&a, k), get(&b, k));
    deliver(&b, k, &x).unwrap();
    deliver(&a, k, &y).unwrap();
    assert_eq!(index(&a).index, index(&b).index);
    assert_eq!(
        a.query_row(
            "SELECT name||color FROM checklist_lists WHERE id='mine'",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "studyblue"
    )
}

fn import_record(
    c: &Connection,
    generation: &str,
    key: &str,
    hash: &str,
    item: &db::Record,
) -> ielts_db::sqlite::DbResult<()> {
    db::prepare(key, hash, item)?(c, generation).map(|_| ())
}
fn import_outcome(
    c: &Connection,
    generation: &str,
    key: &str,
    hash: &str,
    item: &db::Record,
) -> db::Outcome {
    db::prepare(key, hash, item).unwrap()(c, generation).unwrap()
}

/// A machine: its database and the long-lived catalog its sync worker keeps.
struct Db {
    conn: Connection,
    cat: std::cell::RefCell<db::Catalog>,
}
impl std::ops::Deref for Db {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        &self.conn
    }
}
fn database() -> Db {
    let mut c = Connection::open_in_memory().unwrap();
    c.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    migrate(&mut c).unwrap();
    c.execute("INSERT INTO sync_binding VALUES(1,'test',1)", [])
        .unwrap();
    Db { conn: c, cat: Default::default() }
}
fn attempt(c: &Connection, id: &str, essay: &str) {
    c.execute("INSERT INTO attempts(schema_version,id,activity,mode,status,started_at,content_text,created_at,updated_at)
    VALUES(1,?1,'writing','freeform','completed','2026-12-10',?2,'now','now')",params![id,essay]).unwrap();
}
fn index(c: &Connection) -> db::Catalog {
    let mut cat = db::Catalog::default();
    cat.refresh(c, "test").unwrap();
    cat
}

#[test]
fn preview_eleven_adds_tables_once_without_a_second_version() {
    let mut c = Connection::open_in_memory().unwrap();
    c.execute_batch(concat!(
        include_str!("../../../crates/ielts-db/migrations/0001_baseline.sql"),
        include_str!("../../../crates/ielts-db/migrations/0002_checklist.sql"),
        include_str!("../../../crates/ielts-db/migrations/0002_memory.sql"),
        include_str!("../../../crates/ielts-db/migrations/0003_device_sync.sql"),
        "CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY,name TEXT,applied_at TEXT);
         INSERT INTO schema_migrations VALUES(11,'device_sync','original');"
    ))
    .unwrap();
    attempt(&c, "old", "original");
    let old = backup::create_backup_package(&c, "preview").unwrap();
    assert_eq!(
        ielts_db::schema_state(&c).unwrap(),
        ielts_db::SchemaState::Upgradable(11)
    );
    assert_eq!(migrate(&mut c).unwrap(), [12]);
    assert_eq!(
        ielts_db::schema_state(&c).unwrap(),
        ielts_db::SchemaState::Current
    );
    assert!(migrate(&mut c).unwrap().is_empty());
    assert_eq!(
        c.query_row(
            "SELECT applied_at FROM schema_migrations WHERE version=11",
            [],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "original"
    );
    assert!(backup::import_backup(&c, &old, false).unwrap().ok);
    assert!(db::export(&c, "a:old").unwrap().is_some());
    c.execute_batch("DROP TABLE sync_focus").unwrap();
    assert!(ielts_db::schema_state(&c).is_err());
}

#[test]
fn version_ten_upgrade_and_restore_invalidate_only_local_binding() {
    let mut c = Connection::open_in_memory().unwrap();
    c.execute_batch(include_str!(
        "../../../crates/ielts-db/migrations/0001_baseline.sql"
    ))
    .unwrap();
    c.execute_batch(include_str!(
        "../../../crates/ielts-db/migrations/0002_checklist.sql"
    ))
    .unwrap();
    c.execute_batch(include_str!(
        "../../../crates/ielts-db/migrations/0002_memory.sql"
    ))
    .unwrap();
    c.execute_batch(
        "CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY,name TEXT,applied_at TEXT);
      INSERT INTO schema_migrations VALUES(10,'checklist','now');",
    )
    .unwrap();
    attempt(&c, "original", "untouched");
    let old = backup::create_backup_package(&c, "test").unwrap();
    assert_eq!(migrate(&mut c).unwrap(), [11, 12]);
    c.execute("INSERT INTO sync_binding VALUES(1,'test',1)", [])
        .unwrap();
    let current = backup::create_backup_package(&c, "test").unwrap();
    assert_eq!(
        serde_json::to_value(old.database.clone()).unwrap(),
        serde_json::to_value(&current.database[..old.database.len()]).unwrap()
    );
    assert!(backup::import_backup(&c, &old, true).unwrap().ok);
    assert!(db::check_binding(&c, "test").is_ok());
    assert!(backup::import_backup(&c, &old, false).unwrap().ok);
    assert!(db::check_binding(&c, "test").is_err());
    assert_eq!(
        c.query_row("SELECT content_text FROM attempts", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "untouched"
    );
}

#[test]
fn snapshot_on_private_reader_does_not_need_app_mutex() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("live.db");
    let c = ielts_db::migrate::open_and_migrate(&path).unwrap();
    attempt(&c, "one", "essay");
    let reader = open_connection(&DbOpenOptions::read_only(path)).unwrap();
    let snapshot = ielts_db::snapshot_before(&reader, d.path(), "sync").unwrap();
    assert!(snapshot.exists());
    assert!(ielts_db::snapshot_before(&reader, &snapshot, "sync").is_err());
}

#[test]
fn favorite_preserves_unknown_fields_and_removal_blocks_resurrection() {
    let c = database();
    c.execute_batch(r#"INSERT INTO settings VALUES('practice_library_flags','reading:x','{"isManuallyDone":true,"other":"local"}','now');
        INSERT INTO settings VALUES('backup','mirror_dir','"no-share"','now');"#).unwrap();
    let mut cat = index(&c);
    let k = "f:reading:x";
    let f = db::Record::Favorite;
    let hash = db::digest(&f).unwrap();
    assert!(import_record(&c, "test", "f:backup:mirror_dir", &hash, &f).is_err());
    import_record(&c, "test", k, &hash, &f).unwrap();
    cat.refresh(&c, "test").unwrap();
    assert_eq!(cat.index.len(), 1);
    assert_eq!(cat.index[k], hash);
    let flags = ielts_db::get_setting(&c, "practice_library_flags", "reading:x")
        .unwrap()
        .unwrap()
        .value;
    assert_eq!(flags["other"], "local");
    assert_eq!(flags["isManuallyDone"], true);
    c.execute_batch("DELETE FROM settings WHERE namespace='practice_library_flags'")
        .unwrap();
    cat.refresh(&c, "test").unwrap();
    assert_eq!(cat.index[k], db::REMOVED);
    settle(&c, k, &f);
}

// Fixed legacy frames, deliberately independent of the production field mapping.
fn legacy_frames() -> [(&'static str, String); 2] {
    use sha2::{Digest, Sha256};
    let event_key = hex::encode(Sha256::digest(b"attempt_completed|r|v1"));
    let reading = concat!(
        r#"{"Attempt":{"fingerprint":"fp","attempt":["r","reading","p","single","completed","start","submit","end",125,0.5,"ratio",1.0,2,"title",null,null,1,"created","updated",null,"fp",null,null],"#,
        r#""answers":[["r","q1","\"A\"",1,1.0,"choice",2,1,3,0,"stamp"],["r","q2","[]",0,1.0,null,0,0,0,1,null]],"evaluations":[],"#,
        r#""events":[["r","event","attempt_completed","reading_attempt","r","EVENT_KEY","reading","p",null,null,"now","{}",1,"created","updated"]]}}"#,
    ).replace("EVENT_KEY", &event_key);
    let writing = concat!(
        r#"{"Attempt":{"fingerprint":null,"attempt":["w","writing",null,"freeform","completed","start",null,null,0,7.0,"band9",null,null,"title","prompt","essay",1,"created","updated","task1",null,"facts","data:image/png;base64,iVBORw0KGgo="],"#,
        r#""answers":[],"evaluations":[["w","e1","completed","done","r","p","{}","start","end","updated"],["w","e2","degraded","done","r","p",null,null,null,"later"]],"events":[]}}"#,
    ).to_owned();
    [("a:r", reading), ("a:w", writing)]
}

#[test]
fn legacy_rows_round_trip_byte_for_byte_with_chart_storage_and_original_order() {
    use sha2::{Digest, Sha256};
    let a = Desktop::new();
    let b = database();
    asset(&lock(&a), "p");
    asset(&b, "p");
    for (key, frame) in legacy_frames() {
        let record: db::Record = serde_json::from_str(&frame).unwrap();
        let hash = hex::encode(Sha256::digest(frame.as_bytes()));
        assert_eq!(db::digest(&record).unwrap(), hash);
        assert_eq!(record.without_chart_image(), key == "a:r");
        import_record(&lock(&a), &a.cfg.generation, key, &hash, &record).unwrap();
        let first = get(&a.worker.read, key);
        assert_eq!(serde_json::to_string(&first).unwrap(), frame);
        deliver(&b, key, &first).unwrap();
        let second = get(&b, key);
        assert_eq!(serde_json::to_string(&second).unwrap(), frame);
        assert_eq!(import_outcome(&lock(&a), &a.cfg.generation, key, &hash, &second), db::Outcome::Settled);
    }
    assert_eq!(count(&a.worker.read, "SELECT count(*) FROM attempts WHERE chart_image_snapshot LIKE 'chart:v1:%'"), 1);
    assert_eq!(count(&a.worker.read, "SELECT count(*) FROM chart_files"), 1);
}

#[test]
fn malformed_rows_are_rejected_before_the_writer_even_when_the_digest_matches() {
    for (key, frame) in legacy_frames() {
        for path in ["/Attempt/attempt", "/Attempt/answers/0", "/Attempt/events/0", "/Attempt/evaluations/0"] {
            let raw: Value = serde_json::from_str(&frame).unwrap();
            let Some(row) = raw.pointer(path).and_then(Value::as_array) else { continue };
            let mut short = row.to_vec();
            short.pop();
            let mut wrong = row.to_vec();
            *wrong.last_mut().unwrap() = json!(7);
            for bad in [short, wrong] {
                let mut changed = raw.clone();
                *changed.pointer_mut(path).unwrap() = Value::Array(bad);
                let item: db::Record = serde_json::from_value(changed).unwrap();
                assert!(db::prepare(key, &db::digest(&item).unwrap(), &item).is_err(), "{path}");
            }
        }
    }
    let draft = db::Record::Document {
        body: json!({"id":"r","status":"draft","answers":{"q1":["r","q1","[]"]}}),
        parents: vec![],
    };
    assert!(db::prepare("v:draft:r", &db::digest(&draft).unwrap(), &draft).is_err());
}

#[test]
fn answer_parent_and_asset_mismatches_rollback_whole_graph() {
    let a = database();
    let b = database();
    for (c, hash) in [(&a, "v1"), (&b, "v2")] {
        c.execute("INSERT INTO practice_assets(schema_version,id,activity,source_kind,title,fingerprint,created_at,updated_at) VALUES(1,'p','reading','builtin','t',?1,'now','now')",[hash]).unwrap();
    }
    a.execute_batch("INSERT INTO attempts(schema_version,id,activity,asset_id,mode,status,started_at,created_at,updated_at,submitted_asset_fingerprint)
        VALUES(1,'r','reading','p','single','completed','now','now','now','v1');
        INSERT INTO attempt_answers(attempt_id,question_id,answer_json) VALUES('r','q','[]');").unwrap();
    let mut item = db::export(&a, "a:r").unwrap().unwrap();
    let apply = |record: &db::Record| {
        import_record(&b, "test", "a:r", &db::digest(record).unwrap(), record)
    };
    assert!(apply(&item).is_err());
    b.execute("UPDATE practice_assets SET fingerprint='v1'", [])
        .unwrap();
    if let db::Record::Attempt { answers, .. } = &mut item {
        answers[0][0] = "other".into();
    }
    assert!(apply(&item).is_err());
    assert!(index(&b).index.is_empty());
    if let db::Record::Attempt { answers, .. } = &mut item {
        answers[0][0] = "r".into();
        answers[0][2] = "broken".into();
    }
    assert!(apply(&item).is_err());
    assert!(index(&b).index.is_empty());
    let original = db::export(&a, "a:r").unwrap().unwrap();
    apply(&original).unwrap();
    apply(&original).unwrap();
    assert_eq!(index(&a).index, index(&b).index);
}

#[test]
fn deleting_after_failed_regrade_cannot_resurrect_an_essay() {
    let c = database();
    attempt(&c, "retry", "never revive me");
    let item = db::export(&c, "a:retry").unwrap().unwrap();
    let mut catalog = index(&c);
    c.execute_batch("UPDATE attempts SET status='reviewing'; UPDATE attempts SET status='failed';")
        .unwrap();
    catalog.refresh(&c, "test").unwrap();
    assert!(!catalog.index.contains_key("a:retry"));
    assert!(ielts_db::history::delete_attempt(&c, "retry").unwrap());
    catalog.refresh(&c, "test").unwrap();
    assert_eq!(catalog.index["a:retry"], db::REMOVED);
    settle(&c, "a:retry", &item);
}

#[test]
fn synced_writing_can_be_cloned_without_replaying_submission() {
    let a = database();
    let b = database();
    attempt(&a, "source", "my own words");
    a.execute(
        "UPDATE attempts SET task_type='task2' WHERE id='source'",
        [],
    )
    .unwrap();
    let record = db::export(&a, "a:source").unwrap().unwrap();
    import_record(
        &b,
        "test",
        "a:source",
        &db::digest(&record).unwrap(),
        &record,
    )
    .unwrap();
    let clone = ielts_db::writing::clone_writing_draft(
        &b,
        &ielts_domain::dto::CloneWritingDraftCommand {
            source_attempt_id: "source".into(),
            idempotency_key: "local-clone".into(),
        },
    )
    .unwrap();
    assert_ne!(clone.attempt_id, "source");
    assert_eq!(clone.content_text, "my own words");
    assert_eq!(clone.word_count, 3);
}

#[test]
fn pairing_requires_both_previews_and_verified_backups() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let run = move |listener: Option<TcpListener>| {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("live.db");
        let c = ielts_db::migrate::open_and_migrate(&path).unwrap();
        let dial = listener.is_none();
        attempt(&c, if dial { "a" } else { "b" }, "own essay");
        let w = mock_worker(c, &path, directory.path().join("backups"), Box::new(|| {}));
        let mut cfg = w.bind().unwrap();
        if dial {
            cfg.target = Some(Ipv4Addr::LOCALHOST);
        }
        let mut catalog = db::Catalog::default();
        // Keep using the original catalog and switch the writing device.
        for step in 0..17 {
            if step >= 5 && (step % 2 == 1) == dial {
                attempt(&w.writer.lock().unwrap(), &format!("switch-{step}"), "new work");
            }
            let socket = match &listener {
                Some(l) => l.accept().unwrap().0,
                None => TcpStream::connect(endpoint).unwrap(),
            };
            socket.set_nonblocking(true).unwrap();
            w.round(&mut cfg, &mut catalog, socket).unwrap();
            let mut state = w.service.state();
            state.socket = None;
            let count: i64 = w
                .read
                .query_row("SELECT count(*) FROM attempts", [], |r| r.get(0))
                .unwrap();
            if step < 3 {
                assert_eq!(count, 1);
                assert!(state.view.names.peers.is_empty());
            } else {
                assert_eq!(state.view.names.peers.len(), 1);
            }
            match step {
                0 => {
                    assert_eq!(state.view.phase, "verify");
                    state.confirmed = state.view.code.clone();
                }
                1 => {
                    assert_eq!(state.view.phase, "preview");
                    if dial {
                        state.approved = state.view.token.clone();
                    }
                }
                2 => {
                    assert!(!state.view.paired);
                    state.approved = state.view.token.clone();
                }
                _ => {
                    assert_eq!(count, 2 + (step - 4).max(0));
                    assert_eq!(state.view.phase, "done");
                }
            }
        }
        assert_eq!(std::fs::read_dir(&w.backups).unwrap().count(), 1);
        let guard = w.writer.lock().unwrap();
        assert!(w
            .receive(
                &cfg,
                "f:reading:x",
                &db::digest(&db::Record::Favorite).unwrap(),
                &db::Record::Favorite
            )
            .is_err());
        drop(guard);
        w.clear().unwrap();
        assert!(db::check_binding(&w.read, &cfg.generation).is_err());
    };
    let other = thread::spawn(move || run(Some(listener)));
    run(None);
    other.join().unwrap();
}

#[test]
fn wrong_device_pin_prevents_a_session() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let other = thread::spawn(move || {
        let socket = listener.accept().unwrap().0;
        assert!(Identity::new()
            .unwrap()
            .connect(socket, false, "unknown")
            .is_err());
    });
    let socket = TcpStream::connect(endpoint).unwrap();
    assert!(Identity::new().unwrap().connect(socket, true, "").is_err());
    other.join().unwrap();
}

#[test]
fn encrypted_bidirectional_reconnect_and_conflicts() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let server = Identity::new().unwrap();
    let client = Identity::new().unwrap();
    let a = server.id();
    let b = client.id();
    let run = move |identity: Identity, pin: String, dial: bool, listener: Option<TcpListener>| {
        let c = database();
        attempt(&c, if dial { "right" } else { "left" }, "same essay");
        attempt(&c, "collision", if dial { "red" } else { "blue" });
        let mut catalog = db::Catalog::default();
        for round in 0..3 {
            let socket = match &listener {
                Some(l) => l.accept().unwrap().0,
                None => TcpStream::connect(endpoint).unwrap(),
            };
            let (mut s, _, version) = identity.connect(socket, dial, &pin).unwrap();
            catalog.refresh(&c, "test").unwrap();
            let plan = protocol::compare(&mut *s, dial, &catalog, version).unwrap();
            assert_eq!(plan.preview.incoming, 1 + usize::from(round == 0));
            plan.transfer(
                &mut *s,
                dial,
                |key| Ok(db::export(&c, key)?),
                |key, digest, item| {
                    if key == "a:collision" {
                        assert_eq!(import_outcome(&c, "test", key, digest, item), db::Outcome::Settled);
                        assert_eq!(db::review(&c, 0)?["items"][0]["kind"], "copy");
                        return Ok(false);
                    }
                    import_record(&c, "test", key, digest, item)?;
                    Ok(true)
                },
            )
            .unwrap();
        }
        assert_eq!(index(&c).index.len(), 3);
    };
    let other = thread::spawn(move || run(server, b, false, Some(listener)));
    run(client, a, true, None);
    other.join().unwrap();
}

// ---- automatic conflict resolution ------------------------------------------

/// The index the long-lived catalog gives, which must be what a fresh one gives.
fn live(c: &Db) -> db::Index {
    c.cat.borrow_mut().refresh(&c.conn, "test").unwrap();
    let live = c.cat.borrow().index.clone();
    assert_eq!(live, index(&c.conn).index, "a long-lived catalog missed a change");
    live
}
/// One exchange between two machines, the way the worker does it: both
/// export first, nothing already settled is sent, the sender records what it
/// published. Returns the number of records actually sent.
fn round(a: &Db, b: &Db) -> usize {
    let (ia, ib) = (live(a), live(b));
    let mut sent = vec![];
    for (from, to, mine, theirs) in [(a, b, &ia, &ib), (b, a, &ib, &ia)] {
        for (k, d) in mine {
            if d != db::REMOVED && theirs.get(k) != Some(d) {
                let r = db::export(from, k).unwrap().unwrap();
                if !db::settled(to, k, d).unwrap() {
                    sent.push((from, to, k.clone(), r));
                }
            }
        }
    }
    for (from, to, k, r) in &sent {
        let hash = db::digest(r).unwrap();
        import_outcome(to, "test", k, &hash, r);
        db::published(from, "test", k, r).ok();
    }
    sent.len()
}
fn converge(machines: &[&Db]) {
    for _ in 0..4 {
        for i in 0..machines.len() {
            for j in 0..machines.len() {
                if i != j {
                    round(machines[i], machines[j]);
                }
            }
        }
    }
    quiet(machines);
}
/// The machines may differ (a copy, a deletion), but nothing is sent any more.
fn quiesce(machines: &[&Db]) {
    for _ in 0..3 {
        for i in 0..machines.len() {
            for j in 0..machines.len() {
                if i != j {
                    round(machines[i], machines[j]);
                }
            }
        }
    }
    for i in 0..machines.len() {
        for j in 0..machines.len() {
            if i != j {
                assert_eq!(round(machines[i], machines[j]), 0, "{i} -> {j} still sends");
            }
        }
    }
}
/// After convergence nothing is sent, however often the machines meet.
fn quiet(machines: &[&Db]) {
    for _ in 0..2 {
        for i in 0..machines.len() {
            for j in 0..machines.len() {
                if i != j {
                    assert_eq!(round(machines[i], machines[j]), 0, "{i} -> {j} still sends");
                }
            }
        }
    }
    for pair in machines.windows(2) {
        assert_eq!(live(pair[0]), live(pair[1]));
    }
}
fn word(c: &Connection, id: &str, term: &str) {
    c.execute("INSERT INTO vocabulary_items(id,term,normalized_term,created_at,updated_at) VALUES(?1,?2,?2,'2026-01-01','2026-01-01')", [id, term]).unwrap();
}
fn count(c: &Connection, sql: &str) -> i64 {
    c.query_row(sql, [], |r| r.get(0)).unwrap()
}
fn review(c: &Connection, id: &str, g: ielts_domain::srs::Grade, day: u32) {
    let at = format!("2026-12-{day:02}T12:00:00Z").parse().unwrap();
    ielts_db::vocab::review_word(c, id, g, at).unwrap();
}

#[test]
fn the_same_word_on_two_machines_is_one_row_one_schedule_and_ids_stay() {
    use ielts_domain::srs::Grade;
    let (a, b) = (database(), database());
    word(&a, "a-id", "ubiquitous");
    word(&b, "b-id", "ubiquitous");
    review(&a, "a-id", Grade::Easy, 1);
    review(&b, "b-id", Grade::Good, 2);
    converge(&[&a, &b]);
    quiet(&[&a, &b]);
    assert_eq!(count(&a, "SELECT count(*) FROM vocabulary_items"), 1);
    assert_eq!(count(&b, "SELECT count(*) FROM vocabulary_items"), 1);
    assert_eq!(a.query_row("SELECT id FROM vocabulary_items", [], |r| r.get::<_, String>(0)).unwrap(), "a-id");
    assert_eq!(b.query_row("SELECT id FROM vocabulary_items", [], |r| r.get::<_, String>(0)).unwrap(), "b-id");
    let memory = |c: &Connection| c.query_row("SELECT last_grade,lapses FROM vocabulary_memory", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).unwrap();
    assert_eq!(memory(&a), memory(&b));
}
#[test]
fn two_hundred_words_with_separate_histories_never_conflict() {
    use ielts_domain::srs::Grade;
    let (a, b) = (database(), database());
    for i in 0..200 {
        let (x, y) = (format!("a{i}"), format!("b{i}"));
        word(&a, &x, &format!("term{i}"));
        word(&b, &y, &format!("term{i}"));
        review(&a, &x, Grade::Good, 1 + i % 5);
        review(&b, &y, if i % 2 == 0 { Grade::Easy } else { Grade::Forgot }, 3);
    }
    converge(&[&a, &b]);
    quiet(&[&a, &b]);
    let memory = |c: &Connection| -> Vec<(String, i64, i64)> {
        let mut q = c.prepare("SELECT v.normalized_term,m.last_grade,m.lapses FROM vocabulary_memory m JOIN vocabulary_items v ON v.id=m.item_id ORDER BY 1").unwrap();
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().collect::<std::result::Result<Vec<_>, rusqlite::Error>>().unwrap();
        rows
    };
    assert_eq!(memory(&a), memory(&b));
    let copies = db::review(&a, 0).unwrap();
    assert_eq!(copies["items"].as_array().unwrap().len(), 0);
}
#[test]
fn a_term_with_a_colon_syncs_and_cascade_deletes_do_not_write_null_keys() {
    let (a, b) = (database(), database());
    word(&a, "w", "re:cover");
    converge(&[&a, &b]);
    assert_eq!(count(&b, "SELECT count(*) FROM vocabulary_items WHERE normalized_term='re:cover'"), 1);
    ielts_db::vocab::delete_vocab(&a, "w").unwrap();
    assert_eq!(count(&a, "SELECT count(*) FROM sync_changes WHERE object_key IS NULL"), 0);
    assert_eq!(index(&a).index["v:word:re:cover"], db::REMOVED);
    a.execute("DELETE FROM attempts", []).unwrap();
}
#[test]
fn custom_lists_notes_and_content_map_to_the_local_ids() {
    let (a, b) = (database(), database());
    word(&a, "a-id", "serene");
    word(&b, "b-id", "serene");
    let put = |c: &Connection, ns: &str, k: &str, v: serde_json::Value| ielts_db::upsert_setting(c, ns, k, &v).unwrap();
    put(&a, "frontend-preferences", "vocabulary-custom-lists", json!([{"id":"l1","title":"Mine","members":["a-id"]}]));
    put(&a, "frontend-preferences", "vocabulary-notes", json!({"l1":{"a-id":"calm"}}));
    put(&a, "vocabulary-list-order", "l1", json!(["a-id"]));
    converge(&[&a, &b]);
    quiet(&[&a, &b]);
    let value = |c: &Connection, ns: &str, k: &str| ielts_db::get_setting(c, ns, k).unwrap().unwrap().value;
    assert_eq!(value(&b, "frontend-preferences", "vocabulary-custom-lists")[0]["members"], json!(["b-id"]));
    assert_eq!(value(&b, "frontend-preferences", "vocabulary-notes")["l1"]["b-id"], "calm");
    assert_eq!(value(&b, "vocabulary-list-order", "l1"), json!(["b-id"]));
}
#[test]
fn lists_created_apart_both_survive_and_removed_members_propagate() {
    let (a, b) = (database(), database());
    word(&a, "w1", "one");
    word(&b, "w1", "one");
    word(&a, "w2", "two");
    word(&b, "w2", "two");
    let put = |c: &Connection, v: serde_json::Value| ielts_db::upsert_setting(c, "frontend-preferences", "vocabulary-custom-lists", &v).unwrap();
    let get_lists = |c: &Connection| ielts_db::get_setting(c, "frontend-preferences", "vocabulary-custom-lists").unwrap().unwrap().value;
    put(&a, json!([{"id":"x","title":"X","members":["w1","w2"]}]));
    put(&b, json!([{"id":"y","title":"Y","members":["w1"]}]));
    converge(&[&a, &b]);
    assert_eq!(get_lists(&a).as_array().unwrap().len(), 2);
    assert_eq!(get_lists(&b), get_lists(&a));
    let mut v = get_lists(&a);
    let x = v.as_array_mut().unwrap().iter_mut().find(|l| l["id"] == "x").unwrap();
    x["members"] = json!(["w1"]);
    std::thread::sleep(std::time::Duration::from_millis(5));
    put(&a, v);
    converge(&[&a, &b]);
    let lists = get_lists(&b);
    assert_eq!(lists.as_array().unwrap().iter().find(|l| l["id"] == "x").unwrap()["members"], json!(["w1"]));
}
#[test]
fn a_task_completed_on_one_side_and_retitled_on_the_other_keeps_both() {
    let (a, b) = (database(), database());
    let k = "v:task:t";
    a.execute_batch("INSERT INTO checklist_tasks(id,list_id,title,origin,created_at,updated_at) SELECT 't',id,'old','user','2026-01-01','2026-01-01' FROM checklist_lists LIMIT 1").unwrap();
    let base = get(&a, k);
    db::published(&a, "test", k, &base).unwrap();
    deliver(&b, "v:list:x", &db::Record::Favorite).ok();
    converge(&[&a, &b]);
    a.execute("UPDATE checklist_tasks SET status='done',closed_at='2026-12-02T00:00:00Z',updated_at='2026-12-02T00:00:00Z'", []).unwrap();
    b.execute("UPDATE checklist_tasks SET title='new',updated_at='2026-12-03T00:00:00Z'", []).unwrap();
    converge(&[&a, &b]);
    for c in [&a, &b] {
        let t: (String, String) = c.query_row("SELECT status,title FROM checklist_tasks", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(t, ("done".into(), "new".into()));
    }
    quiet(&[&a, &b]);
}
#[test]
fn a_word_deleted_on_one_side_is_settled_and_stays_quiet() {
    let (a, b) = (database(), database());
    word(&a, "w", "gone");
    converge(&[&a, &b]);
    ielts_db::vocab::delete_vocab(&b, "w").ok();
    word(&b, "w2", "kept");
    converge(&[&a, &b]);
    assert_eq!(count(&a, "SELECT count(*) FROM vocabulary_items WHERE normalized_term='kept'"), 1);
    quiet(&[&a, &b]);
}
#[test]
fn three_devices_converge_in_any_order() {
    let (a, b, c) = (database(), database(), database());
    for (m, t) in [(&a, "alpha"), (&b, "beta"), (&c, "gamma")] {
        word(m, &format!("id-{t}"), t);
        word(m, "id-shared", "shared");
        m.execute("UPDATE vocabulary_items SET definition=?1 WHERE normalized_term='shared'", [t]).unwrap();
    }
    for order in [[0usize, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let ms = [&a, &b, &c];
        for _ in 0..3 {
            for i in order {
                for j in order {
                    if i != j {
                        round(ms[i], ms[j]);
                    }
                }
            }
        }
    }
    assert_eq!(index(&a).index, index(&b).index);
    assert_eq!(index(&b).index, index(&c).index);
    quiet(&[&a, &b, &c]);
}

fn rand_body(seed: &mut u64) -> serde_json::Value {
    let mut next = |n: u64| {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 33) % n
    };
    let tags: Vec<_> = (0..next(4)).map(|_| format!("t{}", next(5))).collect();
    json!({"id":"x","title":format!("title{}",next(3)),"note":format!("l{}\nl{}\nl{}",next(2),next(2),next(2)),
        "color":format!("c{}",next(3)),"members":tags,"updated_at":format!("2026-12-{:02}T00:00:00Z",1+next(5))})
}
#[test]
fn merge_is_commutative_and_idempotent_over_many_seeds() {
    use ielts_db::device_sync::merge::{canonical, merge};
    for seed in 0..500u64 {
        let mut s = seed + 1;
        let (base, a, b) = (rand_body(&mut s), rand_body(&mut s), rand_body(&mut s));
        let k = "v:list:x";
        let ab = merge(k, &base, &a, &b).body;
        let ba = merge(k, &base, &b, &a).body;
        assert_eq!(canonical(&ab), canonical(&ba), "seed {seed}");
        assert_eq!(canonical(&merge(k, &base, &ab, &ab).body), canonical(&ab), "seed {seed}");
    }
}
#[test]
fn restore_makes_a_copy_live_and_keeps_what_it_replaced() {
    let c = database();
    c.execute_batch("INSERT INTO checklist_lists VALUES('m','mine','red',0,0,'now','now')").unwrap();
    let k = "v:list:m";
    let first = get(&c, k);
    db::published(&c, "test", k, &first).unwrap();
    c.execute("UPDATE checklist_lists SET name='changed' WHERE id='m'", []).unwrap();
    let hash = db::digest(&first).unwrap();
    c.execute("INSERT INTO sync_revisions VALUES(?1,?2,?3,'kept','2026-12-01 00:00:00')", [k, &hash, &serde_json::to_string(&first).unwrap()]).unwrap();
    db::restore(&c, "test", k, &hash).unwrap();
    assert_eq!(c.query_row("SELECT name FROM checklist_lists WHERE id='m'", [], |r| r.get::<_, String>(0)).unwrap(), "mine");
    // The version it replaced is a copy like any other: it expires.
    assert_eq!(kept(&c), 1);
    expire_all(&c);
    assert_eq!(kept(&c), 0);
}
/// Conflict copies, however they came about.
fn kept(c: &Connection) -> i64 {
    count(c, "SELECT count(*) FROM sync_revisions WHERE state='kept' AND object_key NOT LIKE 'x:%'")
}
/// Prune a month and a day from now.
fn expire_all(c: &Connection) {
    db::prune(c, chrono::Utc::now() + chrono::Duration::days(31)).unwrap();
}

#[test]
fn autosaves_refuse_a_completed_attempt() {
    let c = database();
    attempt(&c, "done", "final text");
    let save = serde_json::from_value(json!({"attemptId":"done","activity":"writing","mode":"freeform","contentText":"overwrite","idempotencyKey":"k","taskType":"task2"})).unwrap();
    assert!(ielts_db::writing::save_writing_draft(&c, &save).is_err());
    c.execute("UPDATE attempts SET activity='reading',asset_id='p' WHERE id='done'", []).ok();
    let reading = serde_json::from_value(json!({"attemptId":"done","assetId":"p","answers":{},"idempotencyKey":"k2"})).unwrap();
    assert!(ielts_db::reading::save_reading_draft(&c, &reading).is_err());
    assert_eq!(count(&c, "SELECT count(*) FROM attempts WHERE id='done' AND status='completed'"), 1);
}

// ---- long-lived catalogs, remembered revisions, retention -------------------

fn asset(c: &Connection, id: &str) {
    c.execute("INSERT INTO practice_assets(schema_version,id,activity,source_kind,title,fingerprint,created_at,updated_at) VALUES(1,?1,'reading','builtin','t','fp','now','now')", [id]).unwrap();
}
/// For every syncable kind: a row changed after the first refresh of a
/// long-lived catalog shows up there, and in a fresh one (`live` asserts it).
#[test]
fn every_syncable_kind_reaches_a_long_lived_catalog() {
    use ielts_domain::srs::Grade;
    type Step = Box<dyn Fn(&Connection)>;
    let sql = |q: &'static str| -> Step { Box::new(move |c| c.execute_batch(q).unwrap()) };
    let kinds: Vec<(&str, Step, Step, &str)> = vec![
        ("list", sql(""), sql("INSERT INTO checklist_lists VALUES('l1','n','red',0,0,'now','now')"), "v:list:l1"),
        ("task", sql(""), sql("INSERT INTO checklist_tasks(id,list_id,title,origin,created_at,updated_at) SELECT 't1',id,'x','user','now','now' FROM checklist_lists LIMIT 1"), "v:task:t1"),
        ("word", sql(""), Box::new(|c| word(c, "w", "alpha")), "v:word:alpha"),
        ("wordLog", Box::new(|c| word(c, "w", "alpha")), sql("INSERT INTO vocabulary_answer_log(id,item_id,answered_at,recognition,grade) VALUES('lg','w','2026-12-01',1,1)"), "v:wordLog:lg"),
        ("wordList", Box::new(|c| word(c, "w", "alpha")), sql("INSERT INTO vocabulary_list_metadata VALUES('L','w','{}','now')"), "v:wordList:[\"L\",\"alpha\"]"),
        ("wordKnown", Box::new(|c| word(c, "w", "alpha")), sql("INSERT INTO vocabulary_dictation_known VALUES('w','now')"), "v:wordKnown:alpha"),
        ("wordDismiss", Box::new(|c| word(c, "w", "alpha")), sql("INSERT INTO vocabulary_dictation_dismissals VALUES('w','now')"), "v:wordDismiss:alpha"),
        ("schedule", Box::new(|c| word(c, "w", "alpha")), Box::new(|c| review(c, "w", Grade::Good, 1)), "v:schedule:alpha"),
        ("rating", Box::new(|c| asset(c, "p")), sql("INSERT INTO practice_review_ratings VALUES('p','2026-12-01',2,'now')"), "v:rating:[\"p\",\"2026-12-01\"]"),
        ("note", sql(""), Box::new(|c| { ielts_db::upsert_setting(c, "mistake_reasons", "k", &json!({"a":1})).unwrap(); }), "v:note:[\"mistake_reasons\",\"k\"]"),
        ("plan", sql(""), sql("INSERT INTO study_plans VALUES('pl','u','g',10,NULL,'now','now')"), "v:plan:pl"),
        ("planItem", sql("INSERT INTO study_plans VALUES('pl','u','g',10,NULL,'now','now')"), sql("INSERT INTO study_plan_items VALUES('pi','pl','s','w',5,0,'now')"), "v:planItem:pi"),
        ("mark", Box::new(|c| attempt(c, "at", "x")), sql("INSERT INTO attempt_annotations VALUES('m1','at','a','s',NULL,'k','{}',NULL,'now','now')"), "v:mark:m1"),
        ("feedback", Box::new(|c| attempt(c, "at", "x")), sql("INSERT INTO writing_feedback_entries VALUES('f1','at','note','b',NULL,NULL,'now','now',1)"), "v:feedback:f1"),
        ("essay", sql("INSERT INTO practice_assets(schema_version,id,activity,source_kind,title,fingerprint,category,difficulty,created_at,updated_at) VALUES(1,'ess','writing','builtin','t','fp','task2','easy','now','now')"), sql("INSERT INTO writing_topics VALUES('ess','task2','\"t\"',NULL,0,'now','now',NULL)"), "v:essay:ess"),
        ("draft", sql(""), Box::new(|c| draft(c)), "v:draft:d"),
    ];
    for (name, setup, change, key) in &kinds {
        let c = database();
        setup(&c);
        live(&c);
        change(&c);
        assert!(live(&c).contains_key(*key), "{name}: {key} never reached the long-lived catalog");
    }
}

fn pending(c: &Connection, k: &str) -> i64 {
    c.query_row("SELECT count(*) FROM sync_revisions WHERE object_key=?1 AND state='pending'", [k], |r| r.get(0)).unwrap()
}
#[test]
fn a_draft_waiting_from_two_peers_is_not_sent_again_by_either() {
    let (a, b, c) = (database(), database(), database());
    for m in [&a, &b, &c] {
        draft(m);
    }
    let k = "v:draft:d";
    for m in [&a, &b, &c] {
        db::published(m, "test", k, &get(m, k)).unwrap();
    }
    write(&a, "one\ntwo A");
    write(&c, "one C\ntwo");
    for _ in 0..3 {
        round(&a, &b);
        round(&c, &b);
    }
    assert_eq!(pending(&b, k), 1);
    assert_eq!(round(&a, &b), 0);
    assert_eq!(round(&c, &b), 0);
    assert!(db::adopt_on_open(&b, k).unwrap());
    assert_eq!(essay(&b), "one C\ntwo A");
    // What was combined is remembered: nothing old comes back.
    assert_eq!(pending(&b, k), 0);
    quiesce(&[&a, &b, &c]);
}
#[test]
fn documents_of_a_word_deleted_here_are_remembered_and_a_re_added_word_hears_again() {
    let (a, b) = (database(), database());
    word(&a, "w", "gone");
    word(&b, "w", "gone");
    a.execute("INSERT INTO vocabulary_answer_log(id,item_id,answered_at,recognition,grade) VALUES('lg','w','2026-12-01',1,1)", []).unwrap();
    ielts_db::vocab::delete_vocab(&b, "w").unwrap();
    quiesce(&[&a, &b]);
    assert_eq!(count(&b, "SELECT count(*) FROM vocabulary_answer_log"), 0);
    assert!(count(&b, "SELECT count(*) FROM sync_revisions WHERE state='seen'") > 0);
    word(&b, "w2", "gone");
    assert_eq!(count(&b, "SELECT count(*) FROM sync_revisions WHERE state='seen' AND object_key LIKE 'v:word%'"), 0);
    quiesce(&[&a, &b]);
    assert_eq!(count(&b, "SELECT count(*) FROM vocabulary_answer_log"), 1);
}
#[test]
fn an_expired_copy_is_remembered_and_never_delivered_again() {
    let (a, b) = (database(), database());
    attempt(&a, "x", "from a");
    attempt(&b, "x", "from b");
    quiesce(&[&a, &b]);
    let copies = |c: &Connection| count(c, "SELECT count(*) FROM sync_revisions WHERE state='kept'");
    assert_eq!(copies(&a) + copies(&b), 2);
    for m in [&a, &b] {
        db::prune(m, "2027-03-01T00:00:00Z".parse().unwrap()).unwrap();
        assert_eq!(copies(m), 0);
        assert_eq!(count(m, "SELECT count(*) FROM sync_revisions WHERE state='seen' AND payload<>'null'"), 0);
    }
    quiesce(&[&a, &b]);
    assert_eq!(copies(&a) + copies(&b), 0);
}
fn copy_row(c: &Connection, key: &str, n: usize, saved: &str) {
    let r = db::Record::Document { body: json!({"n":n,"k":key}), parents: vec![] };
    c.execute("INSERT INTO sync_revisions VALUES(?1,?2,?3,'kept',?4)", [key, &db::digest(&r).unwrap(), &serde_json::to_string(&r).unwrap(), saved]).unwrap();
}
#[test]
fn prune_enforces_each_limit_and_leaves_markers_alone() {
    let now = "2026-12-14T00:00:00Z".parse().unwrap();
    // per object
    let c = database();
    for n in 0..6 {
        copy_row(&c, "v:list:z", n, "2026-12-01 00:00:00");
    }
    db::prune(&c, now).unwrap();
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state='kept'"), 3);
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state='seen'"), 3);
    // age
    let c = database();
    copy_row(&c, "v:list:old", 0, "2026-10-01 00:00:00");
    copy_row(&c, "v:list:new", 0, "2026-12-10 00:00:00");
    db::prune(&c, now).unwrap();
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state='kept' AND object_key='v:list:new'"), 1);
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state='kept' AND object_key='v:list:old'"), 0);
    // total count
    let c = database();
    for o in 0..320 {
        copy_row(&c, &format!("v:list:o{o}"), 0, "2026-12-10 00:00:00");
    }
    db::prune(&c, now).unwrap();
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state='kept'"), 300);
    // total size
    let c = database();
    let big = "x".repeat(2 * 1024 * 1024);
    for o in 0..30 {
        let r = db::Record::Document { body: json!({"n":o,"pad":big}), parents: vec![] };
        c.execute("INSERT INTO sync_revisions VALUES(?1,?2,?3,'kept','2026-12-10 00:00:00')", [format!("v:list:b{o}"), db::digest(&r).unwrap(), serde_json::to_string(&r).unwrap()]).unwrap();
    }
    db::prune(&c, now).unwrap();
    let kept = count(&c, "SELECT count(*) FROM sync_revisions WHERE state='kept'");
    assert!((20..=25).contains(&kept), "{kept}");
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state='seen' AND payload<>'null'"), 0);
    // priors: per object and age, newest two always stay
    let c = database();
    for n in 0..12 {
        let day = if n < 6 { "2026-10-01" } else { "2026-12-10" };
        c.execute("INSERT INTO sync_revisions VALUES('v:list:p',?1,'null','prior',?2)", [format!("r{n}"), format!("{day} 00:00:0{}", n % 10)]).unwrap();
    }
    db::prune(&c, now).unwrap();
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state='prior'"), 6);
    // never touched: markers, requests, AI archives and heads
    let c = database();
    for (k, st) in [("v:aiMemory:m", "forget"), ("x:a:q", "request"), ("v:aiCoach:c", "archive"), ("v:list:h", "head")] {
        c.execute("INSERT INTO sync_revisions VALUES(?1,'r','null',?2,'2020-01-01 00:00:00')", [k, st]).unwrap();
    }
    for n in 0..10 {
        c.execute("INSERT INTO sync_revisions VALUES('v:aiCoach:c',?1,'null','prior','2020-01-01 00:00:00')", [format!("p{n}")]).unwrap();
    }
    copy_row(&c, "x:a:q", 5, "2020-01-01 00:00:00");
    db::prune(&c, now).unwrap();
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state IN ('forget','request','archive','head') OR (state='prior' AND object_key LIKE 'v:ai%') OR (state='kept' AND object_key LIKE 'x:%')"), 4 + 10 + 1);
}
#[test]
fn an_unmergeable_schedule_keeps_one_whole_side_in_either_order() {
    use ielts_db::device_sync::merge::{canonical, merge};
    let (a, b) = (json!({"baseline":"junk","days":[1]}), json!({"baseline":{"x":1},"days":"also junk"}));
    let ab = merge("v:schedule:w", &json!(null), &a, &b).body;
    let ba = merge("v:schedule:w", &json!(null), &b, &a).body;
    assert_eq!(canonical(&ab), canonical(&ba));
    assert!(ab == a || ab == b);
}

// ---- real suites and endless sessions ---------------------------------------

fn payload(id: &str) -> serde_json::Value {
    let category = id[..2].to_uppercase();
    json!({"examId":id,"category":category,"frequency":"high","meta":{"category":category,"frequency":"high"},
        "answerKey":{"q1":"TRUE","q2":"A"},"interactionModel":{},"questionGroups":[]})
}
/// A machine that has the same three reading assets as every other one.
fn reader() -> (Db, tempfile::TempDir) {
    let (c, dir) = (database(), tempfile::tempdir().unwrap());
    for id in ["p1", "p2", "p3"] {
        let path = dir.path().join(format!("{id}.json"));
        std::fs::write(&path, serde_json::to_vec(&payload(id)).unwrap()).unwrap();
        ielts_db::import_asset_payload_file(&c, &path).unwrap();
    }
    (c, dir)
}
fn suite_cmd(key: &str) -> ielts_db::CreateSuiteCommand {
    serde_json::from_value(json!({"flowMode":"stationary","frequencyScope":"all","seed":"s","idempotencyKey":key,
        "sequence":[{"assetId":"p1","title":"P1","category":"P1"},{"assetId":"p2","title":"P2","category":"P2"},{"assetId":"p3","title":"P3","category":"P3"}]})).unwrap()
}
fn passage_cmd(suite: &str, asset: &str, answer: &str, key: &str) -> serde_json::Value {
    json!({"suiteId":suite,"assetId":asset,"answers":{"q1":answer,"q2":"A"},"markedQuestions":[],"questionTimeline":[],"idempotencyKey":key})
}
fn submit(c: &Connection, suite: &str, asset: &str, answer: &str, key: &str) {
    let mut cmd = passage_cmd(suite, asset, answer, key);
    cmd["durationMs"] = 5000.into();
    ielts_db::submit_suite_passage(c, &serde_json::from_value(cmd).unwrap()).unwrap();
}
fn save_draft(c: &Connection, suite: &str, asset: &str, answer: &str, key: &str) {
    ielts_db::save_suite_passage_draft(c, &serde_json::from_value(passage_cmd(suite, asset, answer, key)).unwrap()).unwrap();
}
fn status(c: &Connection, suite: &str) -> String {
    serde_json::to_value(ielts_db::get_suite_session(c, suite).unwrap()).unwrap()["status"].as_str().unwrap().to_owned()
}
fn answers_of(c: &Connection, suite: &str, asset: &str) -> serde_json::Value {
    let draft = ielts_db::get_open_reading_draft_for_scope(c, asset, Some(suite)).unwrap().unwrap();
    serde_json::to_value(draft).unwrap()["answers"].clone()
}

#[test]
fn a_suite_travels_between_machines_and_completes_on_the_other() {
    let ((a, _da), (b, _db)) = (reader(), reader());
    let suite = ielts_db::create_suite_session(&a, &suite_cmd("s-1")).unwrap().session_id;
    let key = format!("v:suite:{suite}");
    assert!(live(&a).contains_key(&key));
    submit(&a, &suite, "p1", "TRUE", "k1");
    save_draft(&a, &suite, "p2", "FALSE", "k2");
    assert!(live(&a).contains_key(&key));
    quiesce(&[&a, &b]);
    // B never had this suite: it arrives at once, with the typed answers.
    assert_eq!(status(&b, &suite), "active");
    assert_eq!(answers_of(&b, &suite, "p2")[0]["answer"], "FALSE");
    submit(&b, &suite, "p2", "FALSE", "k3");
    submit(&b, &suite, "p3", "TRUE", "k4");
    assert_eq!(status(&b, &suite), "completed");
    quiesce(&[&a, &b]);
    // A knows the suite, so B's finished version waits until A opens it.
    assert_eq!(count(&a, &format!("SELECT count(*) FROM sync_revisions WHERE object_key='{key}' AND state='pending'")), 1);
    assert_eq!(status(&a, &suite), "completed");
    assert_eq!(count(&a, &format!("SELECT count(*) FROM sync_revisions WHERE object_key='{key}' AND state='pending'")), 0);
    quiesce(&[&a, &b]);
    let events = |c: &Connection| (count(c, "SELECT count(*) FROM learning_events"), count(c, "SELECT count(DISTINCT id) FROM learning_events"));
    assert_eq!(events(&a).0, events(&a).1);
    assert_eq!(events(&a), events(&b));
    assert_eq!(count(&a, "SELECT count(*) FROM attempts"), count(&b, "SELECT count(*) FROM attempts"));
    assert_eq!(count(&a, "SELECT count(*) FROM sync_revisions WHERE state='kept'"), 0);
}
#[test]
fn two_machines_submitting_the_same_passage_differently_keep_both_suites_and_one_copy() {
    let ((a, _da), (b, _db)) = (reader(), reader());
    let suite = ielts_db::create_suite_session(&a, &suite_cmd("s-2")).unwrap().session_id;
    quiesce(&[&a, &b]);
    assert_eq!(status(&b, &suite), "active");
    submit(&a, &suite, "p1", "TRUE", "ka");
    submit(&b, &suite, "p1", "FALSE", "kb");
    quiesce(&[&a, &b]);
    // Opening must not crash or lose anything; the refused version becomes a copy.
    for m in [&a, &b] {
        assert_eq!(status(m, &suite), "active");
        assert_eq!(count(m, "SELECT count(*) FROM sync_revisions WHERE state='pending' AND object_key LIKE 'v:suite:%'"), 0);
    }
    let copies = |c: &Connection| count(c, &format!("SELECT count(*) FROM sync_revisions WHERE state='kept' AND object_key='v:suite:{suite}'"));
    assert_eq!(copies(&a) + copies(&b), 2, "each machine lists the other's version once");
    assert_eq!(count(&a, "SELECT count(*) FROM attempts WHERE mode='suite' AND status='completed'"), 1);
    quiesce(&[&a, &b]);
}
#[test]
fn an_endless_session_travels_but_not_its_open_passage_draft() {
    let ((a, _da), (b, _db)) = (reader(), reader());
    let cmd: ielts_db::CreateEndlessCommand = serde_json::from_value(json!({"seed":"e","idempotencyKey":"e-1"})).unwrap();
    let id = ielts_db::create_endless_session(&a, &cmd).unwrap().id;
    let key = format!("v:endless:{id}");
    assert!(live(&a).contains_key(&key));
    quiesce(&[&a, &b]);
    assert!(db::export(&b, &key).unwrap().is_some());
    let asset = ielts_db::get_endless_session(&a, &id).unwrap().current_asset_id.unwrap();
    let draft: ielts_db::SaveEndlessPassageDraftCommand = serde_json::from_value(json!({"sessionId":id,"assetId":asset,
        "answers":{"q1":"TRUE"},"markedQuestions":[],"questionTimeline":[],"idempotencyKey":"d1"})).unwrap();
    ielts_db::save_endless_passage_draft(&a, &draft).unwrap();
    quiesce(&[&a, &b]);
    // Only the session travels: the open passage's answers stay on the machine that typed them.
    let open = ielts_db::get_open_reading_draft_for_scope(&b, &asset, Some(&id)).unwrap();
    assert!(open.is_none());
}

// ---- completed reading attempts, restore, listening --------------------------

fn reading_attempt(c: &Connection) {
    asset(c, "p");
    c.execute_batch("INSERT INTO attempts(schema_version,id,activity,asset_id,mode,status,started_at,completed_at,score_value,correct_count,question_count,created_at,updated_at)
        VALUES(1,'r','reading','p','single','completed','2026-12-10','2026-12-10',1,1,2,'2026-12-10T00:00:00Z','2026-12-10T00:00:00Z');
        INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct,weight,question_kind,change_count,visit_count,elapsed_ms,marked)
        VALUES('r','q1','\"X\"',1,1,'tfng',0,0,0,0)").unwrap();
}
#[test]
fn the_same_reading_submission_joins_and_a_different_one_keeps_one_copy() {
    let (a, b) = (database(), database());
    reading_attempt(&a);
    reading_attempt(&b);
    b.execute("UPDATE attempts SET score_value=2,correct_count=2,updated_at='2026-12-14T00:00:00Z'", []).unwrap();
    converge(&[&a, &b]);
    let score = |c: &Connection| c.query_row("SELECT score_value FROM attempts WHERE id='r'", [], |r| r.get::<_, f64>(0)).unwrap();
    assert_eq!((score(&a), score(&b)), (2.0, 2.0));
    b.execute("UPDATE attempt_answers SET answer_json='\"Y\"'", []).unwrap();
    b.execute("UPDATE learning_events SET updated_at=updated_at", []).unwrap();
    quiesce(&[&a, &b]);
    let (copies_a, copies_b) = (count(&a, "SELECT count(*) FROM sync_revisions WHERE state='kept'"), count(&b, "SELECT count(*) FROM sync_revisions WHERE state='kept'"));
    assert_eq!((copies_a, copies_b), (1, 1));
    let answer = |c: &Connection| c.query_row("SELECT answer_json FROM attempt_answers", [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!((answer(&a).as_str(), answer(&b).as_str()), ("\"X\"", "\"Y\""));
}
#[test]
fn restoring_the_wrong_copy_first_then_the_right_one_loses_nothing() {
    let c = database();
    draft(&c);
    let k = "v:draft:d";
    db::published(&c, "test", k, &get(&c, k)).unwrap();
    let keep = |text: &str| -> String {
        write(&c, text);
        let r = get(&c, k);
        let hash = db::digest(&r).unwrap();
        c.execute("INSERT INTO sync_revisions VALUES(?1,?2,?3,'kept','2026-12-01 00:00:00')", [k, &hash, &serde_json::to_string(&r).unwrap()]).unwrap();
        hash
    };
    let (first, second) = (keep("first"), keep("second"));
    write(&c, "current");
    db::restore(&c, "test", k, &second).unwrap();
    assert_eq!(essay(&c), "second");
    db::restore(&c, "test", k, &first).unwrap();
    assert_eq!(essay(&c), "first");
    let texts: Vec<String> = {
        let mut q = c.prepare("SELECT payload FROM sync_revisions WHERE state='kept' AND object_key=?1").unwrap();
        let rows: Vec<String> = q.query_map([k], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
        rows
    };
    for wanted in ["current", "second"] {
        assert!(texts.iter().any(|t| t.contains(&format!("\"content_text\":\"{wanted}\""))), "{wanted} was lost");
    }
}
#[test]
fn review_lists_copies_before_removals_and_says_what_restoring_does() {
    let c = database();
    for n in 0..12 {
        attempt(&c, &format!("gone{n}"), "x");
    }
    for n in 0..12 {
        ielts_db::history::delete_attempt(&c, &format!("gone{n}")).unwrap();
    }
    copy_row(&c, "v:list:z", 1, "2026-12-01 00:00:00");
    let page = db::review(&c, 0).unwrap();
    assert_eq!(page["items"][0]["kind"], "copy");
    assert_eq!(page["items"][0]["restore"], "live");
    assert_eq!(page["items"][1]["kind"], "removed");
    assert_eq!(page["items"][1]["restore"], "none");
    // A read-only archive can never be restored, even if a row slipped in.
    let r = db::Record::Document { body: json!({"id":"m","status":"active"}), parents: vec![] };
    let hash = db::digest(&r).unwrap();
    c.execute("INSERT INTO sync_revisions VALUES('v:aiMemory:m',?1,?2,'kept','2026-12-01 00:00:00')", [&hash, &serde_json::to_string(&r).unwrap()]).unwrap();
    assert!(db::restore(&c, "test", "v:aiMemory:m", &hash).is_err());
}
#[test]
fn a_listening_resume_position_arrives_when_the_draft_is_opened() {
    let (a, b) = (database(), database());
    for m in [&a, &b] {
        m.execute_batch("INSERT INTO practice_assets(schema_version,id,activity,source_kind,title,fingerprint,created_at,updated_at) VALUES(1,'l1','listening','builtin','t','fp','now','now');
            INSERT INTO attempts(schema_version,id,activity,asset_id,mode,status,started_at,created_at,updated_at) VALUES(1,'ld','listening','l1','single','draft','2026-12-10','2026-12-10T00:00:00Z','2026-12-10T00:00:00Z')").unwrap();
        ielts_db::upsert_setting(m, "listening_draft", "ld", &json!({"part":1,"questionId":null,"audioPositionMs":1000})).unwrap();
    }
    let k = "v:draft:ld";
    for m in [&a, &b] {
        db::published(m, "test", k, &get(m, k)).unwrap();
    }
    ielts_db::upsert_setting(&a, "listening_draft", "ld", &json!({"part":3,"questionId":null,"audioPositionMs":30000})).unwrap();
    a.execute("UPDATE attempts SET updated_at='2026-12-14T00:00:00Z'", []).unwrap();
    quiesce(&[&a, &b]);
    let at = |c: &Connection| ielts_db::listening::attempt::get_open_listening_draft_with_position(c, "l1").unwrap().unwrap().resume_position.unwrap().audio_position_ms;
    assert_eq!(at(&a), 30000);
    assert_eq!(at(&b), 30000);
}

fn listening_version(answer: &str, status: &str, visits: i64) -> Db {
    let c = database();
    c.execute("INSERT INTO practice_assets(schema_version,id,activity,source_kind,title,fingerprint,created_at,updated_at)
        VALUES(1,'l1','listening','builtin','t','fp','now','now')", []).unwrap();
    c.execute("INSERT INTO attempts(schema_version,id,activity,asset_id,mode,status,started_at,created_at,updated_at)
        VALUES(1,'ld','listening','l1','single',?1,'now','now','2020-01-01T00:00:00Z')", [status]).unwrap();
    c.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,visit_count)
        VALUES('ld','q1',?1,?2)", params![json!(answer).to_string(), visits]).unwrap();
    c
}

fn copy_texts(c: &Connection) -> Vec<String> {
    let page = db::review_section(c, 0, Some("copies")).unwrap();
    let mut texts: Vec<_> = page["items"].as_array().unwrap().iter().map(|row| {
        assert_eq!(row["restore"], "text");
        let key = row["key"].as_str().unwrap();
        let revision = row["revision"].as_str().unwrap();
        assert!(db::restore(c, "test", key, revision).is_err());
        db::copy_text(c, "test", key, revision).unwrap()
    }).collect();
    texts.sort();
    texts
}

#[test]
fn remote_submission_settles_both_keys_and_only_archives_distinct_answers() {
    for (mine, waiting, expected) in [
        ("", "final", vec![]),
        ("mine", "mine", vec!["q1\tmine"]),
        ("mine", "peer", vec!["q1\tmine", "q1\tpeer"]),
    ] {
        let c = listening_version(mine, "draft", 1);
        let peer = listening_version(waiting, "draft", 2);
        let checkpoint = get(&peer, "v:draft:ld");
        settle(&c, "v:draft:ld", &checkpoint);
        assert_eq!(db::counts(&c).unwrap().drafts, 1);
        let done = get(&listening_version("final", "completed", 3), "a:ld");
        deliver(&c, "a:ld", &done).unwrap();
        assert_eq!((pending(&c, "v:draft:ld"), pending(&c, "a:ld")), (0, 0));
        assert_eq!(copy_texts(&c), expected);
        settle(&c, "v:draft:ld", &checkpoint);
        let revisited = get(&listening_version(waiting, "draft", 10), "v:draft:ld");
        settle(&c, "v:draft:ld", &revisited);
        settle(&c, "a:ld", &done);
        assert_eq!(copy_texts(&c), expected);
        assert_eq!(db::counts(&c).unwrap().drafts, 0);
        assert_eq!(db::digest(&get(&c, "a:ld")).unwrap(), db::digest(&done).unwrap());
        assert!(db::export(&c, "v:draft:ld").unwrap().is_none());
    }
}

#[test]
fn deferred_submission_keeps_both_keys_until_the_editor_goes_idle() {
    let c = listening_version("mine", "active", 1);
    c.execute("UPDATE attempts SET updated_at=?1", [chrono::Utc::now().to_rfc3339()]).unwrap();
    let checkpoint = get(&listening_version("peer", "draft", 1), "v:draft:ld");
    let done = get(&listening_version("final", "completed", 2), "a:ld");
    settle(&c, "v:draft:ld", &checkpoint);
    settle(&c, "a:ld", &done);
    assert_eq!(db::release_held(&c, "test").unwrap(), 0);
    assert_eq!((pending(&c, "v:draft:ld"), pending(&c, "a:ld")), (1, 1));
    c.execute("UPDATE attempts SET updated_at='2020-01-01T00:00:00Z'", []).unwrap();
    assert_eq!(db::release_held(&c, "test").unwrap(), 1);
    assert_eq!((pending(&c, "v:draft:ld"), pending(&c, "a:ld")), (0, 0));
    assert_eq!(copy_texts(&c), ["q1\tmine", "q1\tpeer"]);
    settle(&c, "v:draft:ld", &checkpoint);
    assert_eq!(db::release_held(&c, "test").unwrap(), 0);
}

#[test]
fn late_checkpoint_after_submission_is_copyable_without_reopening_the_attempt() {
    let c = listening_version("final", "completed", 1);
    let late = get(&listening_version("other", "draft", 1), "v:draft:ld");
    for _ in 0..2 {
        settle(&c, "v:draft:ld", &late);
        assert_eq!(copy_texts(&c), ["q1\tother"]);
        assert_eq!(db::counts(&c).unwrap().drafts, 0);
        assert_eq!(count(&c, "SELECT count(*) FROM attempts WHERE status='completed'"), 1);
    }
}

#[test]
fn maintenance_settles_legacy_orphaned_checkpoints_even_without_pairing() {
    let c = listening_version("final", "completed", 1);
    let old = get(&listening_version("recover", "draft", 2), "v:draft:ld");
    c.execute("INSERT INTO sync_revisions VALUES('v:draft:ld',?1,?2,'pending','2020-01-01')",
        params![db::digest(&old).unwrap(), serde_json::to_string(&old).unwrap()]).unwrap();
    unpair(&c);
    for _ in 0..2 {
        db::prune(&c, chrono::Utc::now()).unwrap();
        let counts = db::counts(&c).unwrap();
        assert_eq!((counts.drafts, counts.copies), (0, 1));
    }
    c.execute("INSERT INTO sync_binding VALUES(1,'test',1)", []).unwrap();
    assert_eq!(copy_texts(&c), ["q1\trecover"]);
}

#[test]
fn a_round_checkpoint_follows_the_answer_row_and_never_changes_the_flag_resolution() {
    use ielts_db::device_sync::merge::merge;
    let row = |q: &str, text: &str, mark: i64| {
        json!(["r",q,json!(text).to_string(),null,1,"text",0,1,0,mark,null])
    };
    let base = json!({
        "answers":{"q1":row("q1","old",0),"q2":row("q2","start",0)},
        "timelineState":{"changeCountVersion":2}
    });
    let mut a = base.clone();
    a["updated_at"] = json!("2026-12-12T00:00:00Z");
    a["answers"]["q1"] = row("q1","typed",0);
    a["timelineState"]["editing"] = json!({"q1":{"from":"old","currentHash":"a"}});
    let mut b = base.clone();
    b["updated_at"] = json!("2026-12-13T00:00:00Z");
    b["answers"]["q1"] = row("q1","old",1);
    b["answers"]["q2"] = row("q2","other",0);
    b["timelineState"]["editing"] = json!({"q2":{"from":"start","currentHash":"b"}});
    for (left, right) in [(&a, &b), (&b, &a)] {
        let mixed = merge("v:draft:r", &base, left, right);
        assert!(mixed.loser.is_none());
        assert_eq!(mixed.body["answers"]["q1"], row("q1","typed",1));
        assert_eq!(mixed.body["timelineState"]["editing"], json!({
            "q1":{"from":"old","currentHash":"a"},"q2":{"from":"start","currentHash":"b"}
        }));
    }
    b["answers"]["q1"] = row("q1","winning",1);
    b["timelineState"]["editing"]["q1"] = json!({"from":"different","currentHash":"winner"});
    for (left, right) in [(&a, &b), (&b, &a)] {
        let conflict = merge("v:draft:r", &base, left, right);
        assert_eq!(conflict.body["answers"], b["answers"]);
        assert_eq!(conflict.body["timelineState"], b["timelineState"]);
        assert!(conflict.loser.is_some());
    }
}

#[test]
fn legacy_drafts_omit_timeline_state_and_an_open_edit_can_finish_on_a_peer() {
    use ielts_db::reading::get_open_reading_draft_with_timer;
    let ((a, _dir), (b, _other_dir)) = (reader(), reader());
    let k = "v:draft:practice";
    let mut cmd = json!({
        "attemptId":"practice","assetId":"p1","answers":{"q1":"TR "},"idempotencyKey":"save",
        "questionTimeline":[{"questionId":"q1","visitCount":1,"elapsedMs":25,"changeCount":0}]
    });
    let old: ielts_db::reading::ReadingDraftCommand = serde_json::from_value(cmd.clone()).unwrap();
    assert_eq!(json!(old)["questionTimeline"], cmd["questionTimeline"]);
    ielts_db::save_reading_draft(&a, &old).unwrap();
    let legacy = get(&a, k);
    let db::Record::Document { body, .. } = &legacy else { panic!("expected draft") };
    assert!(body.get("timelineState").is_none());
    deliver(&b, k, &legacy).unwrap();
    assert_eq!(db::digest(&get(&b, k)).unwrap(), db::digest(&legacy).unwrap());
    let open = || get_open_reading_draft_with_timer(&b, "p1", None, None).unwrap().unwrap();
    assert!(open().timeline_state.is_none());
    db::published(&a, "test", k, &legacy).unwrap();
    cmd["questionTimeline"][0]["changeCountVersion"] = json!(2);
    cmd["questionTimeline"][0]["editingFrom"] = json!("");
    cmd["answers"]["q1"] = json!("TRU ");
    ielts_db::save_reading_draft(&a, &serde_json::from_value(cmd.clone()).unwrap()).unwrap();
    let checkpoint = get(&a, k);
    settle(&b, k, &checkpoint);
    let restored = json!(open());
    assert_eq!(restored["attempt"]["answers"][0]["answer"], "TRU ");
    assert_eq!(restored["attempt"]["answers"][0]["changeCount"], 0);
    assert_eq!(restored["timelineState"]["editing"]["q1"]["from"], "");
    assert_eq!(db::digest(&get(&b, k)).unwrap(), db::digest(&checkpoint).unwrap());
    cmd["answers"]["q1"] = json!("TRUE");
    cmd["idempotencyKey"] = json!("finish");
    cmd["questionTimeline"][0].as_object_mut().unwrap().remove("editingFrom");
    let finish = serde_json::from_value(cmd).unwrap();
    for replay in [false, true] {
        assert_eq!(ielts_db::submit_reading_attempt(&b, &finish).unwrap().idempotent_replay, replay);
    }
    assert_eq!(count(&b, "SELECT count(*) FROM learning_events WHERE question_id='q1'
        AND json_extract(payload_json,'$.changeCountVersion')=2
        AND json_extract(payload_json,'$.firstTryCorrect')=1"), 1);
    a.execute("UPDATE attempts SET updated_at='2020-01-01T00:00:00Z' WHERE id='practice'", []).unwrap();
    let done = get(&b, "a:practice");
    deliver(&a, "a:practice", &done).unwrap();
    let state: String = a.query_row("SELECT response_json FROM attempt_idempotency
        WHERE scope='practice.timeline' AND attempt_id='practice'", [], |r| r.get(0)).unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&state).unwrap(), json!({"changeCountVersion":2}));
    assert_eq!(db::digest(&get(&a, "a:practice")).unwrap(), db::digest(&done).unwrap());
    assert!(ielts_db::learning_events_verify(&a).unwrap().consistent);
}

#[test]
fn local_reading_submission_settles_the_pending_answers_once() {
    let ((c, _dir), (peer, _other_dir)) = (reader(), reader());
    let command = |answer: &str, token: &str| json!({
        "attemptId":"practice", "assetId":"p1", "answers":{"q1":answer}, "idempotencyKey":token,
    });
    for (db, answer) in [(&c, "TRUE"), (&peer, "FALSE")] {
        ielts_db::save_reading_draft(db, &serde_json::from_value(command(answer, "save")).unwrap()).unwrap();
    }
    let k = "v:draft:practice";
    let checkpoint = get(&peer, k);
    settle(&c, k, &checkpoint);
    assert_eq!(pending(&c, k), 1);
    let cmd = serde_json::from_value(command("TRUE", "submit")).unwrap();
    for replay in [false, true] {
        assert_eq!(ielts_db::submit_reading_attempt(&c, &cmd).unwrap().idempotent_replay, replay);
        assert_eq!(pending(&c, k), 0);
        assert!(copy_texts(&c).iter().any(|s| s.contains("FALSE")));
        settle(&c, k, &checkpoint);
        assert_eq!(kept(&c), 1);
        assert_eq!(count(&c, "SELECT count(*) FROM learning_events WHERE event_type='attempt_completed'"), 1);
    }
}

#[test]
fn local_submit_and_both_pending_keys_commit_or_roll_back_together() {
    let (c, peer, other) = (database(), database(), database());
    draft(&c);
    draft(&peer);
    write(&peer, "peer checkpoint");
    c.execute("UPDATE writing_drafts SET updated_at=?1", [chrono::Utc::now().to_rfc3339()]).unwrap();
    let checkpoint = get(&peer, "v:draft:d");
    settle(&c, "v:draft:d", &checkpoint);
    attempt(&other, "d", "peer submission");
    settle(&c, "a:d", &get(&other, "a:d"));
    let cmd = ielts_domain::dto::SubmitAttemptCommand {
        attempt_id: "d".into(), idempotency_key: "one-submit".into(),
    };
    c.execute_batch("CREATE TRIGGER fail_receipt BEFORE INSERT ON attempt_idempotency
        BEGIN SELECT RAISE(ABORT,'receipt unavailable'); END;").unwrap();
    assert!(ielts_db::submit_writing_attempt(&c, &cmd).is_err());
    assert_eq!((pending(&c, "v:draft:d"), pending(&c, "a:d"), kept(&c)), (1, 1, 0));
    c.execute_batch("DROP TRIGGER fail_receipt").unwrap();
    for _ in 0..2 {
        ielts_db::submit_writing_attempt(&c, &cmd).unwrap();
        settle(&c, "v:draft:d", &checkpoint);
        assert_eq!((pending(&c, "v:draft:d"), pending(&c, "a:d")), (0, 0));
        assert_eq!(copy_texts(&c), ["peer checkpoint", "peer submission"]);
        assert_eq!(essay(&c), "one\ntwo");
        assert_eq!(count(&c, "SELECT count(*) FROM attempt_idempotency WHERE scope='writing.submit'"), 1);
    }
}

// ---- the development layout of schema 11, as it really was --------------------

/// Take a new database back to schema 11.
fn forget_twelve(c: &Connection) {
    c.execute_batch("DROP TABLE practice_set_session_items; DROP TABLE practice_set_sessions;
        DROP TABLE practice_set_items; DROP TABLE practice_sets; DROP TABLE authored_versions;
        DROP TABLE authored_exams; DELETE FROM schema_migrations WHERE version=12").unwrap();
}
/// A database file in the layout commit d9d83943 created, with learning rows,
/// pairing state and copies in it.
fn old_layout_file(path: &std::path::Path) {
    let c = ielts_db::migrate::open_and_migrate(path).unwrap();
    forget_twelve(&c);
    let mut q = c.prepare("SELECT name FROM sqlite_schema WHERE type='trigger' AND name LIKE 'sync\\_%' ESCAPE '\\'").unwrap();
    let triggers: Vec<String> = q.query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
    drop(q);
    for t in triggers {
        c.execute_batch(&format!("DROP TRIGGER \"{t}\"")).unwrap();
    }
    c.execute_batch("DROP TABLE receipt_pools; DROP TABLE chart_files;").unwrap();
    for t in ["sync_layout", "sync_revisions", "sync_schedules", "sync_focus", "sync_grants", "sync_origins", "sync_changes", "sync_binding"] {
        c.execute_batch(&format!("DROP TABLE {t}")).unwrap();
    }
    c.execute_batch(include_str!("fixtures/schema11_dev_layout.sql")).unwrap();
}
fn schema_text(c: &Connection) -> Vec<(String, String, String)> {
    let mut q = c.prepare("SELECT type,name,coalesce(sql,'') FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%' ORDER BY type,name").unwrap();
    // The checkout may use CRLF, the fixture does not: only the text matters.
    let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?.replace("\r\n", "\n")))).unwrap().map(|x| x.unwrap()).collect();
    rows
}
fn learning_rows(c: &Connection) -> Vec<String> {
    let mut out = vec![];
    for q in ["SELECT id||term FROM vocabulary_items ORDER BY id", "SELECT id||item_id FROM vocabulary_answer_log", "SELECT list_id||item_id FROM vocabulary_list_metadata",
        "SELECT value_json FROM settings WHERE key='vocabulary-custom-lists'", "SELECT id||content_text FROM attempts"] {
        let mut s = c.prepare(q).unwrap();
        out.extend(s.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|x| x.unwrap()));
    }
    out
}
#[test]
fn the_development_layout_of_schema_eleven_upgrades_in_a_file_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live.db");
    old_layout_file(&path);
    let before = {
        let c = Connection::open(&path).unwrap();
        assert_eq!(ielts_db::schema_state(&c).unwrap(), ielts_db::SchemaState::Upgradable(11));
        learning_rows(&c)
    };
    let c = ielts_db::migrate::open_and_migrate(&path).unwrap();
    assert_eq!(learning_rows(&c), before);
    assert_eq!(ielts_db::schema_state(&c).unwrap(), ielts_db::SchemaState::Current);
    let fresh = database();
    let (got, want) = (schema_text(&c), schema_text(&fresh));
    let missing: Vec<_> = want.iter().filter(|x| !got.contains(x)).map(|x| (&x.0, &x.1)).collect();
    let extra: Vec<_> = got.iter().filter(|x| !want.contains(x)).map(|x| (&x.0, &x.1)).collect();
    assert!(missing.is_empty() && extra.is_empty(), "missing {missing:?} extra {extra:?}");
    let violations: i64 = c.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    assert_eq!(violations, 0);
    // Pairing state is gone; copies, markers and requests stay; word copies do not (they name local ids).
    assert_eq!(count(&c, "SELECT count(*) FROM sync_binding"), 0);
    assert_eq!(count(&c, "SELECT count(*) FROM sync_changes"), 0);
    let keys = |state: &str| -> Vec<String> {
        let mut q = c.prepare("SELECT object_key FROM sync_revisions WHERE state=?1 ORDER BY object_key").unwrap();
        let rows = q.query_map([state], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
        rows
    };
    assert_eq!(keys("kept"), vec!["v:list:l1"]);
    assert_eq!(keys("forget"), vec!["v:aiMemory:m1"]);
    assert_eq!(keys("request"), vec!["x:a:gone"]);
    assert!(keys("head").is_empty() && keys("pending").is_empty());
    assert_eq!(count(&c, "SELECT layout FROM sync_layout"), 3);
    let (schema, rows) = (schema_text(&c), learning_rows(&c));
    let versions: Vec<(i64, String)> = {
        let mut q = c.prepare("SELECT version,applied_at FROM schema_migrations ORDER BY version").unwrap();
        let v = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|x| x.unwrap()).collect();
        v
    };
    let kept_before = keys("kept");
    drop(c);
    let again = ielts_db::migrate::open_and_migrate(&path).unwrap();
    assert_eq!((schema_text(&again), learning_rows(&again)), (schema, rows));
    let after: Vec<(i64, String)> = {
        let mut q = again.prepare("SELECT version,applied_at FROM schema_migrations ORDER BY version").unwrap();
        let v = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|x| x.unwrap()).collect();
        v
    };
    assert_eq!(versions, after);
    assert_eq!(count(&again, "SELECT count(*) FROM sync_revisions WHERE state='kept'"), kept_before.len() as i64);
}

#[test]
fn backups_made_by_schema_nine_ten_and_the_old_eleven_restore_into_the_current_one() {
    let base = include_str!("../../../crates/ielts-db/migrations/0001_baseline.sql");
    let ten = concat!(
        include_str!("../../../crates/ielts-db/migrations/0002_checklist.sql"),
        include_str!("../../../crates/ielts-db/migrations/0002_memory.sql")
    );
    let marker = |v: i64| format!("CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY,name TEXT,applied_at TEXT); INSERT INTO schema_migrations VALUES({v},'x','now');");
    let packages: Vec<(&str, String)> = vec![
        ("nine", format!("{base}{}", marker(9))),
        ("ten", format!("{base}{ten}{}", marker(10))),
        ("old eleven", format!("{base}{ten}{}{}", include_str!("fixtures/schema11_dev_layout.sql"), marker(11))),
    ];
    for (name, ddl) in packages {
        let source = Connection::open_in_memory().unwrap();
        source.execute_batch(&ddl).unwrap();
        if name != "old eleven" {
            attempt(&source, "kept-attempt", "from the old release");
        }
        let package = backup::create_backup_package(&source, name).unwrap();
        assert_eq!(package.manifest.schema_version, 29, "{name}");
        assert!(package.chart_files.is_empty() && package.database.iter().all(|t| t.name != "chart_files" && t.name != "receipt_pools"), "{name}");
        let mut target = database();
        migrate(&mut target.conn).unwrap();
        target.execute("INSERT INTO sync_revisions VALUES('v:word:stale','r','null','head','now')", []).unwrap();
        assert!(backup::import_backup(&target, &package, false).unwrap().ok, "{name}");
        let essay = if name == "old eleven" { "my essay" } else { "from the old release" };
        assert_eq!(count(&target, &format!("SELECT count(*) FROM attempts WHERE content_text='{essay}'")), 1, "{name}");
        // The pairing is gone and nothing in the old layout survives as a base or a word copy.
        assert_eq!(count(&target, "SELECT count(*) FROM sync_binding"), 0, "{name}");
        assert_eq!(count(&target, "SELECT count(*) FROM sync_revisions WHERE state IN ('head','prior','pending','seen') AND object_key NOT LIKE 'v:ai%'"), 0, "{name}");
        assert_eq!(count(&target, "SELECT count(*) FROM sync_revisions WHERE state='kept' AND (object_key LIKE 'v:word%' OR object_key LIKE 'v:note:%vocabulary%')"), 0, "{name}");
        assert_eq!(ielts_db::schema_state(&target).unwrap(), ielts_db::SchemaState::Current);
        let fresh_triggers = count(&database(), "SELECT count(*) FROM sqlite_schema WHERE type='trigger'");
        assert_eq!(count(&target, "SELECT count(*) FROM sqlite_schema WHERE type='trigger'"), fresh_triggers, "{name}");
    }
}

#[test]
fn opening_a_suite_passage_takes_in_the_owner_document_and_readers_do_not() {
    let ((a, _da), (b, _db)) = (reader(), reader());
    let suite = ielts_db::create_suite_session(&a, &suite_cmd("s-3")).unwrap().session_id;
    submit(&a, &suite, "p1", "TRUE", "k0");
    quiesce(&[&a, &b]);
    save_draft(&a, &suite, "p2", "FALSE", "k1");
    quiesce(&[&a, &b]);
    let key = format!("v:suite:{suite}");
    assert_eq!(count(&b, &format!("SELECT count(*) FROM sync_revisions WHERE object_key='{key}' AND state='pending'")), 1);
    // Internal readers leave it waiting.
    ielts_db::modes::suite_review::get_suite_review(&b, &suite).ok();
    assert_eq!(count(&b, &format!("SELECT count(*) FROM sync_revisions WHERE object_key='{key}' AND state='pending'")), 1);
    // The page loads the saved draft first; it must already hold what A typed.
    let draft = ielts_db::get_selected_open_reading_draft(&b, "p2", Some(&suite), None, None).unwrap().unwrap();
    assert_eq!(serde_json::to_value(&draft).unwrap()["attempt"]["answers"][0]["answer"], "FALSE");
    assert_eq!(count(&b, &format!("SELECT count(*) FROM sync_revisions WHERE object_key='{key}' AND state='pending'")), 0);
}

#[test]
fn regrades_made_on_two_machines_are_all_kept_on_both() {
    let (a, b) = (database(), database());
    for m in [&a, &b] {
        attempt(m, "w", "same essay");
    }
    let grade = |c: &Connection, id: &str| {
        c.execute("INSERT INTO writing_evaluations(id,attempt_id,status,stage,rubric_version,prompt_version,result_json,updated_at) VALUES(?1,'w','completed','done','r','p','{}','2026-12-14T00:00:00Z')", [id]).unwrap();
    };
    grade(&a, "eval-a");
    grade(&b, "eval-b");
    converge(&[&a, &b]);
    for m in [&a, &b] {
        assert_eq!(count(m, "SELECT count(*) FROM writing_evaluations WHERE status='completed'"), 2);
    }
}
#[test]
fn answers_of_one_question_merge_per_question_and_the_newer_edit_wins_a_clash() {
    use ielts_db::device_sync::merge::merge;
    let row = |q: &str, a: &str| json!([ "at", q, format!("\"{a}\""), null, 1, "k", 0, 0, 0, 0, null ]);
    let draft = |q1: &str, q2: &str, t: &str| json!({"id":"at","activity":"reading","asset_id":"p","mode":"single","answers":{"q1":row("q1",q1),"q2":row("q2",q2)},"updated_at":t});
    let base = draft("x", "x", "2026-12-01T00:00:00Z");
    let a = draft("A", "x", "2026-12-02T00:00:00Z");
    let b = draft("x", "B", "2026-12-03T00:00:00Z");
    let m = merge("v:draft:at", &base, &a, &b).body;
    assert_eq!((m["answers"]["q1"][2].as_str(), m["answers"]["q2"][2].as_str()), (Some("\"A\""), Some("\"B\"")));
    let clash = draft("C", "x", "2026-12-04T00:00:00Z");
    let m = merge("v:draft:at", &base, &a, &clash).body;
    assert_eq!(m["answers"]["q1"][2].as_str(), Some("\"C\""));
    assert_eq!(merge("v:draft:at", &base, &clash, &a).body, m);
}

// ---- the transport: what a round sends, tells and remembers -----------------

fn pair() -> (Desktop, Desktop) {
    let (mut a, mut b) = (Desktop::new(), Desktop::new());
    a.trust(&b);
    b.trust(&a);
    (a, b)
}

#[test]
fn music_names_survive_restart_shuffle_without_collisions_and_keep_identity_on_unpair() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut members: Vec<_> = (0..members::MAX_MEMBERS).map(|i| Member {
        id: format!("{i:08x}{}", "a".repeat(56)), ..Default::default()
    }).collect();
    let mut names = names::Names::open(path, &members, None);
    assert_eq!(names::MUSIC.into_iter().collect::<std::collections::BTreeSet<_>>().len(), 22);
    assert!(names::MUSIC.contains(&names.local.as_str()));
    for (i, member) in members.iter().enumerate() {
        assert_eq!(names.peers[&member.id], names::MUSIC[i]);
    }
    names.remember(path, &members[0].id, Some("hArDsTyLe"));
    names.rename(path, Some("  学习电脑 🎶  ")).unwrap();
    assert_eq!(names.local, "学习电脑 🎶");
    members.reverse();
    let mut reopened = names::Names::open(path, &members, Some(&"a".repeat(64)));
    assert_eq!(names.local, reopened.local);
    assert_eq!(names.peers, reopened.peers);
    for _ in 0..48 {
        let previous = reopened.local.clone();
        reopened.rename(path, None).unwrap();
        assert_ne!(previous, reopened.local);
        assert!(names::MUSIC.contains(&reopened.local.as_str()));
        assert!(!reopened.peers.values().any(|s| s.eq_ignore_ascii_case(&reopened.local)));
    }
    reopened.retain(path, &members[1..]);
    assert!(!reopened.peers.contains_key(&members[0].id));
    let cleared = names::Names::open(path, &[], None);
    assert_eq!(cleared.local, reopened.local);
    assert!(cleared.peers.is_empty());
    let mut state = Control::default();
    state.view.names = cleared;
    state.reset();
    assert_eq!(state.view.names.local, reopened.local);
}

#[test]
fn names_are_plain_bounded_text_and_a_failed_change_keeps_the_last_good_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let member = Member { id: "f".repeat(64), ..Default::default() };
    let mut book = names::Names::open(path, std::slice::from_ref(&member), None);
    let name = "🎹".repeat(32);
    book.rename(path, Some(&name)).unwrap();
    book.remember(path, &member.id, Some("桌面 🎵"));
    for bad in ["", "   ", "\n", "a\nb", "a\0b", "\u{200b}", "\u{200d}", "\u{00ad}", "\u{2800}", "\u{3164}", "\u{202e}abc", &"学".repeat(33)] {
        assert!(book.rename(path, Some(bad)).is_err());
        book.remember(path, &member.id, Some(bad));
    }
    book.remember(path, &member.id, None);
    assert!(book.rename(&path.join("absent"), Some("Unsaved")).is_err());
    assert_eq!(book.local, name);
    assert_eq!(book.peers[&member.id], "桌面 🎵");
    let saved = names::Names::open(path, std::slice::from_ref(&member), None);
    assert_eq!(book.local, saved.local);
    assert_eq!(book.peers, saved.peers);
}

#[test]
fn name_cache_survives_failed_binding_and_unreadable_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let file = path.join("device-names.json");
    let id = "b".repeat(64);
    let mut book = names::Names::open(path, &[], None);
    book.rename(path, Some("Piano")).unwrap();
    book.remember(path, &id, Some("同桌"));
    let before = std::fs::read(&file).unwrap();
    let unavailable = names::Names::for_binding(path, &Err("keyring unavailable".into()));
    assert_eq!(unavailable.peers[&id], "同桌");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    std::fs::write(&file, b"unreadable").unwrap();
    let mut failed = names::Names::for_binding(path, &Ok(None));
    failed.remember(path, &id, Some("Desk"));
    assert_eq!(std::fs::read(&file).unwrap(), b"unreadable");
    std::fs::write(&file, before).unwrap();
    let unpaired = names::Names::for_binding(path, &Ok(None));
    assert!(unpaired.peers.is_empty());
    assert_eq!(unpaired.local, "Piano");
}

#[test]
fn a_direct_peer_shares_only_its_own_name_over_tls_without_creating_learning_changes() {
    let (mut a, mut b) = pair();
    let mut c = Desktop::new();
    c.trust(&a);
    a.trust(&c);
    let (aid, bid, cid) = (a.cfg.identity.id(), b.cfg.identity.id(), c.cfg.identity.id());
    let rename = |d: &Desktop, name| {
        d.worker.service.state().view.names.rename(d.dir.path(), name).unwrap();
    };
    let labels = |d: &Desktop| d.worker.service.state().view.names.clone();
    rename(&a, Some("琴房"));
    rename(&b, Some("Desk 🎧"));
    rename(&c, Some("Work"));
    a.exchange(&mut b);
    c.exchange(&mut a);
    assert_eq!(labels(&a).peers[&bid], "Desk 🎧");
    assert_eq!(labels(&a).peers[&cid], "Work");
    assert_eq!(labels(&b).peers[&aid], "琴房");
    assert_eq!(labels(&c).peers[&aid], "琴房");
    assert!(!labels(&c).peers.contains_key(&bid));
    rename(&a, None);
    let shuffled = labels(&a).local;
    assert!(names::MUSIC.contains(&shuffled.as_str()));
    b.exchange(&mut a);
    assert_eq!(labels(&b).peers[&aid], shuffled);
    assert_eq!(labels(&c).peers[&aid], "琴房");
    let offline = names::Names::open(c.dir.path(), &c.cfg.members, Some(&cid));
    assert_eq!(offline.peers[&aid], "琴房");
    a.exchange(&mut c);
    assert_eq!(labels(&c).peers[&aid], shuffled);
    assert_eq!(a.cfg.identity.id(), aid);
    assert_eq!(a.cfg.members.iter().map(|m| &m.id).collect::<Vec<_>>(), [&bid, &cid]);
    for d in [&a, &b, &c] {
        assert_eq!(moved(d), (0, 0, 0));
        assert_eq!(told(d), 0);
        assert_eq!(d.worker.watermark().unwrap(), 0);
        assert!(!d.worker.backups.exists());
    }
    a.worker.clear().unwrap();
    assert!(labels(&a).peers.is_empty());
    assert_eq!(labels(&a).local, shuffled);
}
fn lock(d: &Desktop) -> std::sync::MutexGuard<'_, Connection> {
    d.worker.writer.lock().unwrap()
}
fn told(d: &Desktop) -> usize {
    d.notified.load(std::sync::atomic::Ordering::SeqCst)
}
fn last(d: &Desktop) -> Preview {
    d.worker.service.state().view.preview.clone()
}
fn phase(d: &Desktop) -> &'static str {
    d.worker.service.state().view.phase
}
/// Records the last round planned to receive and to send, and what still waits.
fn moved(d: &Desktop) -> (usize, usize, usize) {
    let p = last(d);
    (p.incoming, p.outgoing, p.waiting)
}

#[test]
fn after_convergence_a_round_moves_nothing_and_tells_nobody() {
    let (mut a, mut b) = pair();
    attempt(&lock(&a), "x", "essay");
    a.exchange(&mut b);
    assert_eq!(moved(&b).0, 1);
    assert_eq!(told(&b), 1);
    for _ in 0..2 {
        a.exchange(&mut b);
        assert_eq!((moved(&a), moved(&b)), ((0, 0, 0), (0, 0, 0)));
        assert_eq!((phase(&a), phase(&b)), ("done", "done"));
    }
    assert_eq!((told(&a), told(&b)), (0, 1));
}

#[test]
fn two_versions_of_one_task_are_merged_and_nothing_waits() {
    let (mut a, mut b) = pair();
    lock(&a).execute_batch("INSERT INTO checklist_tasks(id,list_id,title,origin,created_at,updated_at) SELECT 't',id,'old','user','2026-01-01','2026-01-01' FROM checklist_lists LIMIT 1").unwrap();
    a.exchange(&mut b);
    lock(&a).execute("UPDATE checklist_tasks SET status='done',closed_at='2026-12-02T00:00:00Z',updated_at='2026-12-02T00:00:00Z'", []).unwrap();
    lock(&b).execute("UPDATE checklist_tasks SET title='new',updated_at='2026-12-03T00:00:00Z'", []).unwrap();
    for step in 0..3 {
        a.exchange(&mut b);
        assert_eq!((moved(&a).2, moved(&b).2), (0, 0));
        // Applying one side can invalidate a planned return payload. The
        // next comparison delivers the final merged version to both.
        let expected = if step == 0 { "catchingUp" } else { "done" };
        assert_eq!((phase(&a), phase(&b)), (expected, expected));
    }
    for d in [&a, &b] {
        let t: (String, String) = lock(d).query_row("SELECT status,title FROM checklist_tasks", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(t, ("done".into(), "new".into()));
    }
    a.exchange(&mut b);
    assert_eq!((moved(&a), moved(&b)), ((0, 0, 0), (0, 0, 0)));
}

#[test]
fn a_key_deleted_on_one_side_moves_nothing_and_is_not_a_conflict() {
    let (mut a, mut b) = pair();
    attempt(&lock(&a), "x", "essay");
    a.exchange(&mut b);
    ielts_db::history::delete_attempt(&lock(&a), "x").unwrap();
    for _ in 0..2 {
        a.exchange(&mut b);
        assert_eq!((moved(&a), moved(&b)), ((0, 0, 0), (0, 0, 0)));
        assert_eq!((phase(&a), phase(&b)), ("done", "done"));
    }
    assert!(db::export(&b.worker.read, "a:x").unwrap().is_some());
}

#[test]
fn a_record_missing_its_asset_is_offered_once_and_again_after_the_pause_or_now() {
    let (mut a, mut b) = pair();
    b.worker.pause = Duration::from_secs(3600);
    // The reading attempt needs its asset package; b has none.
    reading_attempt(&lock(&a));
    a.exchange(&mut b);
    assert_eq!((moved(&b), phase(&b), phase(&a)), ((1, 0, 1), "pending", "unconfirmed"));
    assert_eq!(moved(&a).1, 1);
    assert!(db::export(&b.worker.read, "a:r").unwrap().is_none());
    // Inside the pause: not offered, still reported as waiting.
    a.exchange(&mut b);
    assert_eq!((moved(&b), moved(&a).1, phase(&b)), ((0, 0, 1), 0, "pending"));
    assert_eq!((phase(&a), last(&a).unconfirmed), ("unconfirmed", 1));
    // After the pause it is offered again.
    b.worker.pause = Duration::ZERO;
    a.exchange(&mut b);
    assert_eq!(moved(&b).0, 1);
    // "Retry now" clears the memory.
    b.worker.pause = Duration::from_secs(3600);
    a.exchange(&mut b);
    assert_eq!(moved(&b).0, 1);
    a.exchange(&mut b);
    assert_eq!(moved(&b).0, 0);
    b.worker.forget_failures();
    a.exchange(&mut b);
    assert_eq!(moved(&b).0, 1);
    // The asset arrives: the record lands, pages are told, nothing waits.
    let before = told(&b);
    asset(&lock(&b), "p");
    b.worker.forget_failures();
    a.exchange(&mut b);
    assert_eq!((moved(&b).2, phase(&b), told(&b)), (0, "done", before + 1));
    assert_eq!((phase(&a), last(&a).unconfirmed), ("done", 0));
    assert!(db::export(&b.worker.read, "a:r").unwrap().is_some());
}

#[test]
fn held_submissions_are_released_without_a_peer_and_pages_are_told() {
    let a = Desktop::new();
    let generation = a.cfg.generation.clone();
    draft(&lock(&a));
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    lock(&a).execute("UPDATE writing_drafts SET updated_at=?1", [&now]).unwrap();
    lock(&a).execute("UPDATE attempts SET updated_at=?1", [&now]).unwrap();
    let other = database();
    attempt(&other, "d", "submitted");
    let r = get(&other, "a:d");
    import_outcome(&lock(&a), &generation, "a:d", &db::digest(&r).unwrap(), &r);
    a.worker.settle_held(&generation, 0).unwrap();
    assert_eq!((told(&a), a.worker.service.state().view.counts.drafts), (0, 0));
    lock(&a).execute("UPDATE writing_drafts SET updated_at='2020-01-01T00:00:00Z'", []).unwrap();
    lock(&a).execute("UPDATE attempts SET updated_at='2020-01-01T00:00:00Z'", []).unwrap();
    a.worker.settle_held(&generation, 0).unwrap();
    assert_eq!(told(&a), 1);
    assert_eq!(db::digest(&get(&lock(&a), "a:d")).unwrap(), db::digest(&r).unwrap());
    // A busy writer is skipped, never waited for.
    let guard = lock(&a);
    a.worker.settle_held(&generation, 0).unwrap();
    drop(guard);
}

fn queue_submissions(d: &Desktop, order: &[&str]) {
    let other = database();
    let c = lock(d);
    let now = chrono::Utc::now().to_rfc3339();
    for conn in [&*c, &*other] {
        conn.execute("INSERT INTO practice_assets(schema_version,id,activity,source_kind,title,fingerprint,created_at,updated_at)
            VALUES(1,'topic','writing','builtin','topic','fp','now','now')", []).unwrap();
    }
    for &id in order {
        c.execute("INSERT INTO attempts(schema_version,id,activity,mode,status,started_at,created_at,updated_at)
            VALUES(1,?1,'writing','freeform','draft','now','now',?2)", params![id, now]).unwrap();
        c.execute("INSERT INTO writing_drafts(attempt_id,content_text,updated_at) VALUES(?1,'essay',?2)",
            params![id, now]).unwrap();
        attempt(&other, id, if id == "changed" { "new topic" } else { "essay" });
        if id == "changed" {
            other.execute("UPDATE attempts SET mode='bank',asset_id='topic' WHERE id=?1", [id]).unwrap();
        }
        other.execute("INSERT INTO writing_evaluations(id,attempt_id,status,stage,rubric_version,prompt_version,updated_at)
            VALUES('grade-'||?1,?1,'completed','done','r','p','now')", [id]).unwrap();
        let key = format!("a:{id}");
        let item = get(&other, &key);
        let outcome = import_outcome(&c, &d.cfg.generation, &key, &db::digest(&item).unwrap(), &item);
        assert_eq!(outcome, db::Outcome::Settled);
    }
    c.execute_batch("UPDATE attempts SET updated_at='2020-01-01T00:00:00Z';
        UPDATE writing_drafts SET updated_at='2020-01-01T00:00:00Z'").unwrap();
}

#[test]
fn changed_topic_never_blocks_other_held_submissions_or_duplicates_grades() {
    for order in [["changed", "one", "two"], ["one", "changed", "two"], ["one", "two", "changed"]] {
        let d = Desktop::new();
        queue_submissions(&d, &order);
        let c = &d.worker.read;
        assert_eq!(db::counts(c).unwrap().submissions, 3);
        d.worker.settle_held(&d.cfg.generation, 0).unwrap();
        assert_eq!(told(&d), 1);
        let counts = db::counts(c).unwrap();
        assert_eq!((counts.submissions, counts.copies), (0, 1));
        assert_eq!(count(c, "SELECT count(*) FROM attempts WHERE status='completed'"), 2);
        assert_eq!(count(c, "SELECT count(*) FROM attempts WHERE id='changed' AND mode='freeform' AND status='draft'"), 1);
        let copy = &db::review_section(c, 0, Some("copies")).unwrap()["items"][0];
        assert_eq!(copy["key"], "a:changed");
        assert_eq!(db::copy_text(c, &d.cfg.generation, "a:changed", copy["revision"].as_str().unwrap()).unwrap(), "new topic");
        d.worker.settle_held(&d.cfg.generation, 0).unwrap();
        assert_eq!(told(&d), 1);
        assert_eq!(count(c, "SELECT count(*) FROM writing_evaluations"), 2);
    }
}

#[test]
fn failed_held_write_rolls_back_only_that_entry_and_retains_its_original_frame() {
    let d = Desktop::new();
    queue_submissions(&d, &["one", "two"]);
    attempt(&lock(&d), "another", "existing");
    lock(&d).execute("INSERT INTO writing_evaluations(id,attempt_id,status,stage,rubric_version,prompt_version,updated_at)
        VALUES('grade-one','another','completed','done','r','p','now')", []).unwrap();
    let c = &d.worker.read;
    assert_eq!(db::release_held(&lock(&d), &d.cfg.generation).unwrap(), 1);
    assert_eq!(count(c, "SELECT count(*) FROM attempts WHERE id='one' AND status='draft'"), 1);
    assert_eq!(count(c, "SELECT count(*) FROM attempts WHERE id='two' AND status='completed'"), 1);
    assert_eq!(count(c, "SELECT count(*) FROM writing_evaluations WHERE attempt_id='another'"), 1);
    assert_eq!(count(c, "SELECT count(*) FROM sync_revisions WHERE object_key='a:one' AND state='kept'"), 1);
    assert_eq!(db::counts(c).unwrap().submissions, 0);
}

#[test]
fn missing_asset_waits_until_available_without_retiring_the_submission() {
    let (a, b) = (database(), database());
    reading_attempt(&a);
    let record = get(&a, "a:r");
    b.execute("INSERT INTO sync_revisions VALUES('a:r',?1,?2,'pending','now')",
        params![db::digest(&record).unwrap(), serde_json::to_string(&record).unwrap()]).unwrap();
    assert_eq!(db::release_held(&b, "test").unwrap(), 0);
    assert_eq!(pending(&b, "a:r"), 1);
    asset(&b, "p");
    assert_eq!(db::release_held(&b, "test").unwrap(), 1);
    assert_eq!(pending(&b, "a:r"), 0);
    assert_eq!(db::release_held(&b, "test").unwrap(), 0);
}

#[test]
fn aborted_held_pass_reports_prior_commits_and_leaves_remaining_work_queued() {
    for failure in ["binding", "database"] {
        let d = Desktop::new();
        lock(&d).execute("INSERT INTO sync_revisions VALUES('a:bad','bad','null','pending','2000-01-01')", []).unwrap();
        queue_submissions(&d, &["one", "two", "three"]);
        let trigger = if failure == "binding" {
            "CREATE TRIGGER interrupt AFTER UPDATE ON attempts WHEN NEW.id='one'
             BEGIN UPDATE sync_binding SET generation='new'; END;"
        } else {
            "CREATE TRIGGER interrupt BEFORE UPDATE ON attempts WHEN NEW.id='two'
             BEGIN SELECT RAISE(ABORT,'writer failed'); END;"
        };
        lock(&d).execute_batch(trigger).unwrap();
        assert!(d.worker.settle_held(&d.cfg.generation, 0).is_err());
        assert_eq!(told(&d), 1);
        let c = &d.worker.read;
        assert_eq!(db::counts(c).unwrap().submissions, 2);
        assert_eq!(count(c, "SELECT count(*) FROM attempts WHERE status='completed'"), 1);
        let copy = &db::review_section(c, 0, Some("copies")).unwrap()["items"][0];
        assert_eq!(copy["key"], "a:bad");
        assert_eq!(copy["restore"], "none");
    }
}

#[test]
fn pruning_runs_without_a_pairing_when_due_when_asked_and_never_blocks() {
    let a = Desktop::new();
    a.worker.clear().unwrap();
    for n in 0..5 {
        copy_row(&lock(&a), "v:list:o", n, "2026-12-10 00:00:00");
    }
    let copies = |d: &Desktop| count(&lock(d), "SELECT count(*) FROM sync_revisions WHERE state='kept'");
    a.worker.recount();
    assert_eq!(a.worker.service.state().view.counts.copies, 5);
    // Not due yet: nothing happens.
    a.worker.maintain();
    assert_eq!(copies(&a), 5);
    // A busy writer postpones it and keeps the request.
    a.worker.service.prune_soon();
    let guard = lock(&a);
    a.worker.maintain();
    drop(guard);
    assert_eq!((copies(&a), a.worker.service.state().prune), (5, true));
    a.worker.maintain();
    assert_eq!((copies(&a), a.worker.service.state().prune), (3, false));
    assert_eq!(a.worker.service.state().view.counts.copies, 3);
    // The daily schedule works the same way.
    for n in 5..9 {
        copy_row(&lock(&a), "v:list:o", n, "2026-12-10 00:00:00");
    }
    *a.worker.next_prune.lock().unwrap() = Instant::now();
    a.worker.maintain();
    assert_eq!(copies(&a), 3);
    assert!(*a.worker.next_prune.lock().unwrap() > Instant::now() + Duration::from_secs(3600));
}

#[test]
fn decisions_keep_their_own_snapshots_and_never_evict_the_pre_sync_one() {
    let a = Desktop::new();
    lock(&a).execute("UPDATE sync_binding SET paired=1", []).unwrap();
    let backups = a.dir.path().join("backups");
    ielts_db::snapshot_before(&a.worker.read, &backups, "sync").unwrap();
    let files = |prefix: &str| {
        std::fs::read_dir(&backups).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with(prefix)).count()
    };
    let decide = |request: serde_json::Value| decide_in(&a.worker.read, &a.worker.writer, &backups, "resolve", &request).unwrap();
    for n in 0..ielts_db::SNAPSHOT_KEEP + 2 {
        let id = format!("x{n}");
        attempt(&lock(&a), &id, "essay");
        let ask = db::Record::Removal { target: format!("a:{id}") };
        let key = format!("x:a:{id}");
        import_record(&lock(&a), &a.cfg.generation, &key, &db::digest(&ask).unwrap(), &ask).unwrap();
        let revision = db::digest(&ask).unwrap();
        // Keeping changes no learning data: no snapshot.
        let before = files("pre-");
        if n == 0 {
            decide(json!({"key":key,"revision":revision,"choice":"keep"}));
            assert_eq!(files("pre-"), before);
            assert!(db::export(&a.worker.read, "a:x0").unwrap().is_some());
            continue;
        }
        let mut row = db::review_section(&a.worker.read, 0, Some("requests")).unwrap()["items"][0].clone();
        assert_eq!(row["key"], key);
        assert_eq!(row["revision"], revision);
        row["choice"] = "delete".into();
        assert!(decide(row));
        assert!(db::export(&a.worker.read, &format!("a:{id}")).unwrap().is_none());
    }
    assert_eq!(files("pre-sync-decision-"), ielts_db::SNAPSHOT_KEEP);
    assert_eq!(files("pre-sync-") - files("pre-sync-decision-"), 1);
}

#[test]
fn a_peer_with_another_protocol_version_is_refused_before_any_data_moves() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let other = thread::spawn(move || {
        let socket = listener.accept().unwrap().0;
        Identity::new().unwrap().connect_as(socket, false, "", wire::PROTOCOL + 1).err().map(|e| e.to_string())
    });
    let socket = TcpStream::connect(endpoint).unwrap();
    let ours = Identity::new().unwrap().connect(socket, true, "").err().map(|e| e.to_string());
    assert_eq!(ours.as_deref(), Some("protocol mismatch"));
    assert_eq!(other.join().unwrap().as_deref(), Some("protocol mismatch"));
}

fn unpair(c: &Connection) {
    c.execute("DELETE FROM sync_binding", []).unwrap();
}

#[test]
fn a_waiting_draft_is_merged_on_open_after_unpairing_and_after_a_backup_round_trip() {
    let (a, b) = (database(), database());
    draft(&a);
    let k = "v:draft:d";
    let base = get(&a, k);
    db::published(&a, "test", k, &base).unwrap();
    deliver(&b, k, &base).unwrap();
    write(&a, "left\ntwo");
    write(&b, "one\nright");
    settle(&b, k, &get(&a, k));
    unpair(&b);
    db::prune(&b, chrono::Utc::now()).unwrap();
    assert_eq!(pending(&b, k), 1);
    let package = backup::create_backup_package(&b, "test").unwrap();
    assert_eq!(package.manifest.schema_version, backup::BACKUP_SCHEMA_VERSION);
    let restored = database();
    assert!(backup::import_backup(&restored, &package, false).unwrap().ok);
    assert_eq!(count(&restored, "SELECT count(*) FROM sync_binding"), 0);
    db::prune(&restored, chrono::Utc::now()).unwrap();
    assert_eq!(pending(&restored, k), 1);
    // The restore dropped the merge base, so only the unpaired original can tell what each side changed.
    assert!(db::adopt_on_open(&b, k).unwrap());
    assert_eq!(essay(&b), "left\nright");
    assert!(db::adopt_on_open(&restored, k).unwrap());
    assert_eq!(pending(&restored, k), 0);
}

#[test]
fn a_draft_merge_that_overwrites_text_leaves_a_copy_that_expires() {
    let (a, b) = (database(), database());
    draft(&a);
    let k = "v:draft:d";
    let base = get(&a, k);
    db::published(&a, "test", k, &base).unwrap();
    deliver(&b, k, &base).unwrap();
    write(&a, "left\ntwo");
    write(&b, "right\ntwo");
    settle(&b, k, &get(&a, k));
    assert!(db::adopt_on_open(&b, k).unwrap());
    assert_eq!(kept(&b), 1);
    expire_all(&b);
    assert_eq!(kept(&b), 0);
}

#[test]
fn removal_requests_waiting_without_a_pairing_are_dropped_and_answered_ones_stay() {
    let c = database();
    attempt(&c, "x", "same");
    deliver(&c, "x:a:x", &db::Record::Removal { target: "a:x".into() }).unwrap();
    copy_row(&c, "x:a:q", 0, "2020-01-01 00:00:00");
    let requests = |c: &Connection| count(c, "SELECT count(*) FROM sync_revisions WHERE state='pending' AND object_key LIKE 'x:%'");
    db::prune(&c, chrono::Utc::now()).unwrap();
    assert_eq!(requests(&c), 1);
    unpair(&c);
    db::prune(&c, chrono::Utc::now()).unwrap();
    assert_eq!(requests(&c), 0);
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state='kept' AND object_key='x:a:q'"), 1);
}

#[test]
fn reading_a_copy_as_text_returns_it_and_changes_nothing() {
    let a = Desktop::new();
    lock(&a).execute("UPDATE sync_binding SET paired=1", []).unwrap();
    attempt(&lock(&a), "x", "the essay as submitted");
    let copy = get(&lock(&a), "a:x");
    let revision = db::digest(&copy).unwrap();
    lock(&a).execute("INSERT INTO sync_revisions VALUES('a:x',?1,?2,'kept','2026-12-01 00:00:00')", [&revision, &serde_json::to_string(&copy).unwrap()]).unwrap();
    let dump = |c: &Connection| {
        let mut q = c.prepare("SELECT object_key||revision||state||saved_at FROM sync_revisions UNION ALL SELECT object_key||serial||removed FROM sync_changes UNION ALL SELECT id||content_text FROM attempts ORDER BY 1").unwrap();
        let rows: Vec<String> = q.query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
        rows
    };
    let before = dump(&lock(&a));
    let request = json!({"key":"a:x","revision":revision});
    assert_eq!(text_in(&a.worker.read, &request).unwrap(), "the essay as submitted");
    assert_eq!(dump(&lock(&a)), before);
    assert!(!a.dir.path().join("backups").exists());
    // A copy that can only be read is never made live.
    assert!(db::restore(&lock(&a), &a.cfg.generation, "a:x", &revision).is_err());
    assert_eq!(dump(&lock(&a)), before);
}

fn pairing_rows(c: &Connection) -> Vec<String> {
    let mut q = c.prepare("SELECT generation||paired FROM sync_binding UNION ALL SELECT object_key||revision||state||saved_at FROM sync_revisions ORDER BY 1").unwrap();
    let rows = q.query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
    rows
}
fn migration_rows(c: &Connection) -> Vec<(i64, String)> {
    let mut q = c.prepare("SELECT version,applied_at FROM schema_migrations ORDER BY version").unwrap();
    let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|x| x.unwrap()).collect();
    rows
}
fn marker(version: i64) -> String {
    format!("CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY,name TEXT,applied_at TEXT); INSERT INTO schema_migrations VALUES({version},'x','now');")
}
fn learner(c: &Connection) {
    word(c, "w1", "alpha");
    attempt(c, "at", "my essay");
}
/// Release 0.1.0 and 0.1.3 as they shipped.
fn released(path: &std::path::Path, version: i64) {
    let c = Connection::open(path).unwrap();
    let ten = concat!(
        include_str!("../../../crates/ielts-db/migrations/0002_checklist.sql"),
        include_str!("../../../crates/ielts-db/migrations/0002_memory.sql")
    );
    c.execute_batch(include_str!("../../../crates/ielts-db/migrations/0001_baseline.sql")).unwrap();
    if version == 10 {
        c.execute_batch(ten).unwrap();
    }
    c.execute_batch(&marker(version)).unwrap();
    learner(&c);
}
/// A development build that had only the two local sync tables.
fn early_preview(path: &std::path::Path) {
    let c = Connection::open(path).unwrap();
    c.execute_batch(concat!(
        include_str!("../../../crates/ielts-db/migrations/0001_baseline.sql"),
        include_str!("../../../crates/ielts-db/migrations/0002_checklist.sql"),
        include_str!("../../../crates/ielts-db/migrations/0002_memory.sql"),
        include_str!("../../../crates/ielts-db/migrations/0003_device_sync.sql")
    )).unwrap();
    c.execute_batch(&marker(11)).unwrap();
    learner(&c);
}
/// Sync layout 2: paired, with a head, a copy and a waiting draft, but no storage tables.
fn layout_two(path: &std::path::Path) {
    let c = ielts_db::migrate::open_and_migrate(path).unwrap();
    forget_twelve(&c);
    learner(&c);
    c.execute_batch("DROP TABLE receipt_pools; DROP TABLE chart_files; UPDATE sync_layout SET layout=2;
        INSERT INTO sync_binding VALUES(1,'kept-generation',1);
        INSERT INTO sync_revisions VALUES('v:list:h','h','null','head','2026-12-03 00:00:00');
        INSERT INTO sync_revisions VALUES('v:list:l1','k','null','kept','2026-12-03 00:00:00');
        INSERT INTO sync_revisions VALUES('v:word:alpha','w','null','kept','2026-12-03 00:00:00');
        INSERT INTO sync_revisions VALUES('v:draft:p','p','null','pending','2026-12-03 00:00:00')").unwrap();
}
/// The version table is the old release's own and is left out.
fn same_schema_as_a_new_database(c: &Connection) {
    let strip = |mut rows: Vec<(String, String, String)>| {
        rows.retain(|r| r.1 != "schema_migrations");
        rows
    };
    let (got, want) = (strip(schema_text(c)), strip(schema_text(&database())));
    let missing: Vec<_> = want.iter().filter(|x| !got.contains(x)).map(|x| (&x.0, &x.1)).collect();
    let extra: Vec<_> = got.iter().filter(|x| !want.contains(x)).map(|x| (&x.0, &x.1)).collect();
    assert!(missing.is_empty() && extra.is_empty(), "missing {missing:?} extra {extra:?}");
}
/// Open `path` and check it became the final schema 11 without touching a learning row.
fn reaches_final_eleven(path: &std::path::Path, from: i64) {
    let before = {
        let c = Connection::open(path).unwrap();
        assert_eq!(ielts_db::schema_state(&c).unwrap(), ielts_db::SchemaState::Upgradable(from));
        learning_rows(&c)
    };
    let c = ielts_db::migrate::open_and_migrate(path).unwrap();
    assert_eq!(learning_rows(&c), before);
    assert_eq!(ielts_db::schema_state(&c).unwrap(), ielts_db::SchemaState::Current);
    same_schema_as_a_new_database(&c);
    assert_eq!(count(&c, "SELECT count(*) FROM pragma_foreign_key_check"), 0);
    assert_eq!(count(&c, "SELECT layout FROM sync_layout"), 3);
    let state = (schema_text(&c), learning_rows(&c), migration_rows(&c), pairing_rows(&c));
    drop(c);
    let again = ielts_db::migrate::open_and_migrate(path).unwrap();
    assert_eq!(state, (schema_text(&again), learning_rows(&again), migration_rows(&again), pairing_rows(&again)));
}
#[test]
fn every_older_database_reaches_the_final_schema_eleven_in_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    released(&path("nine.db"), 9);
    reaches_final_eleven(&path("nine.db"), 9);
    released(&path("ten.db"), 10);
    reaches_final_eleven(&path("ten.db"), 10);
    early_preview(&path("a.db"));
    reaches_final_eleven(&path("a.db"), 11);
    old_layout_file(&path("b.db"));
    reaches_final_eleven(&path("b.db"), 11);
    layout_two(&path("c.db"));
    let c = Connection::open(path("c.db")).unwrap();
    let before = pairing_rows(&c);
    drop(c);
    reaches_final_eleven(&path("c.db"), 11);
    // Layout 2 only gains the storage tables: its pairing, copies, heads and waiting drafts stay.
    let c = Connection::open(path("c.db")).unwrap();
    assert_eq!(pairing_rows(&c), before);
    assert_eq!(count(&c, "SELECT count(*) FROM sync_binding WHERE paired=1"), 1);
}

#[test]
fn a_database_of_version_thirteen_is_refused_untouched_and_a_missing_final_table_is_broken() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live.db");
    let state = |c: &Connection| (schema_text(c), learning_rows(c), migration_rows(c));
    let before = {
        let c = ielts_db::migrate::open_and_migrate(&path).unwrap();
        learner(&c);
        c.execute("INSERT INTO schema_migrations VALUES(13,'newer','now')", []).unwrap();
        state(&c)
    };
    assert!(ielts_db::migrate::open_and_migrate(&path).is_err());
    let c = Connection::open(&path).unwrap();
    assert!(ielts_db::schema_state(&c).is_err());
    assert_eq!(state(&c), before);
    c.execute("DELETE FROM schema_migrations WHERE version=13", []).unwrap();
    c.execute_batch("DROP TABLE chart_files").unwrap();
    assert!(ielts_db::schema_state(&c).is_err());
    drop(c);
    assert!(ielts_db::migrate::open_and_migrate(&path).is_err());
    let c = Connection::open(&path).unwrap();
    assert_eq!(count(&c, "SELECT count(*) FROM sqlite_schema WHERE name='chart_files'"), 0);
}

#[test]
fn an_old_copy_that_comes_through_an_upgrade_expires() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live.db");
    layout_two(&path);
    let c = ielts_db::migrate::open_and_migrate(&path).unwrap();
    assert_eq!(kept(&c), 2);
    expire_all(&c);
    assert_eq!(kept(&c), 0);
    assert_eq!(count(&c, "SELECT count(*) FROM sync_revisions WHERE state='pending'"), 1);
}

fn resign(package: &mut ielts_domain::dto::BackupPackage) {
    use sha2::{Digest, Sha256};
    package.manifest.checksum_sha256.clear();
    package.manifest.checksum_sha256 = hex::encode(Sha256::digest(serde_json::to_vec(&package).unwrap()));
}
#[test]
fn a_backup_must_match_its_format() {
    let c = database();
    let current = backup::create_backup_package(&c, "test").unwrap();
    assert_eq!(current.manifest.schema_version, backup::BACKUP_SCHEMA_VERSION);
    assert!(backup::validate_backup(&current).is_ok());
    let mut older = current.clone();
    older.manifest.database_schema_version = 10;
    older.manifest.schema_version = 30;
    resign(&mut older);
    assert!(backup::validate_backup(&older).is_err(), "format 30 carries schema 11 only");
    let mut legacy = current.clone();
    legacy.manifest.schema_version = 29;
    resign(&mut legacy);
    assert!(backup::validate_backup(&legacy).is_err(), "format 29 has no storage tables");
    let mut attached = current;
    attached.database.retain(|t| t.name != "chart_files" && t.name != "receipt_pools");
    attached.manifest.schema_version = 29;
    attached.manifest.table_count = attached.database.len() as u32;
    attached.manifest.row_count = attached.database.iter().map(|t| t.rows.len() as u64).sum();
    resign(&mut attached);
    assert!(backup::validate_backup(&attached).is_ok());
    attached.chart_files.insert("0".repeat(64), "AA==".into());
    resign(&mut attached);
    assert!(backup::validate_backup(&attached).is_err(), "format 29 carries no attachments");
}
#[test]
fn counts_say_what_waits_without_listing_it() {
    let c = database();
    assert_eq!(db::counts(&c).unwrap(), db::Counts::default());
    attempt(&c, "x", "same");
    let ask = db::Record::Removal { target: "a:x".into() };
    deliver(&c, "x:a:x", &ask).unwrap();
    copy_row(&c, "v:list:o", 0, "2026-12-10 00:00:00");
    copy_row(&c, "v:list:o", 1, "2026-12-10 00:00:00");
    // An answered request is not a copy.
    copy_row(&c, "x:a:q", 0, "2026-12-10 00:00:00");
    c.execute("INSERT INTO sync_revisions VALUES('v:draft:d','r','null','pending','now')", []).unwrap();
    let counts = db::counts(&c).unwrap();
    assert_eq!((counts.requests, counts.copies, counts.drafts), (1, 2, 1));
    assert_eq!(db::review(&c, 0).unwrap()["waiting"], 1);
}

#[test]
fn session_progress_distinguishes_writer_contention_from_network_failure() {
    use session::{Next, RoundResult, Session};
    let (mut a, _peer) = pair();
    a.cfg.select(0);
    let id = a.cfg.peer.clone();
    let worker = &a.worker;
    let service = &worker.service;
    let mut owner = Session::new(worker, a.cfg);
    let mut phases = vec![service.state().view.phase];
    assert_eq!(owner.configure().unwrap(), Next::Poll { paired: true });
    let now = Instant::now();
    let connected = || {
        // A successful round publishes received counts before finishing.
        let mut state = service.state();
        let progress = state.view.peers.entry(id.clone()).or_default();
        progress.phase = "done";
        progress.received = 3;
        state.view.summarize();
    };
    connected();
    owner.finish_round(true, RoundResult::Done, now);
    phases.push(service.state().view.phase);
    let guard = try_writer(&worker.writer).unwrap();
    let blocked: super::Result<()> = try_writer(&worker.writer).map(drop).map_err(Into::into);
    drop(guard);
    let result = RoundResult::from(blocked);
    assert_eq!(result, RoundResult::Busy);
    owner.finish_round(true, result, now);
    phases.push(service.state().view.phase);
    let unrelated: super::Result<()> = Err("busy".into());
    owner.finish_round(true, RoundResult::from(unrelated), now);
    phases.push(service.state().view.phase);
    assert_eq!(service.state().view.peers[&id].received, 3);
    connected();
    owner.finish_round(false, RoundResult::Done, now);
    phases.push(service.state().view.phase);
    assert_eq!(phases, ["offline", "done", "done", "offline", "done"]);
}

#[test]
fn session_applies_saved_options_before_resuming_and_stops_at_the_last_revocation() {
    use session::{Next, Session};
    let (mut a, b) = pair();
    let c = Desktop::new();
    a.trust(&c);
    a.cfg.select(0);
    let worker = &a.worker;
    let service = &worker.service;
    let mut owner = Session::new(worker, a.cfg);
    assert!(!service.weekly_allowed(), "starting the session cannot grant an unknown preference");
    for secondary in [true, false] {
        {
            let mut state = service.state();
            state.view.options.secondary = secondary;
            state.applied_secondary = None;
            state.options = Some(state.view.options.clone());
        }
        assert!(!service.weekly_allowed());
        assert_eq!(owner.configure().unwrap(), Next::Poll { paired: true });
        assert_eq!(service.weekly_allowed(), !secondary);
    }
    let revoked = b.cfg.identity.id();
    worker.deliveries.borrow_mut().entry(revoked.clone()).or_default();
    service.state().view.peers.entry(revoked.clone()).or_default();
    service.state().revoke = Some(revoked.clone());
    assert_eq!(owner.configure().unwrap(), Next::Poll { paired: true });
    assert!(!worker.deliveries.borrow().contains_key(&revoked));
    assert!(!service.state().view.peers.contains_key(&revoked));
    assert_eq!(service.state().view.members.len(), 1);
    assert_eq!(service.state().view.members[0].id, c.cfg.identity.id());
    service.state().revoke = Some(c.cfg.identity.id());
    assert_eq!(owner.configure().unwrap(), Next::Stop);
    assert!(service.state().stop);
    assert!(!service.weekly_allowed());
}

#[test]
fn cancelling_the_first_invitation_closes_the_unconfirmed_binding() {
    let d = Desktop::new();
    let service = &d.worker.service;
    let mut owner = session::Session::new(&d.worker, d.cfg);
    assert_eq!(service.state().view.phase, "pair");
    service.state().cancel_invitation();
    assert_eq!(owner.configure().unwrap(), session::Next::Stop);
    assert_eq!(service.state().view.phase, "off");
    assert_eq!(count(&d.worker.read, "SELECT count(*) FROM sync_binding"), 0);
}

#[test]
fn timing_is_per_peer_manual_retry_wakes_offline_and_changes_wake_online() {
    let mut schedule = Schedule::default();
    let members: Vec<_> = (1..=3).map(|i| Member {
        id: format!("{i:064x}"),
        target: Some(Ipv4Addr::new(10, 0, 0, i)),
        ..Default::default()
    }).collect();
    let start = Instant::now();
    schedule.update(&members, start);
    schedule.changed(1, start);
    let mut blocked = None;
    let ready = |_: Ipv4Addr| {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        tx.send(None).unwrap();
        rx
    };
    let result = schedule.poll_with(&members, start, |ip| {
        if ip == members[0].target.unwrap() {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            blocked = Some(tx);
            return rx;
        }
        ready(ip)
    });
    assert_eq!(result.unwrap().0, 1);
    schedule.finish(&members[1].id, start, false, false);
    assert_eq!(schedule.poll_with(&members, start, ready).unwrap().0, 2);
    schedule.finish(&members[2].id, start, true, false);
    assert!(schedule.poll_with(&members, start + Duration::from_millis(1000), ready).is_none());
    let next = start + Duration::from_millis(1100);
    schedule.changed(2, next);
    assert_eq!(schedule.poll_with(&members, next, ready).unwrap().0, 2);
    schedule.finish(&members[2].id, next, true, true);
    let fast = next + Duration::from_millis(250);
    assert_eq!(schedule.poll_with(&members, fast, ready).unwrap().0, 2);
    schedule.finish(&members[2].id, fast, true, false);
    schedule.wake(fast, true);
    assert_eq!(schedule.poll_with(&members, fast, ready).unwrap().0, 1);
    blocked.unwrap().send(None).unwrap();
    assert_eq!(schedule.poll_with(&members, fast, ready).unwrap().0, 2);
    assert_eq!(schedule.poll_with(&members, fast, ready).unwrap().0, 0);
}

#[test]
fn six_direct_peers_fit_the_vault_and_transfer_directly() {
    let (mut a, mut b) = pair();
    for i in 1..members::MAX_MEMBERS {
        a.cfg.members.push(Member {
            id: format!("{i:064x}"),
            signer: format!("{:064x}", 100 + i),
            target: None,
            last: None,
        });
    }
    for m in &mut a.cfg.members {
        m.target = Some("192.168.255.254".parse().unwrap());
        m.last = Some(1_800_000_000_000);
    }
    a.cfg.select(5);
    a.cfg.watermark = i64::MAX;
    a.cfg.persist(&a.worker).unwrap();
    for bytes in [a.cfg.credential().unwrap(), serde_json::to_vec(&a.cfg).unwrap()] {
        use ring::signature::KeyPair;
        let recovered = Config::from_credential(&bytes).unwrap();
        assert_eq!(recovered.members.len(), 6);
        assert_eq!(recovered.watermark, i64::MAX);
        assert_eq!(recovered.identity.id(), a.cfg.identity.id());
        assert_eq!(recovered.identity.signer().unwrap().public_key().as_ref(),
            a.cfg.identity.signer().unwrap().public_key().as_ref());
    }
    attempt(&lock(&a), "six", "shared");
    a.exchange(&mut b);
    assert!(db::export(&b.worker.read, "a:six").unwrap().is_some());
    assert_eq!(phase(&a), "partial");
    assert_eq!(phase(&b), "done");
}

#[test]
fn visits_do_not_win_against_edits_or_invent_a_conflict() {
    use db::merge::merge;
    let draft = |text: &str, visits: u32| json!({
        "answers":{"q":["a","q",json!(text).to_string(),null,1,"choice",1,visits]},
        "updated_at": format!("2026-12-0{visits}T00:00:00Z")
    });
    let base = draft("old", 1);
    let edit = draft("new", 2);
    for peer in [draft("old", 3), draft("new", 4)] {
        for (one, other) in [(&edit, &peer), (&peer, &edit)] {
            let merged = merge("v:draft:a", &base, one, other);
            assert_eq!(merged.body["answers"]["q"][2], json!("new").to_string());
            assert_eq!(merged.loser, None);
        }
    }
}

#[test]
fn submission_from_another_device_does_not_erase_waiting_work_or_grades() {
    let (a, b, c, d) = (database(), database(), database(), database());
    draft(&a);
    a.execute("UPDATE writing_drafts SET updated_at=?1", [chrono::Utc::now().to_rfc3339()]).unwrap();
    for (source, text, grade) in [(&b, "first", "g1"), (&c, "second", "g2"), (&d, "first", "g3")] {
        attempt(source, "d", text);
        source.execute("INSERT INTO writing_evaluations(id,attempt_id,status,stage,rubric_version,prompt_version,result_json,updated_at) VALUES(?1,'d','completed','done','r','p','{}','2026-12-14T00:00:00Z')", [grade]).unwrap();
        settle(&a, "a:d", &get(source, "a:d"));
    }
    assert_eq!(essay(&a), "one\ntwo");
    assert_eq!(db::counts(&a).unwrap().submissions, 1);
    let copy = &db::review_section(&a, 0, Some("copies")).unwrap()["items"][0];
    assert_eq!(db::copy_text(&a, "test", "a:d", copy["revision"].as_str().unwrap()).unwrap(), "second");
    a.execute("UPDATE writing_drafts SET updated_at='2020-01-01T00:00:00Z'", []).unwrap();
    assert_eq!(db::release_held(&a, "test").unwrap(), 1);
    assert_eq!(essay(&a), "first");
    assert_eq!(count(&a, "SELECT count(*) FROM writing_evaluations"), 2);
    assert_eq!(db::counts(&a).unwrap().submissions, 0);
}

#[test]
fn copies_and_merge_bases_stay_bounded_during_a_busy_day() {
    let (a, b) = (database(), database());
    attempt(&a, "x", "mine");
    attempt(&b, "x", "other");
    draft(&a);
    for i in 0..20 {
        b.execute("UPDATE attempts SET content_text=?1 WHERE id='x'", [format!("different {i}")]).unwrap();
        settle(&a, "a:x", &get(&b, "a:x"));
        write(&a, &format!("draft {i}"));
        db::published(&a, "test", "v:draft:d", &get(&a, "v:draft:d")).unwrap();
    }
    assert_eq!(kept(&a), 3);
    assert_eq!(count(&a, "SELECT count(*) FROM sync_revisions WHERE state='prior'"), 8);
    assert_eq!(count(&a, "SELECT count(*) FROM sync_revisions WHERE state='seen'"), 8);
    assert_eq!(db::review_section(&a, 0, Some("copies")).unwrap()["items"].as_array().unwrap().len(), 3);
    assert_eq!(db::review_section(&a, 0, Some("requests")).unwrap()["items"], json!([]));
    assert!(db::review_section(&a, 0, Some("unknown")).is_err());
}

// Exercise the production tick, async TCP connector, private-address schedule,
// mutual TLS and both long-lived catalogs. Only the destination is redirected
// to an ephemeral loopback listener. Nothing is advertised on the LAN.
#[test]
fn a_live_pair_catches_both_directions_in_seconds_and_reconnects_without_snapshots() {
    let (mut a, mut b) = pair();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let std::net::SocketAddr::V4(endpoint) = listener.local_addr().unwrap() else { panic!() };
    a.cfg.members[0].target = Some(Ipv4Addr::new(192, 168, 1, 2));
    let mut schedule = Schedule::default();
    let (mut local, mut remote) = (db::Catalog::default(), db::Catalog::default());
    let mut exchange = |a: &mut Desktop, b: &mut Desktop| {
        let started = Instant::now();
        let (index, socket) = loop {
            let now = Instant::now();
            schedule.update(&a.cfg.members, now);
            schedule.changed(a.worker.watermark().unwrap(), now);
            if let Some(ready) = schedule.poll_with(&a.cfg.members, now, |_| scheduler::connect(endpoint)) {
                break ready;
            }
            assert!(started.elapsed() < Duration::from_secs(5));
            thread::sleep(scheduler::TICK);
        };
        let socket = socket.unwrap();
        a.cfg.select(index);
        b.cfg.target = None;
        thread::scope(|threads| {
            let peer = threads.spawn(|| b.accept_round(&listener, &mut remote));
            a.worker.round(&mut a.cfg, &mut local, socket).unwrap();
            peer.join().unwrap().unwrap();
        });
        let preview = last(a);
        schedule.finish(&a.cfg.peer, Instant::now(), true, preview.incoming + preview.outgoing > 0);
        started.elapsed()
    };
    exchange(&mut a, &mut b);
    attempt(&lock(&b), "passive", "edited on the receiving computer");
    let reverse = exchange(&mut a, &mut b);
    assert!(db::export(&a.worker.read, "a:passive").unwrap().is_some());
    exchange(&mut a, &mut b);
    attempt(&lock(&a), "active", "saved on the dialing computer");
    let forward = exchange(&mut a, &mut b);
    assert!(db::export(&b.worker.read, "a:active").unwrap().is_some());
    for i in 0..5 {
        attempt(&lock(&a), &format!("aa-{i}"), "offline A");
        attempt(&lock(&b), &format!("bb-{i}"), "offline B");
    }
    let reconnect = exchange(&mut a, &mut b);
    assert_eq!(moved(&a), (5, 5, 0));
    assert_eq!(moved(&b), (5, 5, 0));
    exchange(&mut a, &mut b);
    assert_eq!(moved(&a), (0, 0, 0));
    assert_eq!(moved(&b), (0, 0, 0));
    for d in [&a, &b] {
        assert_eq!(count(&d.worker.read, "SELECT count(*) FROM attempts"), 12);
        assert!(!d.worker.backups.exists());
    }
    eprintln!("live sync timing: outbound {forward:?}, inbound {reverse:?}, 10-item reconnect {reconnect:?}");
    assert!(forward < Duration::from_secs(3));
    assert!(reverse < Duration::from_secs(4));
}

#[test]
fn an_interrupted_transfer_notifies_for_committed_records_then_retries_the_rest() {
    let (mut a, mut b) = pair();
    attempt(&lock(&a), "first", "first");
    attempt(&lock(&a), "last", "last");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    a.cfg.peer = b.cfg.identity.id();
    thread::scope(|threads| {
        let server = threads.spawn(|| b.accept_round(&listener, &mut db::Catalog::default()));
        let tcp = TcpStream::connect(endpoint).unwrap();
        let (mut stream, _, version) = a.cfg.identity.connect(tcp, true, &a.cfg.peer).unwrap();
        let s = &mut *stream;
        assert!(exchange(s, true, &true).unwrap());
        let scope = Scope::agree(&a.worker, &mut a.cfg, s, true, version).unwrap();
        let mut catalog = db::Catalog::default();
        catalog.refresh(&a.worker.read, &a.cfg.generation).unwrap();
        let mut plan = protocol::compare(s, true, &catalog, version).unwrap();
        plan.trim(s, true, |_, _| false).unwrap();
        assert!(exchange(s, true, &true).unwrap());
        assert_eq!(exchange(s, true, &plan.token).unwrap(), plan.token);
        assert!(exchange(s, true, &true).unwrap());
        let first = scope.envelope("a:first", get(&a.worker.read, "a:first")).unwrap();
        wire::send(s, &Some(first)).unwrap();
        assert!(wire::recv::<bool>(s).unwrap());
        drop(stream);
        assert!(server.join().unwrap().is_err());
    });
    assert_eq!(told(&b), 1);
    assert_eq!(count(&b.worker.read, "SELECT count(*) FROM attempts"), 1);
    a.exchange(&mut b);
    assert_eq!(moved(&b), (1, 0, 0));
    assert_eq!(count(&b.worker.read, "SELECT count(*) FROM attempts"), 2);
    assert_eq!(told(&b), 2);
}

#[test]
fn a_suite_with_progress_cannot_be_replaced_by_a_later_empty_checkpoint() {
    let ((a, _dir), (b, _other)) = (reader(), reader());
    let id = ielts_db::create_suite_session(&a, &suite_cmd("protected")).unwrap().session_id;
    let key = format!("v:suite:{id}");
    quiesce(&[&a, &b]);
    submit(&a, &id, "p1", "TRUE", "only-a");
    let mut remote = get(&b, &key);
    if let db::Record::Document { body, .. } = &mut remote {
        body["updated_at"] = json!("2099-01-01T00:00:00Z");
    }
    settle(&a, &key, &remote);
    assert!(db::adopt_on_open(&a, &key).unwrap());
    let db::Record::Document { body, .. } = get(&a, &key) else { panic!() };
    assert_eq!(body["parts"][0]["status"], "submitted");
    assert_eq!(kept(&a), 0);
}

#[test]
fn disjoint_edits_to_one_paragraph_merge_in_both_orders_but_a_clash_keeps_a_copy() {
    use db::merge::merge;
    let draft = |text: &str| json!({"content_text": text});
    for (base, a, b, expected) in [
        ("Plan today. Read later.", "Write today. Read later.", "Plan today. Listen later.", "Write today. Listen later."),
        ("先听写，后阅读。", "先写作，后阅读。", "先听写，后复盘。", "先写作，后复盘。"),
        ("✍️ plan and rest", "✍️ write and rest", "✍️ plan and read", "✍️ write and read"),
    ] {
        for (left, right) in [(a, b), (b, a)] {
            let merged = merge("v:draft:x", &draft(base), &draft(left), &draft(right));
            assert_eq!(merged.body, draft(expected));
            assert_eq!(merged.loser, None);
        }
    }
    let clash = merge("v:draft:x", &draft("go home"), &draft("go now"), &draft("go later"));
    assert!(clash.loser.is_some());
}

#[test]
fn a_withdrawn_item_or_another_peer_cannot_leave_a_stale_missing_asset_warning() {
    let (mut a, mut b) = pair();
    let mut c = Desktop::new();
    c.trust(&b);
    b.trust(&c);
    reading_attempt(&lock(&a));
    a.exchange(&mut b);
    assert_eq!(last(&b).waiting, 1);
    assert_eq!(phase(&a), "unconfirmed");
    attempt(&lock(&c), "other", "unaffected peer");
    c.exchange(&mut b);
    assert_eq!(moved(&b), (1, 0, 1));
    assert_eq!(b.worker.service.state().view.peers[&c.cfg.identity.id()].phase, "done");
    ielts_db::history::delete_attempt(&lock(&a), "r").unwrap();
    a.exchange(&mut b);
    assert_eq!(last(&b).waiting, 0);
    assert_eq!(last(&a).unconfirmed, 0);
    assert_eq!(phase(&b), "done");
}

#[test]
fn local_deletions_have_their_own_review_even_without_other_conflicts() {
    let c = database();
    attempt(&c, "delete-me", "text");
    ielts_db::history::delete_attempt(&c, "delete-me").unwrap();
    let counts = db::counts(&c).unwrap();
    assert_eq!((counts.removed, counts.requests, counts.copies), (1, 0, 0));
    let row = &db::review_section(&c, 0, Some("removed")).unwrap()["items"][0];
    assert_eq!(row["key"], "a:delete-me");
    db::resolve(&c, "test", &json!({"key":row["key"],"choice":"request"})).unwrap();
    assert_eq!(db::counts(&c).unwrap().removed, 0);
}

#[test]
fn cancelling_an_invitation_preserves_trust_and_stops_before_the_backup() {
    let (a, b) = pair();
    let mut state = a.worker.service.state();
    state.view.members = a.cfg.members.clone();
    state.view.paired = false;
    state.view.phase = "awaitingApproval";
    state.view.local_id = a.cfg.identity.id();
    state.view.code = "verified code".into();
    state.view.token = "preview".into();
    state.confirmed = state.view.code.clone();
    state.approved = state.view.token.clone();
    state.join = Some(Ipv4Addr::new(192, 168, 1, 7));
    state.cancel_invitation();
    assert!(state.cancel && !state.stop);
    assert!(state.confirmed.is_empty() && state.approved.is_empty() && state.join.is_none());
    state.reset_invitation();
    assert!(state.view.token.is_empty() && state.view.code.is_empty() && !state.cancel);
    assert_eq!(state.view.members.len(), 1);
    assert_eq!(state.view.members[0].id, b.cfg.identity.id());
    assert_eq!(state.view.local_id, a.cfg.identity.id());
    assert!(!a.worker.backups.exists());
    // A delayed UI action cannot undo a committed handshake or unpair a group.
    state.view.phase = "backup";
    state.cancel_invitation();
    assert!(!state.cancel && !state.stop);
    state.view.paired = true;
    state.view.phase = "done";
    state.cancel_invitation();
    assert!(!state.cancel && !state.stop);
}

#[test]
fn only_the_returning_peer_wakes_early_even_at_its_previous_address() {
    let known = Ipv4Addr::new(192, 168, 0, 20);
    let changed = Ipv4Addr::new(192, 168, 0, 21);
    let peers = ["a", "b"].map(|prefix| Member {
        id: prefix.repeat(64), target: Some(known), ..Default::default()
    });
    let mut schedule = Schedule::default();
    let start = Instant::now();
    schedule.update(&peers, start);
    let prefix = &peers[0].id[..16];
    schedule.discovered(prefix, known, start);
    for m in &peers {
        for _ in 0..5 {
            schedule.finish(&m.id, start, false, false);
        }
    }
    let now = start + Duration::from_secs(1);
    let ready = |expected| move |ip| {
        assert_eq!(ip, expected);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        tx.send(None).unwrap();
        rx
    };
    schedule.discovered("cccccccccccccccc", changed, now);
    schedule.discovered(prefix, Ipv4Addr::LOCALHOST, now);
    assert!(schedule.poll_with(&peers, now, |_| panic!("unexpected dial")).is_none());
    schedule.discovered(prefix, known, now);
    assert_eq!(schedule.poll_with(&peers, now, ready(known)).unwrap().0, 0);
    schedule.finish(&peers[0].id, now, false, false);
    schedule.discovered(prefix, known, now);
    assert!(schedule.poll_with(&peers, now, |_| panic!("duplicate announcement")).is_none());
    let later = now + Duration::from_secs(6);
    schedule.discovered(prefix, changed, later);
    assert_eq!(schedule.poll_with(&peers, later, ready(changed)).unwrap().0, 0);
    assert_eq!(peers[0].target, Some(known), "dial hints cannot overwrite a trusted address");
}

#[test]
fn compact_manifest_and_device_names_interoperate_with_v3_and_v4_in_both_roles() {
    struct Meter {
        io: Box<dyn wire::Channel>,
        sent: usize,
    }
    impl std::io::Read for Meter {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            self.io.read(out)
        }
    }
    impl std::io::Write for Meter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let n = self.io.write(buf)?;
            self.sent += n;
            Ok(n)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.io.flush()
        }
    }

    fn exercise(client: u32, server: u32, expected: u32) -> usize {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = listener.local_addr().unwrap();
        let mut catalog = db::Catalog::default();
        for i in 0..4096 {
            catalog.index.insert(format!("a:exercise-{i}"), db::digest(&i).unwrap());
        }
        let buckets = protocol::buckets(&catalog.index, |_, _| true);
        assert_eq!(buckets.len(), 256);
        let summary = protocol::Summary::new(&buckets, 2).unwrap();
        let run = |socket: TcpStream, dial: bool, supported: u32| {
            let (io, _, version) = Identity::new().unwrap().connect_as(socket, dial, "", supported).unwrap();
            assert_eq!(version, expected);
            let mut meter = Meter { io, sent: 0 };
            let plan = protocol::compare_summary(&mut meter, dial, version, &summary, || {
                panic!("identical roots must not rebuild the index")
            }).unwrap();
            assert_eq!((plan.preview.incoming, plan.preview.outgoing), (0, 0));
            assert_eq!((plan.preview.same, plan.preview.skipped), (4096, 4));
            if supported == wire::PROTOCOL {
                let label = wire::finish(&mut *meter.io, dial, version, "Rhapsody".into()).unwrap();
                assert_eq!(label.as_deref(), (version == wire::PROTOCOL).then_some("Rhapsody"));
            } else {
                // v3/v4 only know a boolean acknowledgement.
                assert!(exchange(&mut *meter.io, dial, &true).unwrap());
            }
            (meter.sent, plan.token)
        };
        thread::scope(|threads| {
            let other = threads.spawn(|| run(listener.accept().unwrap().0, false, server));
            let ours = run(TcpStream::connect(endpoint).unwrap(), true, client);
            assert_eq!(ours, other.join().unwrap());
            ours.0
        })
    }

    let modern = exercise(wire::PROTOCOL, wire::PROTOCOL, wire::PROTOCOL);
    let older = exercise(wire::LEGACY, wire::LEGACY, wire::LEGACY);
    assert_eq!(exercise(wire::COMPACT, wire::PROTOCOL, wire::COMPACT), modern);
    assert_eq!(exercise(wire::PROTOCOL, wire::COMPACT, wire::COMPACT), modern);
    assert_eq!(exercise(wire::LEGACY, wire::PROTOCOL, wire::LEGACY), older);
    assert_eq!(exercise(wire::PROTOCOL, wire::LEGACY, wire::LEGACY), older);
    assert!(modern < 100 && older > 18_000);
    eprintln!("unchanged manifest per direction, 4096 records: v3 {older} B, v4/v5 {modern} B");
}

#[test]
fn a_six_peer_group_uses_the_v3_grant_limit_for_a_legacy_connection() {
    let (mut a, mut b) = pair();
    for peer in [&mut a, &mut b] {
        for n in 1..members::MAX_MEMBERS {
            peer.cfg.members.push(Member {
                id: format!("{n:064x}"),
                signer: format!("{:064x}", 100 + n),
                ..Default::default()
            });
        }
        peer.cfg.select(0);
    }
    attempt(&lock(&a), "new", "one record from a new client");
    attempt(&lock(&b), "old", "one record from an old host");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    a.cfg.target = Some(Ipv4Addr::LOCALHOST);
    fn legacy_round(b: &mut Desktop, listener: &TcpListener) {
        let socket = listener.accept().unwrap().0;
        let (mut s, _, version) = b.cfg.identity.connect_as(socket, false, &b.cfg.peer, wire::LEGACY).unwrap();
        assert_eq!(version, wire::LEGACY);
        assert!(exchange(&mut *s, false, &true).unwrap());
        let scope = Scope::agree(&b.worker, &mut b.cfg, &mut *s, false, version).unwrap();
        let mut catalog = db::Catalog::default();
        catalog.refresh(&b.worker.read, &b.cfg.generation).unwrap();
        let mut plan = protocol::compare(&mut *s, false, &catalog, version).unwrap();
        plan.trim(&mut *s, false, |_, _| false).unwrap();
        assert!(exchange(&mut *s, false, &true).unwrap());
        assert_eq!(exchange(&mut *s, false, &plan.token).unwrap(), plan.token);
        assert!(exchange(&mut *s, false, &true).unwrap());
        let transfer = plan.transfer(&mut *s, false,
            |key| Ok(Some(scope.envelope(key, get(&b.worker.read, key))?)),
            |k, h, record: &Signed| {
                record.verify(&b.cfg, k, h)?;
                b.worker.receive(&b.cfg, k, h, &record.item)
            },
        ).unwrap();
        assert_eq!((transfer.received, transfer.sent), (1, 1));
        assert!(exchange(&mut *s, false, &true).unwrap());
    }
    thread::scope(|threads| {
        let server = threads.spawn(|| legacy_round(&mut b, &listener));
        a.worker.round(&mut a.cfg, &mut db::Catalog::default(), TcpStream::connect(endpoint).unwrap()).unwrap();
        server.join().unwrap();
    });
    for d in [&a, &b] {
        assert_eq!(count(&d.worker.read, "SELECT count(*) FROM attempts"), 2);
        assert_eq!(count(&d.worker.read, "SELECT json_array_length(recipients) FROM sync_grants"), 4);
    }
    a.exchange(&mut b);
    assert_eq!(count(&a.worker.read, "SELECT json_array_length(recipients) FROM sync_grants"), 5);
}

#[test]
fn long_text_review_shows_the_difference_and_never_replaces_a_later_edit() {
    let a = Desktop::new();
    let key = "v:draft:d";
    let shared = "练习 This paragraph is unchanged. ".repeat(40);
    let saved = format!("{shared}earlier");
    let edited = format!("{shared}later");
    {
        let c = lock(&a);
        c.execute("UPDATE sync_binding SET paired=1", []).unwrap();
        draft(&c);
        write(&c, &saved);
        let copy = get(&c, key);
        let hash = db::digest(&copy).unwrap();
        c.execute("INSERT INTO sync_revisions VALUES(?1,?2,?3,'kept',datetime('now'))",
            [key, &hash, &serde_json::to_string(&copy).unwrap()]).unwrap();
        write(&c, &edited);
    }
    let review = || db::review_section(&a.worker.read, 0, Some("copies")).unwrap()["items"][0].clone();
    let decide = |row: &Value| decide_in(&a.worker.read, &a.worker.writer, &a.worker.backups, "restore", row).unwrap();
    let old = review();
    let before = old["comparison"]["earlier"].as_str().unwrap();
    assert!(before.starts_with('…') && before.ends_with("earlier") && before.chars().count() <= 362);
    assert!(old["comparison"]["current"].as_str().unwrap().ends_with("later"));
    write(&lock(&a), "newer text");
    assert!(!decide(&old));
    assert!(!a.worker.backups.exists());
    assert_eq!(essay(&lock(&a)), "newer text");
    let fresh = review();
    attempt(&lock(&a), "unrelated", "unrelated");
    assert!(decide(&fresh));
    assert_eq!(essay(&lock(&a)), saved);
    assert!(!decide(&fresh));
    assert_eq!(std::fs::read_dir(&a.worker.backups).unwrap().filter_map(|r| r.ok())
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("pre-sync-decision-")).count(), 1);
}

// ---- the learner's own papers stay here --------------------------------------

const HIGHLIGHTS: &str = "reading-vocabulary-occurrences";
const OWN_SOURCE: &str = r#"["reading","user-mine-v1"]"#;
const BUILTIN_SOURCE: &str = r#"["reading","p1"]"#;

fn source_of(title: &str, quote: &str, item: &str) -> serde_json::Value {
    let id = json!([item, "passage", 0, 1, quote]).to_string();
    json!({"sourceTitle":title,"occurrences":[{"id":id,"itemId":item,"quote":quote,"context":format!("{quote} in context")}]})
}
fn highlights(c: &Connection) -> serde_json::Value {
    ielts_db::get_setting(c, "frontend-preferences", HIGHLIGHTS).unwrap().unwrap().value
}
fn put_highlights(c: &Connection, value: &serde_json::Value) {
    ielts_db::upsert_setting(c, "frontend-preferences", HIGHLIGHTS, value).unwrap();
}
/// A paper the learner wrote, one attempt on it, and a mistake note about that.
fn own_paper(c: &Connection) {
    c.execute_batch("INSERT INTO practice_assets(schema_version,id,activity,source_kind,title,fingerprint,created_at,updated_at)
            VALUES(1,'user-mine-v1','reading','imported','SECRET own title','fp','now','now');
        INSERT INTO attempts(schema_version,id,activity,asset_id,mode,status,started_at,title_snapshot,created_at,updated_at)
            VALUES(1,'authored-attempt-own','reading','user-mine-v1','single','completed','2026-12-10','SECRET own title','now','now');
        INSERT INTO agent_threads(id,user_id,thread_kind,title,created_at,updated_at)
            VALUES('own-thread','local','workspace','chat','now','now');
        INSERT INTO agent_messages(id,thread_id,role,sequence,content,created_at)
            VALUES('own-message','own-thread','assistant',1,'About user-mine-v1','now')").unwrap();
    let key = json!(["authored-attempt-own", "q1"]).to_string();
    ielts_db::upsert_setting(c, "mistake_entries", &key,
        &json!({"attemptId":"authored-attempt-own","reasonIds":[],"note":"SECRET note"})).unwrap();
}
/// Two machines sharing one word, the first one also holding its own paper.
fn with_own_paper() -> (Db, Db) {
    let (a, b) = (database(), database());
    word(&a, "a-id", "serene");
    word(&b, "b-id", "serene");
    own_paper(&a);
    (a, b)
}
fn own_entry() -> serde_json::Value {
    source_of("SECRET own title", "SECRET quote", "a-id")
}
fn assert_nothing_secret(a: &Db, b: &Db) {
    for key in live(a).keys() {
        if let Some(record) = db::export(a, key).unwrap() {
            let wire = serde_json::to_string(&record).unwrap();
            assert!(!wire.contains("SECRET") && !wire.contains("user-mine"), "{key}: {wire}");
        }
    }
    assert_eq!(count(b, "SELECT count(*) FROM settings WHERE value_json LIKE '%SECRET%'"), 0);
    assert_eq!(count(b, "SELECT count(*) FROM sync_revisions WHERE payload LIKE '%SECRET%'"), 0);
}
#[test]
fn own_paper_content_is_never_exported_and_ordinary_entries_still_sync() {
    let (a, b) = with_own_paper();
    put_highlights(&a, &json!({OWN_SOURCE: own_entry(), BUILTIN_SOURCE: source_of("Bees", "hive", "a-id")}));
    converge(&[&a, &b]);
    assert_nothing_secret(&a, &b);
    assert_eq!(highlights(&b)[BUILTIN_SOURCE]["occurrences"][0]["itemId"], "b-id");
    assert!(highlights(&b).get(OWN_SOURCE).is_none());
    assert_eq!(highlights(&a)[OWN_SOURCE], own_entry());

    // Editing only the local entry sends nothing.
    let mut edited = highlights(&a);
    edited[OWN_SOURCE]["sourceTitle"] = "SECRET renamed".into();
    put_highlights(&a, &edited);
    quiet(&[&a, &b]);
}
#[test]
fn restored_word_list_evidence_is_local_even_when_the_word_is_shared() {
    let (a, b) = with_own_paper();
    let put = |db: &Connection, list: &str, item: &str, metadata: serde_json::Value| {
        db.execute(
            "INSERT INTO vocabulary_list_metadata(list_id,item_id,metadata_json,updated_at)
             VALUES(?1,?2,?3,'now')",
            [list, item, &metadata.to_string()],
        ).unwrap();
    };
    put(&a, "errors", "a-id", json!({"examId":"user-mine-v1","questionId":"q1","userInput":"SECRET"}));
    put(&a, "imported", "a-id", json!({"sourceAssetId":"user-mine-v1"}));
    put(&a, "practice", "a-id", json!({"sourceAttemptId":"authored-attempt-own","source":"SECRET"}));
    put(&a, "shared", "a-id", json!({"examId":"builtin"}));
    put(&b, "errors", "b-id", json!({"examId":"other"}));
    quiesce(&[&a, &b]);
    assert_nothing_secret(&a, &b);
    assert_eq!(count(&a, "SELECT count(*) FROM vocabulary_list_metadata WHERE metadata_json LIKE '%SECRET%'"), 2);
    assert_eq!(count(&b, "SELECT count(*) FROM vocabulary_list_metadata"), 2);
    assert_eq!(count(&b, "SELECT count(*) FROM vocabulary_list_metadata WHERE list_id='shared'"), 1);
}
#[test]
fn an_ordinary_title_and_an_imported_topic_id_hold_nothing_back() {
    let c = database();
    own_paper(&c);
    c.execute_batch("UPDATE practice_assets SET title='Reading';
        INSERT INTO agent_messages(id,thread_id,role,sequence,content,created_at)
            VALUES('plain','own-thread','assistant',2,'Reading takes practice','now');
        INSERT INTO practice_assets(schema_version,id,activity,source_kind,title,fingerprint,created_at,updated_at)
            VALUES(1,'user-topic','writing','imported','t','fp','now','now');
        INSERT INTO writing_topics VALUES('user-topic','task2','\"t\"',NULL,0,'now','now',NULL);
        INSERT INTO attempts(schema_version,id,activity,asset_id,mode,status,started_at,title_snapshot,created_at,updated_at)
            VALUES(1,'essay-draft','writing','user-topic','bank','draft','2026-12-10','t','now','now');
        INSERT INTO writing_drafts(attempt_id,content_text,updated_at) VALUES('essay-draft','one','now')").unwrap();
    let keys = live(&c);
    assert!(keys.keys().any(|key| key.contains("plain")), "{keys:?}");
    assert!(keys.keys().any(|key| key.contains("essay-draft")), "{keys:?}");
    assert!(!keys.keys().any(|key| key.contains("own-message") || key.contains("authored-attempt-own")), "{keys:?}");
}
#[test]
fn local_entries_survive_a_peers_deletion_and_a_conflict() {
    let (a, b) = with_own_paper();
    put_highlights(&a, &json!({OWN_SOURCE: own_entry(), BUILTIN_SOURCE: source_of("Bees", "hive", "a-id")}));
    converge(&[&a, &b]);

    let rename = |c: &Connection, title: &str| {
        let mut value = highlights(c);
        value[BUILTIN_SOURCE]["sourceTitle"] = title.into();
        put_highlights(c, &value);
    };
    rename(&a, "Bees at home");
    rename(&b, "Bees abroad");
    quiesce(&[&a, &b]);
    assert_eq!(highlights(&a)[BUILTIN_SOURCE]["sourceTitle"], highlights(&b)[BUILTIN_SOURCE]["sourceTitle"]);
    assert_eq!(highlights(&a)[OWN_SOURCE], own_entry());

    put_highlights(&b, &json!({}));
    quiesce(&[&a, &b]);
    assert!(highlights(&a).get(BUILTIN_SOURCE).is_none());
    assert_eq!(highlights(&a)[OWN_SOURCE], own_entry());
    assert_nothing_secret(&a, &b);
}
#[test]
fn a_document_of_local_entries_only_is_not_sent_but_still_receives() {
    let (a, b) = with_own_paper();
    put_highlights(&a, &json!({OWN_SOURCE: own_entry()}));
    let key = format!("v:note:{}", json!(["frontend-preferences", HIGHLIGHTS]));
    assert!(!live(&a).contains_key(&key));
    put_highlights(&b, &json!({BUILTIN_SOURCE: source_of("Bees", "hive", "b-id")}));
    quiesce(&[&a, &b]);
    assert_eq!(highlights(&a)[OWN_SOURCE], own_entry());
    assert_eq!(highlights(&a)[BUILTIN_SOURCE]["occurrences"][0]["itemId"], "a-id");
    assert_nothing_secret(&a, &b);
}
#[test]
fn a_quoted_local_attempt_id_still_blocks_export_after_deletion() {
    let (a, b) = with_own_paper();
    a.execute_batch(
        "INSERT INTO attempts(schema_version,id,activity,asset_id,mode,status,started_at,created_at,updated_at)
         VALUES(1,'authored-attempt-123-abc','reading','user-mine-v1','single','completed','2026-12-10','now','now');
         INSERT INTO agent_messages(id,thread_id,role,sequence,content,created_at)
         VALUES('quotation','own-thread','assistant',2,'authored-attempt-123-abc SECRET','now');",
    ).unwrap();
    ielts_db::with_delete_gate(&a, || {
        Ok(a.execute("DELETE FROM attempts WHERE id='authored-attempt-123-abc'", [])?)
    }).unwrap();
    // There is no longer a matching attempt row, even on a fresh catalog.
    assert!(!live(&a).keys().any(|key| key.contains("quotation")));
    quiesce(&[&a, &b]);
    assert_nothing_secret(&a, &b);
}
#[test]
fn only_notes_about_own_papers_stay_here_after_their_attempt_is_deleted() {
    let (a, b) = with_own_paper();
    ielts_db::upsert_setting(&a, "mistake_entries", &json!(["ordinary", "q1"]).to_string(),
        &json!({"attemptId":"ordinary","reasonIds":[],"note":"kept"})).unwrap();
    ielts_db::with_delete_gate(&a, || {
        Ok(a.execute("DELETE FROM attempts WHERE id='authored-attempt-own'", [])?)
    }).unwrap();
    quiesce(&[&a, &b]);
    assert_nothing_secret(&a, &b);
    assert_eq!(count(&b, "SELECT count(*) FROM settings WHERE namespace='mistake_entries'"), 1);
}
#[test]
fn an_unreadable_row_is_skipped_and_the_rest_still_syncs() {
    let (a, b) = with_own_paper();
    let skipped = index(&a).skipped;
    // An id with a control character cannot become a key.
    a.execute_batch("INSERT INTO agent_messages(id,thread_id,role,sequence,content,created_at)
        VALUES('bad'||char(10)||'id','own-thread','assistant',2,'plain','now')").unwrap();
    word(&a, "late", "resilient");
    quiesce(&[&a, &b]);
    assert_eq!(index(&a).skipped, skipped + 1);
    assert_eq!(count(&b, "SELECT count(*) FROM vocabulary_items WHERE term='resilient'"), 1);
}
#[test]
fn a_coach_thread_about_an_own_paper_stays_here_after_its_attempt_is_deleted() {
    let (a, b) = with_own_paper();
    let start = |attempt: &str| {
        let command = ielts_db::EnsureCoachThreadCommand {
            thread_id: None, attempt_id: Some(attempt.into()), asset_id: None, kind: "chat".into(),
        };
        ielts_db::ensure_coach_thread(&a, &command).unwrap()
    };
    attempt(&a, "essay", "text");
    assert_eq!(start("essay").asset_id, None, "an ordinary thread is stored as before");
    let thread = start("authored-attempt-own");
    a.execute("INSERT INTO coach_messages(id,thread_id,role,content,status,sequence,created_at)
        VALUES('own-turn',?1,'assistant','SECRET answer','completed',1,'now')", [&thread.id]).unwrap();
    assert!(ielts_db::delete_attempt(&a, "authored-attempt-own").unwrap());
    let keys = live(&a);
    assert!(!keys.keys().any(|key| key.contains("own-turn") || key.contains(&thread.id)), "{keys:?}");
    quiesce(&[&a, &b]);
    assert_nothing_secret(&a, &b);
}
#[test]
fn a_word_from_a_deleted_topic_keeps_its_source_on_the_wire() {
    let (a, _) = with_own_paper();
    let source = |asset: &str| {
        a.execute("UPDATE vocabulary_items SET source_asset_id=?1", [asset]).unwrap();
        let db::Record::Document { body, .. } = db::export(&a, "v:word:serene").unwrap().unwrap() else { panic!() };
        body["source_asset_id"].clone()
    };
    assert_eq!(source("user-deleted-topic"), "user-deleted-topic");
    assert_eq!(source("user-mine-v1"), json!(null));
}
