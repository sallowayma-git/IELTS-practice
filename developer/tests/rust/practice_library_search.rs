use std::path::{Path, PathBuf};
use std::time::Instant;

use ielts_db::{
    import_asset_payload_file, migrate, open_connection, search_practice_library,
    seed_builtin_listening_pack, seed_builtin_reading_pack, seed_builtin_writing_catalog,
    DbOpenOptions,
};
use ielts_domain::{
    Activity, PracticeLibraryCoverage, PracticeLibraryEvidenceKind as Kind,
    SearchPracticeLibraryQuery,
};
use rusqlite::Connection;
use serde_json::json;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn db(path: &Path) -> Connection {
    let mut conn = open_connection(&DbOpenOptions::create(path.join("atlas.db"))).unwrap();
    migrate(&mut conn).unwrap();
    conn
}

fn text(query: &str) -> SearchPracticeLibraryQuery {
    SearchPracticeLibraryQuery {
        query: Some(query.into()),
        ..Default::default()
    }
}

#[test]
fn seeded_full_library_finds_evidence_and_related_materials() {
    let directory = tempfile::tempdir().unwrap();
    let conn = db(directory.path());
    let resources = repo().join("assets");
    let reading =
        seed_builtin_reading_pack(&conn, &resources.join("resource-pack/reading")).unwrap();
    let listening =
        seed_builtin_listening_pack(&conn, &resources.join("resource-pack/listening")).unwrap();
    let writing = seed_builtin_writing_catalog(
        &conn,
        &resources.join("generated/writing-topics/bc-task2-2024-12_2025-01.catalog.json"),
    )
    .unwrap();
    // The production search uses a dedicated read-only connection. An
    // unrelated writer may hold its connection while this reads the catalogue.
    conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    let read =
        open_connection(&DbOpenOptions::read_only(directory.path().join("atlas.db"))).unwrap();

    let phrase = text("Dried leaves from a nearby bush");
    let started = Instant::now();
    let result = search_practice_library(&read, &phrase).unwrap();
    conn.execute_batch("ROLLBACK").unwrap();
    let conn = read;
    eprintln!(
        "Installed material search elapsed: {} ms",
        started.elapsed().as_millis()
    );
    let started = Instant::now();
    assert_eq!(search_practice_library(&conn, &phrase).unwrap(), result);
    eprintln!(
        "Repeated material search elapsed: {} ms",
        started.elapsed().as_millis()
    );
    assert_eq!(
        result.coverage,
        vec![
            PracticeLibraryCoverage {
                activity: Activity::Reading,
                materials: reading.declared,
                searchable_materials: reading.imported,
            },
            PracticeLibraryCoverage {
                activity: Activity::Listening,
                materials: listening,
                searchable_materials: listening,
            },
            PracticeLibraryCoverage {
                activity: Activity::Writing,
                materials: writing.declared,
                searchable_materials: writing.created as usize,
            },
        ]
    );
    let hit = &result.hits[0];
    assert_eq!(hit.asset_id, "p1-high-01");
    assert_eq!(hit.kind, Kind::Passage);
    assert!(hit.locator.starts_with("passage/passage-main/"));
    assert!(hit
        .excerpt
        .contains("Dried leaves from a nearby bush fell into the boiling water"));
    assert_eq!(hit.revision.len(), 64);

    let started = Instant::now();
    let exact = search_practice_library(
        &conn,
        &SearchPracticeLibraryQuery {
            asset_id: Some("p1-high-05".into()),
            question_id: Some("Q02".into()),
            ..Default::default()
        },
    )
    .unwrap();
    eprintln!(
        "Known asset/question lookup elapsed: {} µs",
        started.elapsed().as_micros()
    );
    let hit = &exact.hits[0];
    assert_eq!(hit.kind, Kind::Question);
    assert_eq!(hit.question_id.as_deref(), Some("q2"));
    assert!(hit.locator.starts_with("questionGroups/group-1/bodyHtml/"));
    assert!(hit.excerpt.contains("Mansfield won a prize for a story"));

    let started = Instant::now();
    let related = search_practice_library(
        &conn,
        &SearchPracticeLibraryQuery {
            activity: Some(Activity::Writing),
            limit: Some(6),
            ..text("public transport")
        },
    )
    .unwrap();
    eprintln!(
        "Writing-only search elapsed: {} ms",
        started.elapsed().as_millis()
    );
    assert!(related.hits.len() >= 2);
    assert!(related
        .hits
        .iter()
        .all(|hit| hit.kind == Kind::WritingPrompt));
    let ids = related
        .hits
        .iter()
        .map(|hit| &hit.asset_id)
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(ids.len(), related.hits.len());
    assert!(related.hits[0]
        .excerpt
        .to_lowercase()
        .contains("public transport"));
    let repeated = search_practice_library(
        &conn,
        &SearchPracticeLibraryQuery {
            activity: Some(Activity::Writing),
            limit: Some(6),
            ..text("public transport")
        },
    )
    .unwrap();
    assert_eq!(repeated, related);

    let weak = search_practice_library(
        &conn,
        &SearchPracticeLibraryQuery {
            activity: Some(Activity::Reading),
            ..text("tea quantum-entangled unobtainium reactors")
        },
    )
    .unwrap();
    assert!(weak.hits.is_empty());

    // Holdouts exercise the same source scope Coach uses, with the current
    // material excluded. Rare words in unrelated materials are insufficient.
    let coach_query = |query| SearchPracticeLibraryQuery {
        activity: Some(Activity::Reading),
        exclude_asset_id: Some("p1-high-01".into()),
        ..text(query)
    };
    let positive = search_practice_library(
        &conn,
        &coach_query("New Zealand fiction childhood stories playwright memories"),
    )
    .unwrap();
    assert_eq!(positive.coverage[0].materials, reading.declared - 1);
    assert_eq!(positive.hits[0].asset_id, "p1-high-05");
    assert!(positive.hits[0].excerpt.contains("New Zealand"));
    for unmatched in [
        "Mansfield astrophysical calibration sodium vapor quasar",
        "ticket etiquette maritime astronomical manganese",
    ] {
        assert!(
            search_practice_library(&conn, &coach_query(unmatched))
                .unwrap()
                .hits
                .is_empty(),
            "{unmatched}"
        );
    }
}

