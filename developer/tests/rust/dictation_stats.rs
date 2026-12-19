use super::super::{
    dismiss_vocab_dictation_mistakes, list_vocab_dictation_mistakes, set_vocab_dictation_known,
    upsert_vocab, UpsertVocabCommand,
};
use super::*;
use crate::DbError;

const OFFSET: i32 = 8 * 60;

fn db() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", true).unwrap();
    crate::migrate(&mut conn).unwrap();
    conn
}

fn word(conn: &Connection, id: &str) {
    upsert_vocab(
        conn,
        &UpsertVocabCommand {
            id: Some(id.into()),
            term: id.into(),
            definition: None,
            phonetic: None,
            part_of_speech: None,
            example: None,
            source_asset_id: None,
            source_attempt_id: None,
            tags: vec![],
        },
    )
    .unwrap();
}

/// 2026-03-10 12:00 UTC is 20:00 on 2026-03-10 at UTC+8.
fn now() -> DateTime<Utc> {
    "2026-03-10T12:00:00Z".parse().unwrap()
}

fn stats(conn: &Connection, days: u32) -> VocabDictationStats {
    stats_at(conn, days, OFFSET, now()).unwrap()
}

fn log(conn: &Connection, item: &str, session: &str, at: &str, correct: bool, mode: &str) {
    conn.execute(
        "INSERT INTO vocabulary_answer_log (id, item_id, list_id, session_id, answered_at, recognition,
            grade, spelling_answer, spelling_misses, skipped, final, answer_mode, practice_mode)
         VALUES (?1, ?2, '', ?3, ?4, 0, ?5, 'x', ?6, 0, 0, 'dictation', ?7)",
        rusqlite::params![
            uuid::Uuid::new_v4().to_string(), item, session, at,
            if correct { 3 } else { 0 }, u32::from(!correct), mode
        ],
    )
    .unwrap();
}

fn review_row(conn: &Connection, item: &str, due: &str) {
    conn.execute(
        "INSERT INTO vocabulary_memory (item_id, stability, difficulty, interval_days, due_at, last_reviewed_at,
                                        last_grade)
         VALUES (?1, 1, 5, 1, ?2, '2026-03-01T00:00:00Z', 2)",
        rusqlite::params![item, due],
    )
    .unwrap();
}

#[test]
fn dismissal_hides_a_word_until_it_is_missed_again() {
    let conn = db();
    word(&conn, "a");
    word(&conn, "b");
    log(&conn, "a", "s1", "2026-03-01T00:00:00.000Z", false, "dictation");
    log(&conn, "b", "s1", "2026-03-01T00:01:00.000Z", false, "dictation");
    assert_eq!(list_vocab_dictation_mistakes(&conn).unwrap().len(), 2);
    dismiss_vocab_dictation_mistakes(&conn, &["a".to_owned()], false).unwrap();
    let open = list_vocab_dictation_mistakes(&conn).unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].item_id, "b");
    log(&conn, "a", "s2", "2099-01-01T00:00:00.000Z", false, "dictation");
    let reopened = list_vocab_dictation_mistakes(&conn).unwrap();
    let a = reopened.iter().find(|miss| miss.item_id == "a").unwrap();
    assert_eq!(a.wrong_count, 1);
}

