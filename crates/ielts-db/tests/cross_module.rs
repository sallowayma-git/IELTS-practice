use ielts_db::{
    archive_memory, forget_memory, migrate, open_connection, promote_cross_module_memories,
    DbOpenOptions,
};
use ielts_domain::{MemoryArchiveCommand, MemoryForgetCommand};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;
use sha2::{Digest, Sha256};
use tempfile::tempdir;

const NOW: &str = "2026-11-14T00:00:00+00:00";
const LATER: &str = "2026-11-21T00:00:00+00:00";
const LATEST: &str = "2026-11-28T00:00:00+00:00";
const CHRONIC_KEY: &str = "language.vocabulary.chronic_reading_misses";

fn open_db() -> (tempfile::TempDir, Connection) {
    let dir = tempdir().unwrap();
    let mut conn =
        open_connection(&DbOpenOptions::create(dir.path().join("cross-module.db"))).unwrap();
    migrate(&mut conn).unwrap();
    (dir, conn)
}

#[allow(clippy::too_many_arguments)]
fn insert_memory(
    conn: &Connection,
    id: &str,
    scope: &str,
    namespace: &str,
    _memory_type: &str,
    canonical_key: &str,
    content: &str,
) {
    conn.execute(
        "INSERT INTO memory_items (id,user_id,namespace,scope,canonical_key,normalized_label,content,status,source_class,confidence,improvement_state,first_observed_at,last_observed_at,version,created_by,content_hash,created_at,updated_at) VALUES (?1,'local',?2,?3,?5,?5,?6,'active','consolidated',0.7,'baseline','2026-01-01T00:00:00Z','2026-01-01T00:00:00Z',1,'test',?7,'2026-01-01T00:00:00Z','2026-01-01T00:00:00Z')",
        params![
            id,
            namespace,
            scope,
            _memory_type,
            canonical_key,
            content,
            format!("hash-{id}")
        ],
    )
    .unwrap();
}

struct GlobalRow {
    id: String,
    namespace: String,
    content: String,
    structured_json: Option<String>,
    source_class: String,
    confidence: f64,
    created_by: String,
    content_hash: String,
    updated_at: String,
    last_observed_at: Option<String>,
    version: i64,
}

fn active_global(conn: &Connection, canonical_key: &str) -> Option<GlobalRow> {
    conn.query_row(
        "SELECT id,namespace,content,structured_json,source_class,confidence,
                created_by,content_hash,updated_at,last_observed_at,version
         FROM memory_items
         WHERE user_id='local' AND scope='global' AND canonical_key=?1 AND status='active'",
        [canonical_key],
        |row| {
            Ok(GlobalRow {
                id: row.get(0)?,
                namespace: row.get(1)?,
                content: row.get(2)?,
                structured_json: row.get(3)?,
                source_class: row.get(4)?,
                confidence: row.get(5)?,
                created_by: row.get(6)?,
                content_hash: row.get(7)?,
                updated_at: row.get(8)?,
                last_observed_at: row.get(9)?,
                version: row.get(10)?,
            })
        },
    )
    .optional()
    .unwrap()
}

fn memory_status(conn: &Connection, memory_id: &str) -> String {
    conn.query_row(
        "SELECT status FROM memory_items WHERE id=?1",
        [memory_id],
        |row| row.get(0),
    )
    .unwrap()
}

fn memory_version(conn: &Connection, memory_id: &str) -> u64 {
    conn.query_row(
        "SELECT version FROM memory_items WHERE id=?1",
        [memory_id],
        |row| row.get::<_, i64>(0),
    )
    .unwrap() as u64
}

fn active_global_count(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM memory_items WHERE scope='global' AND status='active'",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

fn relation_count(conn: &Connection, target_id: &str) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM memory_relations
         WHERE target_memory_id=?1 AND relation_kind='supports_consolidation'",
        [target_id],
        |row| row.get(0),
    )
    .unwrap()
}