#[test]
fn listening_candidates_include_visible_stems_and_omit_review_material() {
    let directory = tempfile::tempdir().unwrap();
    let conn = db(directory.path());
    seed_builtin_listening_pack(
        &conn,
        &repo().join("developer/tests/fixtures/listening-pack"),
    )
    .unwrap();
    let result = search_practice_library(
        &conn,
        &SearchPracticeLibraryQuery {
            activity: Some(Activity::Listening),
            asset_id: Some("l1-e2e".into()),
            question_id: Some("q5".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(result.coverage[0].searchable_materials, 1);
    assert!(result.hits.iter().any(|hit| {
        hit.question_id.as_deref() == Some("q5")
            && hit.kind == Kind::Question
            && hit.excerpt.contains("The morning session is aimed at")
    }));
    assert!(result
        .hits
        .iter()
        .all(|hit| !hit.excerpt.contains("evening session")));
    assert!(search_practice_library(&conn, &text("waterproof"))
        .unwrap()
        .hits
        .is_empty());
}

#[test]
fn current_local_revisions_and_scope_control_matches() {
    let directory = tempfile::tempdir().unwrap();
    let conn = db(directory.path());
    let path = directory.path().join("sample.json");
    let payload = json!({
        "examId": "local-one",
        "meta": {"title":"Crane study"},
        "passage": {"blocks": [{"blockId":"part-one","html":
            "<p>Sandhill &amp; Siberian cranes migrate.</p><div hidden>invisibleword</div><p style='color:red; DISPLAY:/* optional */none !important'>privatestyle</p><p style='visibility: hidden'>privatevisibility</p>"}]},
        "questionGroups": [{"groupId":"group", "kind":"completion", "questionIds":["q1","q2"],
            "bodyHtml":"<p>1. Prefered <input name=q1 data-answer=privatekey></p><p>2. Another <input name=q2></p>"
        }],
        "answerKey":{"q1":"secretanswer"},
        "reviewExplanations": {"passageNotes":[{"text":"privateexplanation"}]},
    });
    std::fs::write(&path, payload.to_string()).unwrap();
    import_asset_payload_file(&conn, &path).unwrap();
    let mut query = text("sandhill");
    let result = search_practice_library(&conn, &query).unwrap();
    assert_eq!(
        result.hits[0].excerpt,
        "Sandhill & Siberian cranes migrate."
    );
    assert_eq!(result.coverage[0].searchable_materials, 1);
    query.exclude_asset_id = Some("local-one".into());
    assert!(search_practice_library(&conn, &query)
        .unwrap()
        .hits
        .is_empty());
    query.asset_id = Some("local-one".into());
    assert!(search_practice_library(&conn, &query).is_err());
    for secret in [
        "invisibleword",
        "privatestyle",
        "privatevisibility",
        "privatekey",
        "secretanswer",
        "privateexplanation",
    ] {
        assert!(search_practice_library(&conn, &text(secret))
            .unwrap()
            .hits
            .is_empty());
    }
    conn.execute(
        "UPDATE practice_assets SET metadata_json = ?1 WHERE id = 'local-one'",
        [r#"{"remoteProvider":"jiufen"}"#],
    )
    .unwrap();
    let remote = search_practice_library(&conn, &text("Crane study")).unwrap();
    assert!(remote.hits.is_empty());
    assert_eq!(remote.coverage[0].materials, 0);
    conn.execute(
        "UPDATE practice_assets SET metadata_json = NULL WHERE id = 'local-one'",
        [],
    )
    .unwrap();
    let verified = search_practice_library(&conn, &text("Crane study")).unwrap();
    assert_eq!(verified.hits.len(), 1);
    // Payload integrity is verified at install; at runtime a missing file is
    // what drops a material from full-text search.
    std::fs::remove_file(&path).unwrap();
    let damaged = search_practice_library(&conn, &text("sandhill")).unwrap();
    assert_eq!(damaged.coverage[0].materials, 1);
    assert_eq!(damaged.coverage[0].searchable_materials, 0);
    assert!(damaged.hits.is_empty());
    let title_only = search_practice_library(&conn, &text("Crane study")).unwrap();
    assert_eq!(title_only.hits[0].kind, Kind::Title);
}
