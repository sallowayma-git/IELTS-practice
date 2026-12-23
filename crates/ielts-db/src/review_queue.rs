//! The review queue of finished reading and listening passages. Nothing is
//! stored but what the learner pressed (`practice_review_ratings`): every call
//! replays the attempts, so a redo anywhere counts at once and a deleted
//! attempt rolls the schedule back by itself.
//!
//! A passage has one verdict per local day: the learner's rating, else the
//! first attempt of that day. Verdicts replay through `review_schedule`.

use std::collections::BTreeMap;

use chrono::{DateTime, Local, TimeZone, Utc};
use ielts_domain::srs::Grade;
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::local_day::day_of_in;
use crate::review_schedule::{advance_in, parse_instant, ReviewState};
use crate::safety::with_delete_gate;
use crate::sqlite::{DbError, DbResult};

/// Passages the page recommends each day.
const DAILY_GOAL: u32 = 2;
/// Two reviews of a passage are at least this far apart, or the answers get memorised.
const MIN_DAYS: u32 = 3;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewQueue {
    pub today: String,
    pub daily_goal: u32,
    pub items: Vec<ReviewEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewEntry {
    pub asset_id: String,
    pub activity: String,
    pub title: String,
    pub category: Option<String>,
    pub review: ReviewState,
    /// Today has a verdict and it is not the first one of this passage.
    pub reviewed_today: bool,
    pub rated_today: Option<Grade>,
    pub attempt_count: u32,
    pub last: LastAttempt,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastAttempt {
    pub attempt_id: String,
    pub suite_id: Option<String>,
    pub submitted_at: String,
    pub correct_count: f64,
    pub question_count: i64,
}

/// What one local day says about a passage.
#[derive(Default)]
struct Day {
    /// First attempt of the day: when, and the share answered correctly.
    first: Option<(DateTime<Utc>, f64)>,
    rating: Option<(Grade, DateTime<Utc>)>,
}

impl Day {
    /// A rating without an attempt only looked at the passage, so it cannot say "very familiar".
    fn verdict(&self) -> Option<(Grade, DateTime<Utc>)> {
        match (self.rating, self.first) {
            (Some(rated), Some(_)) => Some(rated),
            (Some((grade, at)), None) => Some((grade.min(Grade::Good), at)),
            (None, Some((at, share))) => Some((grade_of(share), at)),
            (None, None) => None,
        }
    }

    /// A clean first try needs no review, unless the learner asked for one.
    fn is_clean(&self) -> bool {
        self.rating.is_none() && self.first.is_some_and(|(_, share)| share >= 1.0)
    }
}

#[derive(Default)]
struct Passage {
    activity: String,
    title: String,
    category: Option<String>,
    days: BTreeMap<String, Day>,
    attempt_count: u32,
    last: Option<(DateTime<Utc>, LastAttempt)>,
}

fn grade_of(share: f64) -> Grade {
    match share {
        s if s < 0.6 => Grade::Forgot,
        s if s < 0.75 => Grade::Vague,
        s if s < 0.9 => Grade::Good,
        _ => Grade::Easy,
    }
}

pub fn review_queue(conn: &Connection, now: &DateTime<Utc>) -> DbResult<ReviewQueue> {
    review_queue_in(conn, now, &Local)
}

/// Rate a passage today, or take today's rating back with `None`.
pub fn rate_review(conn: &Connection, asset_id: &str, grade: Option<Grade>, now: &DateTime<Utc>) -> DbResult<ReviewQueue> {
    rate_review_in(conn, asset_id, grade, now, &Local)
}

fn rate_review_in<Tz: TimeZone>(
    conn: &Connection,
    asset_id: &str,
    grade: Option<Grade>,
    now: &DateTime<Utc>,
    tz: &Tz,
) -> DbResult<ReviewQueue> {
    let tx = conn.unchecked_transaction()?;
    if !review_queue_in(&tx, now, tz)?.items.iter().any(|entry| entry.asset_id == asset_id) {
        return Err(DbError::Validation("这篇不在复盘队列里".into()));
    }
    let day = day_of_in(now, tz);
    match grade {
        Some(grade) => {
            tx.execute(
                "INSERT INTO practice_review_ratings (asset_id, rated_day, grade, rated_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(asset_id, rated_day) DO UPDATE SET grade = excluded.grade, rated_at = excluded.rated_at",
                params![asset_id, day, u8::from(grade), now.to_rfc3339()],
            )?;
        }
        None => with_delete_gate(&tx, || {
            tx.execute("DELETE FROM practice_review_ratings WHERE asset_id = ?1 AND rated_day = ?2", params![asset_id, day])?;
            Ok(())
        })?,
    }
    let updated = review_queue_in(&tx, now, tz)?;
    tx.commit()?;
    Ok(updated)
}

fn review_queue_in<Tz: TimeZone>(conn: &Connection, now: &DateTime<Utc>, tz: &Tz) -> DbResult<ReviewQueue> {
    let today = day_of_in(now, tz);
    let mut keyed = Vec::new();
    for (asset_id, passage) in passages(conn, tz)? {
        if let Some(entry) = entry(asset_id, passage, &today, tz)? {
            keyed.push((day_of_in(&parse_instant(&entry.review.due_at)?, tz), entry));
        }
    }
    let wrong = |entry: &ReviewEntry| entry.last.question_count as f64 - entry.last.correct_count;
    keyed.sort_by(|a, b| {
        (a.0.cmp(&b.0))
            .then_with(|| wrong(&b.1).total_cmp(&wrong(&a.1)))
            .then_with(|| a.1.asset_id.cmp(&b.1.asset_id))
    });
    Ok(ReviewQueue { today, daily_goal: DAILY_GOAL, items: keyed.into_iter().map(|(_, entry)| entry).collect() })
}

fn entry<Tz: TimeZone>(asset_id: String, passage: Passage, today: &str, tz: &Tz) -> DbResult<Option<ReviewEntry>> {
    let Some((_, last)) = passage.last else { return Ok(None) };
    let verdicts: Vec<_> = (passage.days.iter())
        .skip_while(|(_, day)| day.is_clean())
        .filter_map(|(day, state)| Some((day.as_str(), state.verdict()?)))
        .collect();
    let mut review = None;
    for (_, (grade, at)) in &verdicts {
        review = advance_in(review.as_ref(), *grade, *at, MIN_DAYS, tz)?.or(review);
    }
    let Some(review) = review else { return Ok(None) };
    Ok(Some(ReviewEntry {
        asset_id,
        activity: passage.activity,
        title: passage.title,
        category: passage.category,
        review,
        reviewed_today: verdicts.iter().skip(1).any(|(day, _)| *day == today),
        rated_today: passage.days.get(today).and_then(|day| day.rating).map(|(grade, _)| grade),
        attempt_count: passage.attempt_count,
        last,
    }))
}

/// Finished, scored practice of passages whose original still exists (an
/// archived stub has no `content_ref`), plus the learner's ratings.
fn passages<Tz: TimeZone>(conn: &Connection, tz: &Tz) -> DbResult<BTreeMap<String, Passage>> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.asset_id, a.suite_id, p.activity, p.title, p.category,
                ielts_attempt_time(COALESCE(a.submitted_at, a.started_at)), a.correct_count, a.question_count
         FROM attempts a JOIN practice_assets p ON p.id = a.asset_id
         WHERE a.activity IN ('reading', 'listening') AND lower(a.status) = 'completed' AND a.mode != 'memorize'
           AND a.correct_count IS NOT NULL AND a.question_count > 0 AND p.content_ref IS NOT NULL
         ORDER BY a.id",
    )?;
    let mut rows = stmt.query([])?;
    let mut found: BTreeMap<String, Passage> = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let submitted_at: String = row.get(6)?;
        let Ok(at) = parse_instant(&submitted_at) else { continue };
        let (correct, total): (f64, i64) = (row.get(7)?, row.get(8)?);
        let fresh = Passage { activity: row.get(3)?, title: row.get(4)?, category: row.get(5)?, ..Passage::default() };
        let passage = found.entry(row.get(1)?).or_insert(fresh);
        let day = passage.days.entry(day_of_in(&at, tz)).or_default();
        if day.first.is_none_or(|(known, _)| at < known) {
            day.first = Some((at, correct / total as f64));
        }
        passage.attempt_count += 1;
        if passage.last.as_ref().is_none_or(|(known, _)| at >= *known) {
            let attempt = LastAttempt { attempt_id: row.get(0)?, suite_id: row.get(2)?, submitted_at, correct_count: correct, question_count: total };
            passage.last = Some((at, attempt));
        }
    }
    let mut stmt = conn.prepare("SELECT asset_id, rated_day, grade, rated_at FROM practice_review_ratings")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let Some(passage) = found.get_mut(&row.get::<_, String>(0)?) else { continue };
        let grade = Grade::try_from(row.get::<_, u8>(2)?).map_err(DbError::Validation)?;
        let Ok(at) = parse_instant(&row.get::<_, String>(3)?) else { continue };
        // A later attempt must not resurrect ratings whose original practice was deleted.
        let first_attempt = passage.days.first_key_value().and_then(|(_, day)| day.first);
        if first_attempt.is_some_and(|(first, _)| first <= at) {
            passage.days.entry(row.get(1)?).or_default().rating = Some((grade, at));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(value: &str) -> DateTime<Utc> {
        value.parse().unwrap()
    }

    fn fresh() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        for (id, activity, content_ref) in [("a", "reading", Some("a.json")), ("b", "reading", Some("b.json")), ("l", "listening", Some("l.json")), ("stub", "reading", None)] {
            conn.execute(
                "INSERT INTO practice_assets (id, activity, source_kind, title, content_ref, schema_version, fingerprint, created_at, updated_at)
                 VALUES (?1, ?2, 'builtin', ?1, ?3, 1, 'fp', 'now', 'now')",
                params![id, activity, content_ref],
            )
            .unwrap();
        }
        conn
    }

    /// A finished practice of `asset` at `time`, `correct` of `total` right.
    fn attempt(conn: &Connection, id: &str, asset: &str, time: &str, correct: u32, total: u32) {
        conn.execute(
            "INSERT INTO attempts (id, activity, asset_id, mode, suite_id, status, started_at, submitted_at, correct_count, question_count, schema_version, created_at, updated_at)
             VALUES (?1, (SELECT activity FROM practice_assets WHERE id = ?2), ?2, 'practice', 's1', 'completed', ?3, ?3, ?4, ?5, 1, ?3, ?3)",
            params![id, asset, time, correct, total],
        )
        .unwrap();
    }

    fn queue(conn: &Connection, now: &str) -> ReviewQueue {
        review_queue_in(conn, &at(now), &Utc).unwrap()
    }

    fn rate(conn: &Connection, asset: &str, grade: Option<Grade>, now: &str) -> ReviewQueue {
        rate_review_in(conn, asset, grade, &at(now), &Utc).unwrap()
    }

    fn ids(queue: &ReviewQueue) -> Vec<&str> {
        queue.items.iter().map(|entry| entry.asset_id.as_str()).collect()
    }

    #[test]
    fn accuracy_becomes_a_grade_at_the_published_edges() {
        let grades: Vec<Grade> = [0.0, 0.59, 0.6, 0.74, 0.75, 0.89, 0.9, 1.0].map(grade_of).into();
        use Grade::*;
        assert_eq!(grades, [Forgot, Forgot, Vague, Vague, Good, Good, Easy, Easy]);
        assert_eq!(grade_of(9.0 / 10.0), Easy);
        assert_eq!(grade_of(3.0 / 4.0), Good);
    }

    #[test]
    fn the_first_attempt_of_a_day_decides_and_a_later_day_moves_the_schedule() {
        let conn = fresh();
        attempt(&conn, "t1", "a", "2026-12-01T10:00:00Z", 3, 10);
        let before = queue(&conn, "2026-12-01T20:00:00Z");
        assert_eq!(before.items[0].review.last_grade, Grade::Forgot);
        assert!(!before.items[0].reviewed_today, "the first attempt is not a review");

        attempt(&conn, "t2", "a", "2026-12-01T12:00:00Z", 10, 10);
        let same_day = queue(&conn, "2026-12-01T20:00:00Z");
        assert_eq!(same_day.items[0].review, before.items[0].review);
        assert_eq!(same_day.items[0].attempt_count, 2);
        assert_eq!(same_day.items[0].last.attempt_id, "t2");

        attempt(&conn, "t3", "a", "2026-12-05T10:00:00Z", 9, 10);
        let redone = queue(&conn, "2026-12-05T20:00:00Z");
        let review = &redone.items[0].review;
        assert_eq!((review.last_grade, review.last_reviewed_at.as_str()), (Grade::Easy, "2026-12-05T10:00:00+00:00"));
        assert!(review.stability > before.items[0].review.stability);
        assert!(redone.items[0].reviewed_today);
    }

    #[test]
    fn deleting_an_attempt_rewinds_the_schedule() {
        let conn = fresh();
        attempt(&conn, "t1", "a", "2026-12-01T10:00:00Z", 3, 10);
        let before = queue(&conn, "2026-12-10T10:00:00Z");
        attempt(&conn, "t2", "a", "2026-12-05T10:00:00Z", 9, 10);
        assert_ne!(queue(&conn, "2026-12-10T10:00:00Z"), before);
        with_delete_gate(&conn, || {
            conn.execute("DELETE FROM attempts WHERE id = 't2'", [])?;
            Ok(())
        })
        .unwrap();
        assert_eq!(queue(&conn, "2026-12-10T10:00:00Z"), before);
    }

    #[test]
    fn a_new_attempt_does_not_revive_a_deleted_practice_history() {
        let conn = fresh();
        attempt(&conn, "t1", "a", "2026-12-01T10:00:00Z", 3, 10);
        rate(&conn, "a", Some(Grade::Vague), "2026-12-02T10:00:00Z");
        with_delete_gate(&conn, || {
            conn.execute("DELETE FROM attempts WHERE id = 't1'", [])?;
            Ok(())
        }).unwrap();
        attempt(&conn, "t2", "a", "2026-12-03T10:00:00Z", 10, 10);
        assert!(queue(&conn, "2026-12-03T12:00:00Z").items.is_empty());
    }

    #[test]
    fn a_rating_beats_the_score_and_taking_it_back_restores_everything() {
        let conn = fresh();
        attempt(&conn, "t1", "a", "2026-12-01T10:00:00Z", 3, 10);
        let before = queue(&conn, "2026-12-01T20:00:00Z");

        let rated = rate(&conn, "a", Some(Grade::Easy), "2026-12-01T20:00:00Z");
        let entry = &rated.items[0];
        assert_eq!((entry.rated_today, entry.review.last_grade), (Some(Grade::Easy), Grade::Easy));
        let replaced = rate(&conn, "a", Some(Grade::Vague), "2026-12-01T21:00:00Z");
        assert_eq!(replaced.items[0].review.last_grade, Grade::Vague, "the last rating of a day wins");

        assert_eq!(rate(&conn, "a", None, "2026-12-01T22:00:00Z"), before);
        let rows: i64 = conn.query_row("SELECT COUNT(*) FROM practice_review_ratings", [], |row| row.get(0)).unwrap();
        assert_eq!(rows, 0);
    }

    #[test]
    fn looking_without_practising_is_at_most_good() {
        let conn = fresh();
        attempt(&conn, "t1", "a", "2026-12-01T10:00:00Z", 3, 10);
        let rated = rate(&conn, "a", Some(Grade::Easy), "2026-12-05T10:00:00Z");
        assert_eq!(rated.items[0].review.last_grade, Grade::Good);
        assert_eq!(rated.items[0].rated_today, Some(Grade::Easy), "the button still shows what was pressed");
    }

    #[test]
    fn a_clean_first_try_stays_out_until_a_later_slip() {
        let conn = fresh();
        attempt(&conn, "t1", "a", "2026-12-01T10:00:00Z", 10, 10);
        assert!(queue(&conn, "2026-12-02T10:00:00Z").items.is_empty());
        assert!(rate_review_in(&conn, "a", Some(Grade::Good), &at("2026-12-02T10:00:00Z"), &Utc).is_err());

        attempt(&conn, "t2", "a", "2026-12-06T10:00:00Z", 5, 10);
        let late = queue(&conn, "2026-12-06T10:00:00Z");
        assert_eq!(late.items[0].review.last_reviewed_at, "2026-12-06T10:00:00+00:00");
        assert!(!late.items[0].reviewed_today, "the slip is the first verdict of this passage");
    }

    #[test]
    fn only_finished_scored_practice_of_an_existing_passage_counts() {
        let conn = fresh();
        attempt(&conn, "gone", "stub", "2026-12-01T10:00:00Z", 3, 10);
        attempt(&conn, "memo", "a", "2026-12-01T10:00:00Z", 3, 10);
        attempt(&conn, "open", "b", "2026-12-01T10:00:00Z", 3, 10);
        attempt(&conn, "blank", "l", "2026-12-01T10:00:00Z", 3, 10);
        conn.execute_batch(
            "UPDATE attempts SET mode = 'memorize' WHERE id = 'memo';
             UPDATE attempts SET status = 'active' WHERE id = 'open';
             UPDATE attempts SET correct_count = NULL WHERE id = 'blank';
             UPDATE attempts SET submitted_at = 'yesterday' WHERE id = 'open';",
        )
        .unwrap();
        assert!(queue(&conn, "2026-12-02T10:00:00Z").items.is_empty());
        let err = rate_review_in(&conn, "stub", Some(Grade::Good), &at("2026-12-02T10:00:00Z"), &Utc).unwrap_err();
        assert!(err.to_string().contains("这篇不在复盘队列里"));
    }

    #[test]
    fn the_earliest_due_comes_first_then_the_most_mistakes() {
        let conn = fresh();
        attempt(&conn, "t1", "a", "2026-12-01T10:00:00Z", 5, 10);
        attempt(&conn, "t2", "b", "2026-12-01T10:00:00Z", 3, 10);
        attempt(&conn, "t3", "l", "2026-12-02T10:00:00Z", 3, 10);
        let queue = queue(&conn, "2026-12-02T10:00:00Z");
        assert_eq!(ids(&queue), ["b", "a", "l"]);
        assert_eq!(queue.items[2].activity, "listening");
        assert_eq!(queue.items[0].last.suite_id.as_deref(), Some("s1"));
        assert_eq!((queue.today.as_str(), queue.daily_goal), ("2026-12-02", 2));
    }
}