fn sha256(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

fn insert_vocabulary(
    conn: &Connection,
    id: &str,
    term: &str,
    normalized_term: &str,
    source_asset_id: &str,
    lapses: i64,
) {
    conn.execute(
        "INSERT INTO vocabulary_items (
            id,term,normalized_term,source_asset_id,created_at,updated_at
         ) VALUES (?1,?2,?3,?4,'2026-01-01T00:00:00Z','2026-01-01T00:00:00Z')",
        params![id, term, normalized_term, source_asset_id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO vocabulary_memory (item_id,stability,difficulty,interval_days,due_at,last_reviewed_at,last_grade,lapses)
         VALUES (?1,1,5,1,'2026-01-02T00:00:00Z','2026-01-01T00:00:00Z',0,?2)",
        params![id, lapses],
    )
    .unwrap();
}

fn insert_reading_outcome(
    conn: &Connection,
    id: &str,
    asset_id: &str,
    is_correct: bool,
    answered: Option<bool>,
) {
    let mut payload = json!({"isCorrect": is_correct});
    if let Some(answered) = answered {
        payload["answered"] = json!(answered);
    }
    let payload = payload.to_string();
    conn.execute(
        "INSERT INTO learning_events (
            id,user_id,event_type,source_kind,source_id,idempotency_key,activity,asset_id,
            occurred_at,payload_json,schema_version,consolidation_state,sensitivity,
            created_at,updated_at
         ) VALUES (?1,'local','reading_question_outcome','test',?1,?1,'reading',?2,
                   '2026-11-01T00:00:00Z',?3,1,'pending','normal',
                   '2026-11-01T00:00:00Z','2026-11-01T00:00:00Z')",
        params![id, asset_id, payload],
    )
    .unwrap();
}