#[test]
fn dismissal_validates_ids_and_can_drop_the_review_schedule() {
    let conn = db();
    word(&conn, "a");
    review_row(&conn, "a", "2026-03-01T00:00:00Z");
    let ids = vec!["a".to_owned()];
    assert!(matches!(
        dismiss_vocab_dictation_mistakes(&conn, &["missing".to_owned()], false),
        Err(DbError::Validation(_))
    ));
    assert!(dismiss_vocab_dictation_mistakes(&conn, &vec!["a".to_owned(); 5001], false).is_err());
    dismiss_vocab_dictation_mistakes(&conn, &ids, false).unwrap();
    let rows = |conn: &Connection| -> Vec<String> {
        let mut query = conn.prepare("SELECT item_id FROM vocabulary_memory").unwrap();
        query.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(rows(&conn), ["a"]);
    dismiss_vocab_dictation_mistakes(&conn, &ids, true).unwrap();
    assert!(rows(&conn).is_empty());
}

#[test]
fn learned_and_reviewed_split_by_local_day() {
    let conn = db();
    word(&conn, "a");
    word(&conn, "b");
    // Local 03-08 10:00, then local 03-10 09:00.
    log(&conn, "a", "s1", "2026-03-08T02:00:00.000Z", true, "dictation");
    log(&conn, "a", "s2", "2026-03-10T01:00:00.000Z", true, "recall");
    // UTC 03-09 but local 03-10 01:00: a first answer of the local day.
    log(&conn, "b", "s2", "2026-03-09T17:00:00.000Z", false, "dictation");
    let result = stats(&conn, 3);
    let dates: Vec<&str> = result.daily.iter().map(|day| day.date.as_str()).collect();
    assert_eq!(dates, ["2026-03-08", "2026-03-09", "2026-03-10"]);
    let counts: Vec<(u32, u32, u32, u32)> = result
        .daily
        .iter()
        .map(|day| (day.learned, day.reviewed, day.answers, day.correct))
        .collect();
    assert_eq!(counts, [(1, 0, 1, 1), (0, 0, 0, 0), (1, 1, 2, 1)]);
    assert_eq!(result.today, result.daily[2]);
    assert_eq!(result.totals.learned, 2);
    assert_eq!(result.totals.open_mistakes, 1);
    assert_eq!(result.totals.known, 0);
    let modes: Vec<(&str, u32, u32)> = result
        .by_mode
        .iter()
        .map(|mode| (mode.practice_mode.as_str(), mode.answers, mode.correct))
        .collect();
    assert_eq!(modes, [("dictation", 2, 1), ("recall", 1, 1)]);
}

#[test]
fn local_answers_and_due_dates_use_the_offset_at_each_instant() {
    let conn = db();
    word(&conn, "spring");
    word(&conn, "next");
    // America/New_York on March 8. The same UTC clock time on consecutive
    // dates is 23:30 on the 7th, then 00:30 on the 9th after the DST jump.
    let transition: DateTime<Utc> = "2026-03-08T07:00:00Z".parse().unwrap();
    let eastern = |at: DateTime<Utc>| {
        let hours = if at < transition { 5 } else { 4 };
        (at - Duration::hours(hours)).date_naive()
    };
    let first: NaiveDate = "2026-03-07".parse().unwrap();
    let last: NaiveDate = "2026-03-09".parse().unwrap();
    for (word, at) in [("spring", "2026-03-08T04:30:00Z"), ("next", "2026-03-09T04:30:00Z")] {
        log(&conn, word, "s", at, false, "dictation");
        review_row(&conn, word, at);
    }
    let history = accumulate(&conn, &eastern, first, last).unwrap();
    assert_eq!(history.first_days["spring"], first);
    assert_eq!(history.first_days["next"], last);
    let due = due_buckets(&conn, &eastern, first).unwrap();
    assert_eq!(due.iter().map(|row| row.count).collect::<Vec<_>>(), [1, 0, 1, 0]);

    // Without a legacy offset, the calendar and latest-miss dates agree.
    let facets = load_vocab_dictation_mistake_facets(&conn, None).unwrap();
    let days = stats_at(&conn, 6, None, now()).unwrap().daily;
    for miss in facets.dates {
        let day = days.iter().find(|day| day.date == miss.date).unwrap();
        assert_eq!(day.answers, miss.count);
    }
    for at in ["2026-03-08T04:30:00Z", "2026-03-09T04:30:00Z"] {
        let day = crate::local_day::local_day_of(&at.parse::<DateTime<Utc>>().unwrap());
        assert!(days.iter().any(|row| row.date == day && row.answers > 0));
    }
}

#[test]
fn minutes_cap_gaps_and_give_the_first_answer_an_allowance() {
    let conn = db();
    word(&conn, "a");
    // 8 s + 30 s + (200 s capped to 60 s) = 98 s, about 2 minutes.
    log(&conn, "a", "s1", "2026-03-10T01:00:00.000Z", true, "dictation");
    log(&conn, "a", "s1", "2026-03-10T01:00:30.000Z", true, "dictation");
    log(&conn, "a", "s1", "2026-03-10T01:03:50.000Z", true, "dictation");
    assert_eq!(stats(&conn, 1).today.minutes, 2);
    assert_eq!(stats(&conn, 1).totals.minutes, 2);
    // A second session restarts at the first-answer allowance, not a gap.
    log(&conn, "a", "s2", "2026-03-10T05:00:00.000Z", true, "dictation");
    assert_eq!(stats(&conn, 1).today.minutes, 2);
    for minute in 0..10 {
        log(&conn, "a", "s3", &format!("2026-03-10T06:{minute:02}:00.000Z"), true, "dictation");
    }
    // 98 s + 8 s + 8 s + 9 * 60 s = 654 s.
    assert_eq!(stats(&conn, 1).today.minutes, 11);
}

#[test]
fn the_first_visible_day_keeps_the_previous_answer_and_earlier_learning() {
    let conn = db();
    word(&conn, "a");
    word(&conn, "b");
    // The first S1 answer is 40 seconds before the first answer in the window.
    log(&conn, "a", "s1", "2026-03-09T15:59:40Z", true, "recall");
    log(&conn, "a", "s1", "2026-03-09T16:00:00invalid", true, "recall");
    log(&conn, "a", "s1", "2026-03-09T16:00:20Z", true, "dictation");
    // This older day appears later in session order.
    log(&conn, "a", "s2", "2026-03-01T08:00:00Z", true, "recall");
    log(&conn, "b", "s2", "2026-03-01T08:01:00Z", true, "dictation");
    let result = stats(&conn, 1);
    assert_eq!(result.today.answers, 1);
    assert_eq!(result.today.learned, 0);
    assert_eq!(result.today.reviewed, 1);
    assert_eq!(result.today.minutes, 1);
    assert_eq!(result.totals.learned, 2);
    assert_eq!(result.totals.minutes, 2);
    assert_eq!(result.by_mode.len(), 1);
    assert_eq!(result.by_mode[0].practice_mode, "dictation");
    assert_eq!(result.by_mode[0].answers, 1);
}

#[test]
fn open_mistake_count_matches_the_list_across_lists_and_equal_timestamps() {
    let conn = db();
    for id in ["cleared", "dismissed", "known", "skipped"] {
        word(&conn, id);
        log(&conn, id, "s1", "2026-03-10T01:00:00Z", false, "dictation");
    }
    const SAME_TIME: &str = "2026-03-10T01:00:10Z";
    log(&conn, "cleared", "s1", SAME_TIME, true, "dictation");
    log(&conn, "cleared", "s2", SAME_TIME, true, "recall");
    log(&conn, "skipped", "s1", SAME_TIME, true, "dictation");
    log(&conn, "skipped", "s2", SAME_TIME, true, "dictation");
    conn.execute(
        "UPDATE vocabulary_answer_log SET list_id = 'unit-2' WHERE session_id = 's2'",
        [],
    ).unwrap();
    conn.execute(
        "UPDATE vocabulary_answer_log SET skipped = 1, spelling_misses = 0, grade = 0
          WHERE item_id = 'skipped' AND session_id = 's2'",
        [],
    ).unwrap();
    conn.execute(
        "INSERT INTO vocabulary_dictation_dismissals (item_id, dismissed_at)
         VALUES ('dismissed', '2026-03-10T01:00:00Z')",
        [],
    ).unwrap();
    set_vocab_dictation_known(&conn, &["known".to_owned()], true).unwrap();
    let mistakes = list_vocab_dictation_mistakes(&conn).unwrap();
    assert_eq!(mistakes.len(), 1);
    assert_eq!(mistakes[0].item_id, "skipped");
    assert_eq!(mistakes[0].list_id.as_deref(), Some("unit-2"));
    assert_eq!(stats(&conn, 1).totals.open_mistakes as usize, mistakes.len());
}

#[test]
fn due_buckets_fold_overdue_into_today_and_skip_new_words() {
    let conn = db();
    for id in ["a", "b", "c", "d", "e", "f"] {
        word(&conn, id);
    }
    review_row(&conn, "a", "2026-03-01T00:00:00Z");
    review_row(&conn, "b", "2026-03-10T14:00:00Z");
    // Local 03-11 01:00.
    review_row(&conn, "c", "2026-03-10T17:00:00Z");
    review_row(&conn, "d", "2026-03-13T02:00:00Z");
    review_row(&conn, "e", "2026-03-20T00:00:00Z");
    let due: Vec<(String, u32)> = stats(&conn, 1).due.into_iter().map(|due| (due.date, due.count)).collect();
    let expected = [("2026-03-10", 2), ("2026-03-11", 1), ("2026-03-12", 0), ("2026-03-13", 1)];
    let expected: Vec<(String, u32)> = expected.iter().map(|(date, count)| (date.to_string(), *count)).collect();
    assert_eq!(due, expected);
}

#[test]
fn empty_windows_are_zero_filled_and_arguments_are_validated() {
    let conn = db();
    word(&conn, "a");
    log(&conn, "a", "s1", "2026-03-10T01:00:00.000Z", true, "dictation");
    let result = stats(&conn, 5);
    let dates: Vec<&str> = result.daily.iter().map(|day| day.date.as_str()).collect();
    assert_eq!(dates, ["2026-03-06", "2026-03-07", "2026-03-08", "2026-03-09", "2026-03-10"]);
    assert!(result.daily[..4].iter().all(|day| day.answers == 0 && day.minutes == 0 && day.learned == 0));
    assert_eq!(result.daily[4].learned, 1);
    for (days, offset) in [(0, 0), (31, 0), (7, 15 * 60), (7, -15 * 60), (7, i32::MIN)] {
        assert!(stats_at(&conn, days, offset, now()).is_err());
    }
}

#[test]
fn mistake_facets_count_the_open_mistakes() {
    let conn = db();
    word(&conn, "a");
    word(&conn, "b");
    log(&conn, "a", "s1", "2026-03-09T17:00:00.000Z", false, "word_choice");
    log(&conn, "b", "s1", "2026-03-10T01:00:00.000Z", false, "dictation");
    log(&conn, "b", "s2", "2026-03-10T02:00:00.000Z", false, "dictation");
    conn.execute("UPDATE vocabulary_answer_log SET list_id = 'unit-1' WHERE item_id = 'a'", []).unwrap();
    let facets = load_vocab_dictation_mistake_facets(&conn, OFFSET).unwrap();
    let dates: Vec<(&str, u32)> = facets.dates.iter().map(|f| (f.date.as_str(), f.count)).collect();
    assert_eq!(dates, [("2026-03-10", 2)]);
    let wrong: Vec<(u32, u32)> = facets.wrong_counts.iter().map(|f| (f.wrong_count, f.count)).collect();
    assert_eq!(wrong, [(1, 1), (2, 1)]);
    let modes: Vec<(&str, u32)> = facets.modes.iter().map(|f| (f.practice_mode.as_str(), f.count)).collect();
    assert_eq!(modes, [("dictation", 1), ("word_choice", 1)]);
    assert_eq!(facets.lists.len(), 2);
    assert!(facets.lists.iter().any(|f| f.list_id.as_deref() == Some("unit-1") && f.count == 1));
    assert!(facets.lists.iter().any(|f| f.list_id.is_none() && f.count == 1));
}
