mod tests {
    use super::*;

    fn db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let mut conn =
            crate::open_connection(&crate::DbOpenOptions::create(dir.path().join("daily.db")))
                .unwrap();
        crate::migrate(&mut conn).unwrap();
        (dir, conn)
    }

    fn add(conn: &Connection, day: &str, subject: &str) -> Value {
        apply(
            conn,
            day,
            Action::Add {
                activity: subject.into(),
                title: "my task".into(),
                minutes: 10,
            },
        )
        .unwrap()
    }

    #[test]
    fn read_check_edit_remove_are_scoped_to_today() {
        let (_dir, conn) = db();
        let day = crate::local_day::local_day_of(&Utc::now());
        assert_eq!(apply(&conn, &day, Action::Read).unwrap(), json!([]));
        assert_eq!(
            conn.query_row("SELECT count(*) FROM study_plans", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        let row = add(&conn, &day, "manual");
        let id = row[0]["id"].as_str().unwrap().to_string();
        assert_eq!(
            apply(
                &conn,
                &day,
                Action::Check {
                    id: id.clone(),
                    done: true
                }
            )
            .unwrap()[0]["done"],
            true
        );
        let changed = apply(
            &conn,
            &day,
            Action::Edit {
                id: id.clone(),
                activity: "reading".into(),
                title: "new".into(),
                minutes: 12,
            },
        )
        .unwrap();
        assert_eq!(changed[0]["done"], false);
        assert!(apply(&conn, "2001-01-01", Action::Remove { id: id.clone() }).is_err());
        apply(&conn, &day, Action::Remove { id }).unwrap();
        assert_eq!(apply(&conn, &day, Action::Today).unwrap(), json!([]));
    }

    fn submit(conn: &Connection, id: &str, asset: &str, at: &str, answer: &str, kind: &str) {
        conn.execute("INSERT OR IGNORE INTO practice_assets(id,activity,source_kind,title,schema_version,fingerprint,created_at,updated_at) VALUES(?1,'reading','builtin','test',1,?1,?2,?2)",params![asset,at]).unwrap();
        conn.execute("INSERT INTO attempts(id,activity,asset_id,mode,status,started_at,submitted_at,schema_version,created_at,updated_at) VALUES(?1,'reading',?2,'practice','completed',?3,?3,1,?3,?3)",params![id,asset,at]).unwrap();
        conn.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct,question_kind) VALUES(?1,'q1',?2,1,?3)",params![id,json!(answer).to_string(),kind]).unwrap();
    }

    #[test]
    fn only_one_new_matching_submission_validates_a_probe() {
        let (_dir, conn) = db();
        let day = "2026-02-19";
        let (from, to) = crate::local_day::day_bounds(day).unwrap();
        let start = instant(&from).unwrap();
        let stamp = |minute| (start + chrono::Duration::minutes(minute)).to_rfc3339();
        let window = WeeklyWindow::new("week", start, instant(&to).unwrap());
        conn.execute("INSERT INTO study_plans(id,user_id,goal,available_minutes,created_at,updated_at) VALUES('daily:2026-02-19','local','test',15,?1,?1)",[stamp(2)]).unwrap();
        let probe =
            json!({"skillKey":"reading.tfng","probeKind":"novel_item","avoidAssetIds":["avoid"]});
        conn.execute("INSERT INTO study_plan_items(id,plan_id,skill_probe,why_text,estimated_minutes,created_at) VALUES('probe','daily:2026-02-19',?1,'private title',15,?2)",params![probe.to_string(),stamp(2)]).unwrap();
        submit(&conn, "early", "seen", &stamp(1), "TRUE", "tfng");
        submit(&conn, "repeat", "seen", &stamp(3), "TRUE", "tfng");
        submit(&conn, "excluded", "avoid", &stamp(4), "TRUE", "tfng");
        submit(&conn, "wrong", "another", &stamp(5), "TRUE", "matching");
        conn.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct,question_kind)
            VALUES('wrong','q2','null',0,'tfng')", []).unwrap();
        submit(&conn, "blank", "blank", &stamp(6), "", "tfng");
        assert_eq!(
            weekly_checks(&conn, &window).unwrap()[0]["execution"],
            "unknown"
        );
        conn.execute("INSERT INTO study_plan_items(id,plan_id,skill_probe,why_text,estimated_minutes,created_at) VALUES('custom','daily:2026-02-19','reading','generic',15,?1)",[stamp(7)]).unwrap();
        submit(
            &conn,
            "fresh",
            "unseen",
            &stamp(8),
            "TRUE",
            "true_false_not_given",
        );
        conn.execute("INSERT INTO attempt_answers(attempt_id,question_id,answer_json,is_correct,question_kind,weight)
            VALUES ('fresh','q2','null',0,'tfng',1),
                   ('fresh','q3','[]',0,'tfng',1),
                   ('fresh','q4','null',0,'matching',1),
                   ('fresh','q5','null',NULL,'tfng',1),
                   ('fresh','q6','null',0,'tfng',0)", []).unwrap();
        let rows = apply(&conn, day, Action::Read).unwrap();
        assert_eq!(rows[0]["result"]["attemptId"], "fresh");
        assert_eq!(rows[0]["result"]["correct"], 1);
        assert_eq!(rows[0]["result"]["total"], 3);
        let attempts = submissions(&conn, day).unwrap();
        let fresh = attempts.iter().find(|s| s.id == "fresh").unwrap();
        assert_eq!(
            outcome(&json!("reading"), fresh),
            Some(json!({"correct":1,"total":4}))
        );
        let blank = attempts.iter().find(|s| s.id == "blank").unwrap();
        assert_eq!(outcome(&json!("reading"), blank), None);
        assert_eq!(rows[1]["done"], false);
        let package = crate::create_backup_package(&conn, "test").unwrap();
        let (_restored_dir, restored) = db();
        let report = crate::import_backup(&restored, &package, false).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        assert_eq!(apply(&restored, day, Action::Read).unwrap(), rows);
        crate::safety::with_delete_gate(&restored, || {
            restored.execute("DELETE FROM attempts WHERE id='fresh'", [])?;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            apply(&restored, day, Action::Read).unwrap()[0]["done"],
            false
        );
        let checks = weekly_checks(&conn, &window).unwrap();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0]["result"], json!({"correct":1,"total":3}));
        assert!(!checks[0].to_string().contains("private title"));
        conn.execute("UPDATE study_plan_items SET done=1 WHERE id='probe'", [])
            .unwrap();
        let manual = weekly_checks(&conn, &window).unwrap();
        assert_eq!(manual[0]["execution"], "manual");
        assert!(manual[0].get("result").is_none());
    }

    #[test]
    fn ungraded_writing_and_dictation_session_have_distinct_receipts() {
        let (_dir, conn) = db();
        let day = crate::local_day::local_day_of(&Utc::now());
        add(&conn, &day, "writing");
        add(&conn, &day, "dictation");
        add(&conn, &day, "dictation");
        let at = Utc::now().to_rfc3339();
        conn.execute("INSERT INTO attempts(id,activity,mode,status,started_at,submitted_at,content_text,schema_version,created_at,updated_at) VALUES('essay','writing','practice','submitted',?1,?1,'content',1,?1,?1)",[&at]).unwrap();
        conn.execute("INSERT INTO vocabulary_items(id,term,normalized_term,created_at,updated_at) VALUES('word','word','word',?1,?1)",[&at]).unwrap();
        for grade in [1, 3] {
            conn.execute("INSERT INTO vocabulary_answer_log(id,item_id,session_id,answered_at,recognition,grade,answer_mode,practice_mode) VALUES(?1,'word','session',?2,1,?1,'dictation','dictation')",params![grade,at]).unwrap();
        }
        let rows = apply(&conn, &day, Action::Read).unwrap();
        assert_eq!(rows[0]["done"], true);
        assert!(rows[0]["result"]["band"].is_null());
        assert_eq!(rows[1]["result"]["correct"], 1);
        assert_eq!(rows[1]["result"]["total"], 2);
        assert_eq!(rows[2]["done"], false);
    }

    #[test]
    fn learning_events_seed_once_even_after_removing_every_suggestion() {
        let (_dir, conn) = db();
        let now = Utc::now();
        let day = crate::local_day::local_day_of(&now);
        for index in 0..4 {
            let id = format!("ev-{index}");
            let stamp = (now - chrono::Duration::minutes(10 - index)).to_rfc3339();
            let payload = json!({"attemptId":id,"assetId":id,"questionId":"q1","attemptOrdinal":1,
                "isCorrect":false,"questionKind":"tfng","changeCount":0,"visitCount":1,"elapsedMs":900,"firstTryCorrect":false});
            conn.execute("INSERT INTO learning_events (id,user_id,event_type,source_kind,source_id,idempotency_key,
                activity,asset_id,question_id,occurred_at,payload_json,schema_version,consolidation_state,sensitivity,created_at,updated_at)
                VALUES (?1,'local','reading_question_outcome','test',?1,?1,'reading',?1,'q1',?2,?3,1,'pending','normal',?2,?2)",
                params![id,stamp,payload.to_string()]).unwrap();
        }
        let rows = apply(&conn, &day, Action::Today).unwrap();
        assert_eq!(rows[0]["skill"], "reading.tfng", "{rows}");
        assert_eq!(rows, apply(&conn, &day, Action::Today).unwrap());
        for row in rows.as_array().unwrap() {
            apply(
                &conn,
                &day,
                Action::Remove {
                    id: row["id"].as_str().unwrap().into(),
                },
            )
            .unwrap();
        }
        assert_eq!(apply(&conn, &day, Action::Today).unwrap(), json!([]));
    }
}
