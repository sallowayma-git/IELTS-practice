use std::path::{Path, PathBuf};

use ielts_db::reading_similarity::reading_similar_practice_for_attempt;
use ielts_db::{
    build_reading_similarity_index, migrate, reading_similar_practice, seed_builtin_reading_pack,
    submit_reading_attempt,
};
use ielts_domain::{Activity, ReadingSimilarityStatus as Status};
use rusqlite::Connection;
use serde_json::json;

fn pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/resource-pack/reading")
}

#[test]
fn bundled_vectors_are_reproducible_and_recommend_real_passage_pairs() {
    let pack = pack();
    let started = std::time::Instant::now();
    let index = build_reading_similarity_index(&pack).unwrap();
    let bytes = serde_json::to_vec(&index).unwrap();
    eprintln!(
        "Precomputed {} bytes in {:?}",
        bytes.len(),
        started.elapsed()
    );
    let repeated = serde_json::to_vec(&build_reading_similarity_index(&pack).unwrap()).unwrap();
    assert_eq!(repeated, bytes);
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    let seeded = seed_builtin_reading_pack(&conn, &pack).unwrap();
    let data: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let entries = data["entries"].as_object().unwrap();
    assert_eq!(entries.len(), seeded.imported);
    eprintln!(
        "Materials with usable comparisons: {}/{}",
        entries
            .values()
            .filter(|entry| !entry["candidates"].as_array().unwrap().is_empty())
            .count(),
        entries.len()
    );

    let left = reading_similar_practice(&conn, "p1-high-01", None, &index).unwrap();
    assert_eq!(left.status, Status::Ready);
    assert_eq!(left.recommendations[0].asset_id, "p1-high-90");
    assert!(left
        .recommendations
        .iter()
        .all(|item| item.asset_id != "p1-high-01"));
    for item in &left.recommendations {
        let loaded = ielts_db::load_practice_asset_payload(&conn, &item.asset_id).unwrap();
        assert_eq!(item.revision, loaded.asset.fingerprint);
        let segments = ielts_db::library_search::extract_practice_library_segments(
            &loaded.payload,
            Activity::Reading,
        );
        let segment = segments
            .iter()
            .find(|segment| segment.locator == item.locator)
            .unwrap();
        assert!(segment.text.contains(item.excerpt.trim_matches('…')));
        assert!(item.source_locator.starts_with("passage/"));
        assert!(item.shared_terms.len() >= 3);
    }

    for id in [
        "p1-high-01",
        "p1-high-90",
        "p1-high-79",
        "p1-high-05",
        "p3-high-184",
    ] {
        let result = reading_similar_practice(&conn, id, None, &index).unwrap();
        eprintln!(
            "{id} => {:?}",
            result
                .recommendations
                .iter()
                .map(|item| (&item.asset_id, &item.title, &item.shared_terms))
                .collect::<Vec<_>>(),
        );
    }
}

#[test]
fn completed_attempt_lookup_never_attaches_stale_or_duplicate_exercises() {
    let pack = pack();
    let index = build_reading_similarity_index(&pack).unwrap();
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    seed_builtin_reading_pack(&conn, &pack).unwrap();
    assert!(reading_similar_practice_for_attempt(&conn, "similarity-attempt", &index).is_err());
    let command = serde_json::from_value(json!({
        "attemptId": "similarity-attempt",
        "assetId": "p1-high-01",
        "answers": {"q1": "viii"},
        "idempotencyKey": "similarity-attempt-submit"
    }))
    .unwrap();
    submit_reading_attempt(&conn, &command).unwrap();

    let initial =
        reading_similar_practice_for_attempt(&conn, "similarity-attempt", &index).unwrap();
    assert_eq!(initial.status, Status::Ready);
    let stale_recommendation = &initial.recommendations[0].asset_id;
    conn.execute(
        "UPDATE practice_assets SET fingerprint = 'updated' WHERE id = ?1",
        [stale_recommendation],
    )
    .unwrap();
    let filtered =
        reading_similar_practice_for_attempt(&conn, "similarity-attempt", &index).unwrap();
    assert!(!filtered
        .recommendations
        .iter()
        .any(|item| &item.asset_id == stale_recommendation));
    let unique = filtered
        .recommendations
        .iter()
        .map(|item| &item.asset_id)
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(unique.len(), filtered.recommendations.len());

    conn.execute(
        "UPDATE attempts SET submitted_asset_fingerprint = 'old' WHERE id = 'similarity-attempt'",
        [],
    )
    .unwrap();
    let stale = reading_similar_practice_for_attempt(&conn, "similarity-attempt", &index).unwrap();
    assert_eq!(stale.status, Status::Stale);
    assert!(stale.recommendations.is_empty());
    conn.execute(
        "UPDATE attempts SET submitted_asset_fingerprint = NULL WHERE id = 'similarity-attempt'",
        [],
    )
    .unwrap();
    let legacy = reading_similar_practice_for_attempt(&conn, "similarity-attempt", &index).unwrap();
    assert_eq!(legacy.status, Status::Unavailable);
    assert!(legacy.recommendations.is_empty());
}
