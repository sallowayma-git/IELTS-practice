//! A compact, read-only picture of how the learner is doing, for the
//! companion's profile tool. Facts only: counts, dates and recent results.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use ielts_domain::Activity;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::modes::suite::frequency_tier;
use crate::reading::assets::list_assets;
use crate::{practice_library, soul, DbResult};

/// Finished practice; word memorising is not an exam-style attempt.
const DONE: &str = "status='completed' AND mode<>'memorize'";
// Regrading updates completed_at. Practice happened when the learner submitted.
const WHEN: &str = "COALESCE(submitted_at,completed_at,started_at)";
const TIERS: [&str; 4] = ["high", "medium", "low", "unknown"];
const SCORES: usize = 5;

pub fn learner_overview(conn: &Connection, today: NaiveDate) -> DbResult<Value> {
    let mut practice = Map::new();
    for key in ["reading", "listening", "writing"] {
        practice.insert(key.into(), activity_summary(conn, key, today)?);
    }
    Ok(json!({
        "today": today.to_string(),
        "daysLeft": days_left(conn, today)?,
        "coverage": "Local attempts and bank progress only. Online suites and linked provider progress may be missing.",
        "practice": practice,
        "library": {
            "reading": library(conn, Activity::Reading)?,
            "listening": library(conn, Activity::Listening)?,
        },
    }))
}

fn days_left(conn: &Connection, today: NaiveDate) -> DbResult<Option<i64>> {
    let date = soul::soul_exam_date(conn, "local")?;
    Ok(date.filter(|date| *date >= today).map(|date| (date - today).num_days()))
}

fn activity_summary(conn: &Connection, activity: &str, today: NaiveDate) -> DbResult<Value> {
    let mut summary = conn.query_row(
        &format!(
            "SELECT COUNT(*),
                    COUNT(CASE WHEN date({WHEN},'localtime') BETWEEN date(?2,'-13 days') AND ?2 THEN 1 END),
                    MAX(date({WHEN},'localtime'))
             FROM attempts WHERE activity=?1 AND {DONE}"
        ),
        [activity, &today.to_string()],
        |row| {
            Ok(json!({
                "completed": row.get::<_, i64>(0)?,
                "last14Days": row.get::<_, i64>(1)?,
                "lastDate": row.get::<_, Option<String>>(2)?,
            }))
        },
    )?;
    if activity == "writing" {
        summary["recentScores"] = recent_scores(conn)?;
    } else {
        summary["recentAccuracy"] = recent_accuracy(conn, activity)?;
    }
    Ok(summary)
}

/// Correct answers over the last ten finished papers.
fn recent_accuracy(conn: &Connection, activity: &str) -> DbResult<Value> {
    let (correct, total, attempts): (f64, i64, i64) = conn.query_row(
        &format!(
            "SELECT COALESCE(SUM(correct_count),0), COALESCE(SUM(question_count),0), COUNT(*) FROM (
                SELECT correct_count, question_count FROM attempts
                WHERE activity=?1 AND {DONE} AND question_count>0 AND correct_count IS NOT NULL
                ORDER BY julianday({WHEN}) DESC, id DESC LIMIT 10)"
        ),
        [activity],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    Ok(json!({"attempts": attempts, "correct": (correct * 10.0).round() / 10.0, "total": total}))
}

/// The newest real scores; the offline word-count estimate says nothing about writing.
fn recent_scores(conn: &Connection) -> DbResult<Value> {
    let estimate = crate::history::writing_estimate_sql();
    let mut stmt = conn.prepare(&format!(
        "SELECT h.score_value, h.score_scale, h.task_type, date({WHEN},'localtime')
         FROM attempts h
         WHERE h.activity='writing' AND {DONE} AND h.score_value IS NOT NULL AND ({estimate})=0
         ORDER BY julianday({WHEN}) DESC, h.id DESC LIMIT {SCORES}"
    ))?;
    let rows = stmt.query_map([], |row| {
        Ok(json!({
            "score": row.get::<_, f64>(0)?,
            "scale": row.get::<_, Option<String>>(1)?,
            "task": row.get::<_, Option<String>>(2)?,
            "date": row.get::<_, Option<String>>(3)?,
        }))
    })?;
    Ok(Value::Array(rows.collect::<rusqlite::Result<_>>()?))
}

/// Papers already done, as the library page counts them: handed in, or ticked
/// off by the learner. Same query as the page's progress, without a provider
/// account: online twins of bank papers are matched on the page by a network
/// listing, so they cannot be seen from here.
fn done_assets(conn: &Connection, activity: Activity) -> DbResult<HashSet<String>> {
    Ok(practice_library::get_progress(conn, activity, None, None)?
        .into_iter()
        .filter(|item| item.attempt_count > 0 || item.flags.is_manually_done)
        .map(|item| item.asset_id)
        .collect())
}

/// Online providers' papers (the library page hides them from its bank by the
/// same id prefixes) are the learner's own accounts, not the question bank.
fn is_bank_paper(id: &str) -> bool {
    !id.starts_with("jiufen") && !id.starts_with("idictation")
}

/// Distinct papers done and available, per frequency tier.
fn library(conn: &Connection, activity: Activity) -> DbResult<Value> {
    let done = done_assets(conn, activity)?;
    let mut counts: HashMap<&str, (u32, u32)> = HashMap::new();
    for asset in list_assets(conn, Some(activity))?.iter().filter(|a| is_bank_paper(&a.id)) {
        let tier = frequency_tier(asset.frequency.as_deref(), asset.difficulty.as_deref(), &asset.title, &asset.id);
        let (finished, total) = counts.entry(tier).or_default();
        *total += 1;
        *finished += u32::from(done.contains(&asset.id));
    }
    let mut tiers = Map::new();
    for tier in TIERS {
        let (finished, total) = counts.get(tier).copied().unwrap_or_default();
        tiers.insert(tier.into(), json!({"done": finished, "total": total}));
    }
    Ok(Value::Object(tiers))
}
