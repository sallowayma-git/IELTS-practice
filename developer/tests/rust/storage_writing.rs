#[test]
fn storage_chart_snapshot_and_mirror_are_independent() {
    let (dir, c) = open_db();
    for i in 0..100 {
        submit_chart_for_clone(&c, "chart", &format!("essay-{i}"), None);
    }
    let backup = dir.path().join("snapshots");
    let mirror = tempdir().unwrap();
    let now = chrono::Local::now();
    ielts_db::snapshot_daily(&c, &backup, now).unwrap();
    ielts_db::sync_mirror(&backup, mirror.path(), now).unwrap();
    let mirrored = ielts_db::safety::mirror_subdir(mirror.path());
    let file = ielts_db::safety::latest_snapshot(&mirrored, "daily")
        .unwrap()
        .unwrap()
        .1;
    assert_eq!(
        std::fs::read_dir(mirrored.join("chart-files"))
            .unwrap()
            .filter(|file| file.as_ref().unwrap().file_name().len() == 64)
            .count(),
        1
    );
    drop(c);
    drop(dir);
    let package = ielts_db::read_restore_point(&file).unwrap();
    assert_eq!(package.chart_files.len(), 1);
    let (other, target) = open_db();
    assert!(ielts_db::import_backup(&target, &package, true).unwrap().ok);
    assert!(!other.path().join("chart-files").exists());
    assert!(
        ielts_db::import_backup(&target, &package, false)
            .unwrap()
            .ok
    );
    assert_eq!(
        get_history_detail(&target, "essay-99")
            .unwrap()
            .chart_image
            .as_deref(),
        Some(CHART_A)
    );
    let hash = package.chart_files.keys().next().unwrap();
    std::fs::write(mirrored.join("chart-files").join(hash), b"broken").unwrap();
    assert!(ielts_db::read_restore_point(&file).is_err());
}
#[test]
#[ignore = "long-running storage audit"]
fn storage_writing_scale() {
    let (_dir, c) = open_db();
    for i in 0..1000 {
        let id = format!("essay-{i:04}");
        save_writing_draft(
            &c,
            &draft_cmd(
                &id,
                &"Practical skills matter in modern education. ".repeat(40),
                &id,
            ),
        )
        .unwrap();
        submit_writing_attempt(
            &c,
            &SubmitAttemptCommand {
                attempt_id: id.clone(),
                idempotency_key: id.clone(),
            },
        )
        .unwrap();
        let run = start_evaluation(
            &c,
            &StartEvaluationCommand {
                attempt_id: id.clone(),
                idempotency_key: id,
                task_type: Some("task2".into()),
                retry_of: None,
            },
            &DeterministicProvider,
        )
        .unwrap();
        let events = list_events(&c, &run.evaluation.id, 0).unwrap();
        assert_eq!(
            events.last().unwrap().payload["evaluation"],
            serde_json::json!(run.evaluation)
        );
    }
    println!(
        "WRITING n=1000 db={}",
        c.query_row(
            "SELECT page_size*page_count FROM pragma_page_size,pragma_page_count",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap()
    );
}
#[test]
#[ignore = "long-running storage audit"]
fn storage_backups_scale() {
    let (dir, c) = open_db();
    submit_chart_for_clone(&c, "picture", "essay", None);
    let backups = dir.path().join("snapshots");
    for n in 0..365 {
        ielts_db::snapshot_daily(
            &c,
            &backups,
            chrono::Local::now() - chrono::Duration::days(364 - n),
        )
        .unwrap();
    }
    let mut kept = 0;
    for file in std::fs::read_dir(backups).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|e| e == "db") {
            let p = ielts_db::read_restore_point(&path).unwrap();
            assert_eq!(p.chart_files.len(), 1);
            kept += 1;
        }
    }
    println!("BACKUP days=365 kept={kept}");
    assert!((7..=11).contains(&kept));
}

#[test]
fn a_current_backup_carries_charts_receipt_pools_and_word_copies_and_restores_them() {
    let (_dir, c) = open_db();
    submit_chart_for_clone(&c, "chart", "essay", None);
    c.execute_batch(
        "INSERT INTO endless_sessions(id,status,pool_policy_json,pool_json,created_at,updated_at) VALUES('s','active','{}','[]','now','now');
         INSERT INTO receipt_pools VALUES('s','d','[\"p1\"]');
         INSERT INTO sync_revisions VALUES('v:word:alpha','r','{\"Document\":{\"body\":{\"term\":\"alpha\"},\"parents\":[]}}','kept','2026-12-01 00:00:00');
         INSERT INTO sync_revisions VALUES('v:draft:waiting','p','{\"Document\":{\"body\":{},\"parents\":[]}}','pending','2026-12-01 00:00:00');
         INSERT INTO sync_revisions VALUES('v:list:old','h','null','head','2026-12-01 00:00:00')",
    )
    .unwrap();
    let package = ielts_db::create_backup_package(&c, "test").unwrap();
    assert_eq!(package.manifest.schema_version, ielts_db::backup::BACKUP_SCHEMA_VERSION);
    assert_eq!(package.chart_files.len(), 1);
    let (other, target) = open_db();
    let report = ielts_db::import_backup(&target, &package, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    let count = |sql: &str| target.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(count("SELECT count(*) FROM receipt_pools"), 1);
    assert_eq!(count("SELECT count(*) FROM sync_revisions WHERE state='kept' AND object_key='v:word:alpha'"), 1);
    assert_eq!(count("SELECT count(*) FROM sync_revisions WHERE state='pending' AND object_key='v:draft:waiting'"), 1);
    assert_eq!(count("SELECT count(*) FROM sync_revisions WHERE state='head'"), 0);
    assert_eq!(count("SELECT count(*) FROM chart_files"), 1);
    assert!(other.path().join("chart-files").exists());
}