#[test]
fn a_key_in_two_activity_scopes_becomes_one_global_memory_with_support_edges() {
    let (_dir, conn) = open_db();
    insert_memory(
        &conn,
        "mem-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Read the stem before the passage.",
    );
    insert_memory(
        &conn,
        "mem-write",
        "activity:writing",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Plan the paragraph before writing.",
    );

    let report = promote_cross_module_memories(&conn, "local", NOW).unwrap();

    assert_eq!(report.promoted, vec!["strategy.skim_stem"]);
    assert!(report.updated.is_empty());
    let row = active_global(&conn, "strategy.skim_stem").expect("one global memory");
    assert_eq!(
        row.content,
        "Read the stem before the passage. / Plan the paragraph before writing."
    );
    assert_eq!(row.namespace, "strategy");
    assert_eq!(row.source_class, "consolidated");
    assert_eq!(row.created_by, "weekly-cross-module");
    assert_eq!(row.confidence, 0.7);
    assert_eq!(row.content_hash, sha256(&row.content));
    assert_eq!(active_global_count(&conn), 1);

    assert_eq!(relation_count(&conn, &row.id), 2);
    let sources: Vec<String> = conn
        .prepare(
            "SELECT source_memory_id FROM memory_relations
             WHERE target_memory_id=?1 AND relation_kind='supports_consolidation'
             ORDER BY source_memory_id",
        )
        .unwrap()
        .query_map([&row.id], |row| row.get(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(sources, vec!["mem-read", "mem-write"]);
}

#[test]
fn activity_scoped_keys_promote_across_modules_by_topic() {
    let (_dir, conn) = open_db();
    // The production writers key memories as `namespace.activity.topic`, so the
    // same topic is `strategy.reading.stem_first` in reading and
    // `strategy.writing.stem_first` in writing.
    insert_memory(
        &conn,
        "mem-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.reading.stem_first",
        "Read the question stem before the passage.",
    );
    insert_memory(
        &conn,
        "mem-write",
        "activity:writing",
        "strategy",
        "procedural",
        "strategy.writing.stem_first",
        "Decide what the question asks before planning.",
    );

    let report = promote_cross_module_memories(&conn, "local", NOW).unwrap();

    assert_eq!(report.promoted, vec!["strategy.stem_first"]);
    let row = active_global(&conn, "strategy.stem_first").expect("one global memory");
    assert_eq!(row.namespace, "strategy");
    assert_eq!(
        row.content,
        "Read the question stem before the passage. / Decide what the question asks before planning."
    );
    assert_eq!(relation_count(&conn, &row.id), 2);
}

#[test]
fn only_keys_shared_by_two_scopes_with_one_identity_promote() {
    let (_dir, conn) = open_db();
    insert_memory(
        &conn,
        "mem-solo",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.solo",
        "Only reading knows this.",
    );
    for (id, scope) in [
        ("mem-pref-read", "activity:reading"),
        ("mem-pref-write", "activity:writing"),
    ] {
        insert_memory(
            &conn,
            id,
            scope,
            "preference",
            "inferred_profile",
            "preference.tone",
            "Keep feedback direct.",
        );
    }
    insert_memory(
        &conn,
        "mem-conflict-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.conflict",
        "Reading strategy.",
    );
    insert_memory(
        &conn,
        "mem-conflict-write",
        "activity:writing",
        "behavior",
        "procedural",
        "strategy.conflict",
        "Writing behaviour.",
    );

    let report = promote_cross_module_memories(&conn, "local", NOW).unwrap();

    assert!(report.promoted.is_empty() && report.updated.is_empty());
    assert_eq!(active_global_count(&conn), 0);
}

#[test]
fn a_rerun_is_idempotent_and_changed_source_content_refreshes_the_global_row() {
    let (_dir, conn) = open_db();
    insert_memory(
        &conn,
        "mem-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Read the stem first.",
    );
    insert_memory(
        &conn,
        "mem-write",
        "activity:writing",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Plan before writing.",
    );

    let first = promote_cross_module_memories(&conn, "local", NOW).unwrap();
    assert_eq!(first.promoted, vec!["strategy.skim_stem"]);
    let original = active_global(&conn, "strategy.skim_stem").unwrap();
    assert_eq!(relation_count(&conn, &original.id), 2);
    assert_eq!(original.last_observed_at.as_deref(), Some(NOW));
    assert_eq!(original.version, 1);
    assert_eq!(first.changes.len(), 1);
    assert_eq!(first.changes[0].action, "ADD");
    assert_eq!(first.changes[0].memory_id, original.id);
    assert_eq!(first.changes[0].statement, original.content);

    let second = promote_cross_module_memories(&conn, "local", LATER).unwrap();
    assert!(second.promoted.is_empty() && second.updated.is_empty());
    assert!(second.changes.is_empty(), "an unchanged rerun changes nothing");
    let unchanged = active_global(&conn, "strategy.skim_stem").unwrap();
    assert_eq!(unchanged.id, original.id);
    assert_eq!(unchanged.content, original.content);
    // The pass observed it again even though the text is the same, so the stale
    // sweep cannot archive a memory this run just confirmed. `updated_at` still
    // records the last content change, and an unchanged row keeps its version.
    assert_eq!(unchanged.updated_at, original.updated_at);
    assert_eq!(unchanged.last_observed_at.as_deref(), Some(LATER));
    assert_eq!(unchanged.version, original.version);
    assert_eq!(active_global_count(&conn), 1);
    assert_eq!(relation_count(&conn, &original.id), 2);

    conn.execute(
        "UPDATE memory_items SET content=?1 WHERE id='mem-write'",
        ["Write the plan before drafting."],
    )
    .unwrap();
    let third = promote_cross_module_memories(&conn, "local", LATEST).unwrap();
    assert!(third.promoted.is_empty());
    assert_eq!(third.updated, vec!["strategy.skim_stem"]);
    let refreshed = active_global(&conn, "strategy.skim_stem").unwrap();
    assert_eq!(refreshed.id, original.id);
    assert_eq!(
        refreshed.content,
        "Read the stem first. / Write the plan before drafting."
    );
    assert_ne!(refreshed.content_hash, original.content_hash);
    assert_eq!(refreshed.updated_at, LATEST);
    assert_eq!(refreshed.last_observed_at.as_deref(), Some(LATEST));
    assert_eq!(
        refreshed.version,
        original.version + 1,
        "a content refresh must win the next optimistic-concurrency check"
    );
    assert_eq!(third.changes.len(), 1);
    assert_eq!(third.changes[0].action, "REFINE");
    assert_eq!(third.changes[0].memory_id, refreshed.id);
    assert_eq!(third.changes[0].statement, refreshed.content);
    assert_eq!(active_global_count(&conn), 1);
    assert_eq!(relation_count(&conn, &original.id), 2);
}

#[test]
fn a_full_global_scope_skips_promotion_without_failing() {
    let (_dir, conn) = open_db();
    for index in 0..128 {
        insert_memory(
            &conn,
            &format!("mem-cap-{index:03}"),
            "global",
            "strategy",
            "procedural",
            &format!("strategy.filler_{index:03}"),
            &format!("Filler memory {index}."),
        );
    }
    insert_memory(
        &conn,
        "mem-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Read the stem first.",
    );
    insert_memory(
        &conn,
        "mem-write",
        "activity:writing",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Plan before writing.",
    );
    insert_vocabulary(&conn, "vocab-abandon", "abandon", "abandon", "asset-A", 5);
    insert_vocabulary(&conn, "vocab-brittle", "brittle", "brittle", "asset-B", 4);
    insert_reading_outcome(&conn, "ev-a-wrong", "asset-A", false, None);
    insert_reading_outcome(&conn, "ev-b-wrong", "asset-B", false, None);

    let report = promote_cross_module_memories(&conn, "local", NOW).unwrap();

    assert!(report.promoted.is_empty() && report.updated.is_empty());
    assert!(active_global(&conn, "strategy.skim_stem").is_none());
    assert!(active_global(&conn, CHRONIC_KEY).is_none());
    assert_eq!(active_global_count(&conn), 128);
}

#[test]
fn an_archived_promotion_is_not_refreshed_or_recreated() {
    let (_dir, conn) = open_db();
    insert_memory(
        &conn,
        "mem-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Read the stem first.",
    );
    insert_memory(
        &conn,
        "mem-write",
        "activity:writing",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Plan before writing.",
    );
    promote_cross_module_memories(&conn, "local", NOW).unwrap();
    let row = active_global(&conn, "strategy.skim_stem").unwrap();
    archive_memory(
        &conn,
        &MemoryArchiveCommand {
            memory_id: row.id.clone(),
            expected_version: row.version as u64,
            actor_type: "user".into(),
            actor_id: Some("local".into()),
            reason: "inaccurate".into(),
        },
    )
    .unwrap();
    assert_eq!(memory_status(&conn, &row.id), "archived");
    let archived_version = memory_version(&conn, &row.id);

    // New source content would have refreshed an active row; an archived one
    // stays archived, byte for byte.
    conn.execute(
        "UPDATE memory_items SET content=?1 WHERE id='mem-write'",
        ["Plan the whole essay first."],
    )
    .unwrap();
    let rerun = promote_cross_module_memories(&conn, "local", LATER).unwrap();

    assert!(rerun.promoted.is_empty() && rerun.updated.is_empty());
    assert!(rerun.changes.is_empty());
    assert!(active_global(&conn, "strategy.skim_stem").is_none());
    assert_eq!(active_global_count(&conn), 0);
    let content: String = conn
        .query_row("SELECT content FROM memory_items WHERE id=?1", [&row.id], |r| r.get(0))
        .unwrap();
    assert_eq!(content, row.content);
    assert_eq!(memory_version(&conn, &row.id), archived_version);
}

/// Forget redacts the canonical key, so the same-key lookup cannot see it. The
/// supports_consolidation lineage from the still-active source memories keeps
/// pointing at the stable (now deleted) id, and that is the durable trace.
#[test]
fn a_forgotten_promotion_is_not_recreated() {
    let (_dir, conn) = open_db();
    insert_memory(
        &conn,
        "mem-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Read the stem first.",
    );
    insert_memory(
        &conn,
        "mem-write",
        "activity:writing",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Plan before writing.",
    );
    promote_cross_module_memories(&conn, "local", NOW).unwrap();
    let row = active_global(&conn, "strategy.skim_stem").unwrap();
    forget_memory(
        &conn,
        &MemoryForgetCommand {
            memory_id: row.id.clone(),
            expected_version: row.version as u64,
            actor_type: "user".into(),
            actor_id: Some("local".into()),
            reason: "user requested forget".into(),
        },
    )
    .unwrap();
    assert_eq!(memory_status(&conn, &row.id), "deleted");

    let rerun = promote_cross_module_memories(&conn, "local", LATER).unwrap();

    assert!(rerun.promoted.is_empty() && rerun.updated.is_empty());
    assert!(rerun.changes.is_empty());
    assert!(active_global(&conn, "strategy.skim_stem").is_none());
    assert_eq!(active_global_count(&conn), 0);
    assert_eq!(memory_status(&conn, &row.id), "deleted");
}

/// Rule B has no memory-item sources, but archive keeps its canonical key, so
/// the same-key non-active check is enough to honor the verdict.
#[test]
fn cross_module_promotion_preserves_explicit_global_memory() {
    let (_dir, conn) = open_db();
    for (id, scope, text) in [("mem-read", "activity:reading", "Read the stem first."), ("mem-write", "activity:writing", "Plan the paragraph first."), ("mem-owned", "global", "Keep my own rule.")] {
        insert_memory(&conn, id, scope, "strategy", "procedural", "strategy.stem", text);
    }
    conn.execute("UPDATE memory_items SET source_class='user_explicit' WHERE id='mem-owned'", []).unwrap();
    let before = active_global(&conn, "strategy.stem").unwrap();
    let report = promote_cross_module_memories(&conn, "local", NOW).unwrap();
    assert!(report.updated.is_empty() && report.promoted.is_empty());
    let after = active_global(&conn, "strategy.stem").unwrap();
    assert_eq!(before.content, after.content);
    assert_eq!(before.version, after.version);
    assert_eq!(relation_count(&conn, "mem-owned"), 0);
}

/// Combined content over the 320-byte budget: the first statement fits alone, so
/// it is kept whole and the second is skipped, never cut mid-sentence. Both
/// source memories still support the global row.
#[test]
fn over_budget_content_keeps_the_whole_first_statement_only() {
    let (_dir, conn) = open_db();
    let first = format!("Alpha {}.", "a".repeat(200));
    let second = format!("Beta {}.", "b".repeat(200));
    insert_memory(
        &conn,
        "mem-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        &first,
    );
    insert_memory(
        &conn,
        "mem-write",
        "activity:writing",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        &second,
    );

    let report = promote_cross_module_memories(&conn, "local", NOW).unwrap();

    assert_eq!(report.promoted, vec!["strategy.skim_stem"]);
    let row = active_global(&conn, "strategy.skim_stem").expect("one global memory");
    assert_eq!(row.content, first);
    assert!(!row.content.contains("Beta"), "{}", row.content);
    assert_eq!(relation_count(&conn, &row.id), 2);
}

/// A first statement over the budget is skipped, and a shorter later statement
/// that fits is kept whole instead of the group being dropped.
#[test]
fn an_oversized_first_statement_is_skipped_for_a_shorter_later_one() {
    let (_dir, conn) = open_db();
    let oversized = format!("Gamma {}.", "g".repeat(320));
    insert_memory(
        &conn,
        "mem-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        &oversized,
    );
    insert_memory(
        &conn,
        "mem-write",
        "activity:writing",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        "Short rule.",
    );

    let report = promote_cross_module_memories(&conn, "local", NOW).unwrap();

    assert_eq!(report.promoted, vec!["strategy.skim_stem"]);
    let row = active_global(&conn, "strategy.skim_stem").expect("one global memory");
    assert_eq!(row.content, "Short rule.");
    assert_eq!(relation_count(&conn, &row.id), 2);
}

/// When no statement fits the budget there is nothing safe to promote: no global
/// row is created, and the weekly pass still succeeds.
#[test]
fn all_statements_over_budget_skip_promotion_without_failing() {
    let (_dir, conn) = open_db();
    let delta = format!("Delta {}.", "d".repeat(330));
    let epsilon = format!("Epsilon {}.", "e".repeat(330));
    insert_memory(
        &conn,
        "mem-read",
        "activity:reading",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        &delta,
    );
    insert_memory(
        &conn,
        "mem-write",
        "activity:writing",
        "strategy",
        "procedural",
        "strategy.skim_stem",
        &epsilon,
    );

    let report = promote_cross_module_memories(&conn, "local", NOW).unwrap();

    assert!(report.promoted.is_empty() && report.updated.is_empty());
    assert!(report.changes.is_empty());
    assert!(active_global(&conn, "strategy.skim_stem").is_none());
    assert_eq!(active_global_count(&conn), 0);
}

#[test]
fn expiry_compares_instants_not_text_and_a_malformed_valid_to_stays_visible() {
    let (_dir, conn) = open_db();
    // Promotion needs a key in two scopes; each case pairs a probe with a plain partner.
    let cases = [
        ("live", "2026-11-13T12:00:00-14:00", true),
        ("gone", "2026-11-14T10:00:00+14:00", false),
        ("bad", "not-a-timestamp", true),
        ("far", "2099-01-01T00:00:00+14:00", true),
    ];
    for (name, valid_to, _) in cases {
        let key = format!("strategy.expiry_{name}");
        insert_memory(&conn, &format!("mem-{name}-r"), "activity:reading", "strategy", "procedural", &key, "Probe.");
        insert_memory(&conn, &format!("mem-{name}-w"), "activity:writing", "strategy", "procedural", &key, "Partner.");
        conn.execute("UPDATE memory_items SET valid_to=?2 WHERE id=?1", params![format!("mem-{name}-r"), valid_to]).unwrap();
    }

    promote_cross_module_memories(&conn, "local", NOW).unwrap();

    for (name, _, promoted) in cases {
        let key = format!("strategy.expiry_{name}");
        assert_eq!(active_global(&conn, &key).is_some(), promoted, "{name}");
    }
}
