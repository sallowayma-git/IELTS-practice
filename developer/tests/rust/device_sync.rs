use super::*;
use ielts_db::{backup, migrate::migrate};
use rusqlite::params;

#[test]
fn every_backup_table_has_an_explicit_sync_policy() {
    let included = "sync_revisions sync_schedules sync_focus attempts attempt_answers writing_evaluations learning_events settings";
    let local="practice_assets prompt_profiles prompt_profile_items attempt_idempotency evaluation_events mode_idempotency agent_runs agent_tool_calls agent_context_snapshots background_jobs agent_checkpoints agent_action_approvals dictionary_entries vocabulary_review_state vocabulary_review_receipts";
    let documents="writing_topics reading_suites attempt_annotations writing_feedback_entries writing_drafts reading_suite_items endless_sessions reading_timer_states coach_threads coach_messages coach_feedback coach_reask_links explicit_user_preferences memory_items daily_journals weekly_digests memory_feedback agent_threads agent_messages study_plans study_plan_items checklist_lists checklist_tasks vocabulary_items vocabulary_memory practice_review_ratings vocabulary_list_metadata vocabulary_answer_log vocabulary_dictation_known vocabulary_dictation_dismissals";
    let deferred="writing_simulations remote_reading_suites remote_reading_suite_snapshots remote_reading_suite_parts coach_strategy_assignments_v0 memory_evidence dream_runs memory_mutations soul_revisions memory_relations vocabulary_books vocabulary_book_units vocabulary_book_entries";
    let mut policy: Vec<_> = [included, local, documents, deferred]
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
    _dir: tempfile::TempDir,
}
impl Desktop {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("live.db");
        let writer = ielts_db::migrate::open_and_migrate(&path).unwrap();
        let worker = Worker {
            writer: Arc::new(Mutex::new(writer)),
            read: open_connection(&DbOpenOptions::read_only(path)).unwrap(),
            service: SyncService::default(),
            notify: Box::new(|| {}),
            backups: dir.path().join("backups"),
            credentials: |_| {
                Ok(keyring::Entry::new_with_credential(Box::<
                    keyring::mock::MockCredential,
                >::default(
                )))
            },
        };
        let cfg = worker.bind().unwrap();
        worker.service.state().view.paired = true;
        Self {
            worker,
            cfg,
            _dir: dir,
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
#[test]
fn draft_three_way_merge_requires_fresh_review_and_preserves_branches() {
    let (a, b) = (database(), database());
    draft(&a);
    let k = "v:draft:d";
    let base = get(&a, k);
    db::published(&a, "test", k, &base).unwrap();
    deliver(&b, k, &base).unwrap();
    let mut cat = index(&b);
    let change = |c: &Connection, s: &str| {
        c.execute(
            "UPDATE writing_drafts SET content_text=?1 WHERE attempt_id='d'",
            [s],
        )
        .unwrap();
    };
    change(&a, "left\ntwo");
    change(&b, "one\nright");
    cat.refresh(&b, "test").unwrap();
    assert_eq!(cat.index[k], db::digest(&get(&b, k)).unwrap());
    assert!(deliver(&b, k, &get(&a, k)).is_err());
    let mut decision = db::review(&b, 0).unwrap()[0].clone();
    assert_eq!(
        decision["merged"]["Document"]["body"]["content_text"],
        "left\nright"
    );
    decision["choice"] = "merge".into();
    change(&b, "unsaved");
    assert!(db::resolve(&b, "test", &decision).is_err());
    assert!(db::review(&b, 0).unwrap()[0]["merged"].is_null());
    change(&b, "one\nright");
    db::resolve(&b, "test", &decision).unwrap();
    assert_eq!(
        ielts_db::writing::get_writing_draft(&b, "d")
            .unwrap()
            .unwrap()
            .content_text,
        "left\nright"
    );
    assert_eq!(db::review(&b, 0).unwrap()[0]["state"], "kept");
    deliver(&b, k, &get(&a, k)).unwrap();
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
    assert!(deliver(&a, "a:d", &done).is_err());
    assert!(deliver(&b, "v:draft:d", &checkpoint).is_err());
    for c in [&a, &b] {
        assert_eq!(
            c.query_row("SELECT count(*) FROM attempts", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn completion_never_silently_overwrites_a_live_draft() {
    let (a, b) = (database(), database());
    draft(&a);
    attempt(&b, "d", "submitted");
    let r = get(&b, "a:d");
    assert!(deliver(&a, "a:d", &r).is_err());
    let mut row = db::review(&a, 0).unwrap()[0].clone();
    assert_eq!(row["local"]["Document"]["body"]["content_text"], "one\ntwo");
    row["choice"] = "remote".into();
    db::resolve(&a, "test", &row).unwrap();
    assert_eq!(
        db::digest(&get(&a, "a:d")).unwrap(),
        db::digest(&r).unwrap()
    );
    assert!(db::export(&a, "v:draft:d").unwrap().is_none());
}
#[test]
fn same_day_reviews_converge_and_never_double_advance() {
    use ielts_domain::srs::Grade;
    let (a, b) = (database(), database());
    let k = "v:schedule:w";
    for (c, g) in [(&a, Grade::Easy), (&b, Grade::Forgot)] {
        c.execute_batch("INSERT INTO vocabulary_items(id,term,normalized_term,created_at,updated_at) VALUES('w','word','word','now','now')").unwrap();
        ielts_db::vocab::review_word(c, "w", g, "2026-12-01T12:00:00Z".parse().unwrap()).unwrap();
    }
    let (x, y) = (get(&a, k), get(&b, k));
    deliver(&a, k, &y).unwrap();
    deliver(&b, k, &x).unwrap();
    deliver(&b, k, &x).unwrap();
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
    assert!(deliver(&b, k, &req).is_err());
    assert!(db::export(&b, "a:x").unwrap().is_some());
    let mut row = db::review(&b, 0).unwrap()[0].clone();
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
    db::prepare(key, hash, item)?(c, generation)
}

fn database() -> Connection {
    let mut c = Connection::open_in_memory().unwrap();
    c.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    migrate(&mut c).unwrap();
    c.execute("INSERT INTO sync_binding VALUES(1,'test',1)", [])
        .unwrap();
    c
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
    assert!(migrate(&mut c).unwrap().is_empty());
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
    assert_eq!(migrate(&mut c).unwrap(), [11]);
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
    assert!(import_record(&c, "test", k, &hash, &f).is_err());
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
    assert!(import_record(&c, "test", "a:retry", &db::digest(&item).unwrap(), &item).is_err());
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
        let w = Worker {
            writer: Arc::new(Mutex::new(c)),
            read: open_connection(&DbOpenOptions::read_only(path)).unwrap(),
            backups: directory.path().join("backups"),
            service: SyncService::default(),
            notify: Box::new(|| {}),
            credentials: |_| {
                Ok(keyring::Entry::new_with_credential(Box::<
                    keyring::mock::MockCredential,
                >::default(
                )))
            },
        };
        let mut cfg = w.bind().unwrap();
        if dial {
            cfg.target = Some(Ipv4Addr::LOCALHOST);
        }
        let mut catalog = db::Catalog::default();
        for step in 0..5 {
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
                    assert_eq!(count, 2);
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
            let (mut s, _) = identity.connect(socket, dial, &pin).unwrap();
            catalog.refresh(&c, "test").unwrap();
            let mut plan = protocol::compare(&mut *s, dial, &catalog).unwrap();
            assert_eq!(plan.preview.conflicts, 1);
            assert_eq!(plan.preview.incoming, 1 + usize::from(round == 0));
            plan.transfer(
                &mut *s,
                dial,
                |key| Ok(db::export(&c, key)?),
                |key, digest, item| {
                    if key == "a:collision" {
                        assert!(import_record(&c, "test", key, digest, item).is_err());
                        assert_eq!(db::review(&c, 0)?[0]["state"], "kept");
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
