//! Dictation practice statistics: daily activity, time estimate, due reviews.
//!
//! Days are local days; the caller passes its UTC offset. Everything is derived
//! from one scan of the dictation rows of `vocabulary_answer_log`.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Duration, FixedOffset, NaiveDate, Utc};
use ielts_domain::dto::{
    VocabDictationDateFacet, VocabDictationDay, VocabDictationDue, VocabDictationListFacet,
    VocabDictationMistakeFacets, VocabDictationModeFacet, VocabDictationModeStat,
    VocabDictationStats, VocabDictationTotals, VocabDictationWrongCountFacet,
};
use rusqlite::Connection;

use super::list_vocab_dictation_mistakes;
use crate::sqlite::{DbError, DbResult};

const MAX_DAYS: u32 = 30;
const MAX_OFFSET_MINUTES: i32 = 14 * 60;
const FIRST_ANSWER_SECS: i64 = 8;
const MAX_GAP_SECS: i64 = 60;
const DUE_DAYS_AHEAD: i64 = 3;

struct Answer {
    item_id: String,
    session_id: String,
    at: DateTime<Utc>,
    correct: bool,
    mode: String,
}

#[derive(Default)]
struct DayAcc {
    items: HashSet<String>,
    answers: u32,
    correct: u32,
    secs: i64,
}

fn invalid(what: &str) -> DbError {
    DbError::Validation(format!("invalid dictation stats request: {what}"))
}

fn load_answers(conn: &Connection) -> DbResult<Vec<Answer>> {
    let mut query = conn.prepare(
        "SELECT item_id, COALESCE(session_id, ''), answered_at, grade = 3, COALESCE(practice_mode, 'dictation')
           FROM vocabulary_answer_log WHERE answer_mode = 'dictation'
          ORDER BY session_id, answered_at, rowid",
    )?;
    let rows = query.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get::<_, String>(2)?, row.get(3)?, row.get(4)?))
    })?;
    let mut answers = Vec::new();
    for row in rows {
        let (item_id, session_id, at, correct, mode) = row?;
        let Ok(at) = DateTime::parse_from_rfc3339(&at) else { continue };
        answers.push(Answer { item_id, session_id, at: at.with_timezone(&Utc), correct, mode });
    }
    Ok(answers)
}

fn day_of(at: DateTime<Utc>, zone: FixedOffset) -> NaiveDate {
    at.with_timezone(&zone).date_naive()
}

fn first_days(answers: &[Answer], zone: FixedOffset) -> HashMap<&str, NaiveDate> {
    let mut first: HashMap<&str, NaiveDate> = HashMap::new();
    for answer in answers {
        let day = day_of(answer.at, zone);
        let entry = first.entry(&answer.item_id).or_insert(day);
        *entry = (*entry).min(day);
    }
    first
}

/// Seconds a session spent on `answer`: its gap to the previous answer of the
/// same session, capped; the first answer of a session gets a fixed allowance.
fn effort_secs(previous: Option<&Answer>, answer: &Answer) -> i64 {
    match previous.filter(|prev| prev.session_id == answer.session_id) {
        Some(prev) => (answer.at - prev.at).num_seconds().clamp(0, MAX_GAP_SECS),
        None => FIRST_ANSWER_SECS,
    }
}

fn accumulate(answers: &[Answer], zone: FixedOffset) -> BTreeMap<NaiveDate, DayAcc> {
    let mut days: BTreeMap<NaiveDate, DayAcc> = BTreeMap::new();
    for (index, answer) in answers.iter().enumerate() {
        let previous = index.checked_sub(1).map(|prev| &answers[prev]);
        let day = days.entry(day_of(answer.at, zone)).or_default();
        day.items.insert(answer.item_id.clone());
        day.answers += 1;
        day.correct += u32::from(answer.correct);
        day.secs += effort_secs(previous, answer);
    }
    days
}

fn minutes(secs: i64) -> u32 {
    ((secs + 30) / 60) as u32
}

fn day_stats(
    date: NaiveDate,
    acc: Option<&DayAcc>,
    first: &HashMap<&str, NaiveDate>,
) -> VocabDictationDay {
    let mut day = VocabDictationDay { date: date.to_string(), ..Default::default() };
    let Some(acc) = acc else { return day };
    let learned = acc.items.iter().filter(|id| first.get(id.as_str()) == Some(&date)).count();
    day.learned = learned as u32;
    day.reviewed = (acc.items.len() - learned) as u32;
    day.answers = acc.answers;
    day.correct = acc.correct;
    day.minutes = minutes(acc.secs);
    day
}

fn by_mode(answers: &[Answer], zone: FixedOffset, window_start: NaiveDate) -> Vec<VocabDictationModeStat> {
    let mut modes: BTreeMap<&str, (u32, u32)> = BTreeMap::new();
    for answer in answers.iter().filter(|answer| day_of(answer.at, zone) >= window_start) {
        let entry = modes.entry(&answer.mode).or_default();
        entry.0 += 1;
        entry.1 += u32::from(answer.correct);
    }
    modes
        .into_iter()
        .map(|(mode, (answers, correct))| VocabDictationModeStat {
            practice_mode: mode.to_owned(),
            answers,
            correct,
        })
        .collect()
}

/// Due counts for today (including overdue) and the next days, global scope.
fn due_buckets(conn: &Connection, zone: FixedOffset, today: NaiveDate) -> DbResult<Vec<VocabDictationDue>> {
    let mut query = conn.prepare(
        "SELECT due_at FROM vocabulary_review_state WHERE list_id = '' AND due_at IS NOT NULL",
    )?;
    let mut counts = [0_u32; DUE_DAYS_AHEAD as usize + 1];
    for due in query.query_map([], |row| row.get::<_, String>(0))? {
        let Ok(due) = DateTime::parse_from_rfc3339(&due?) else { continue };
        let ahead = (day_of(due.with_timezone(&Utc), zone) - today).num_days().max(0);
        if let Some(count) = counts.get_mut(ahead as usize) {
            *count += 1;
        }
    }
    Ok(counts
        .iter()
        .enumerate()
        .map(|(ahead, &count)| VocabDictationDue {
            date: (today + Duration::days(ahead as i64)).to_string(),
            count,
        })
        .collect())
}

fn count(conn: &Connection, sql: &str) -> DbResult<u32> {
    Ok(conn.query_row(sql, [], |row| row.get(0))?)
}

fn zone_of(utc_offset_minutes: i32) -> DbResult<FixedOffset> {
    (utc_offset_minutes.abs() <= MAX_OFFSET_MINUTES)
        .then(|| FixedOffset::east_opt(utc_offset_minutes * 60))
        .flatten()
        .ok_or_else(|| invalid("UTC offset"))
}

fn tally<K: Ord>(keys: impl Iterator<Item = K>) -> BTreeMap<K, u32> {
    let mut counts = BTreeMap::new();
    for key in keys {
        *counts.entry(key).or_insert(0) += 1;
    }
    counts
}

/// Filter counts over the open mistakes: last-miss day, miss count, mode, list.
pub fn load_vocab_dictation_mistake_facets(
    conn: &Connection,
    utc_offset_minutes: i32,
) -> DbResult<VocabDictationMistakeFacets> {
    let zone = zone_of(utc_offset_minutes)?;
    let mistakes = list_vocab_dictation_mistakes(conn)?;
    let dates = tally(mistakes.iter().filter_map(|miss| {
        let at = DateTime::parse_from_rfc3339(&miss.last_wrong_at).ok()?;
        Some(std::cmp::Reverse(day_of(at.with_timezone(&Utc), zone)))
    }));
    let mut lists: Vec<_> = tally(mistakes.iter().map(|miss| miss.list_id.clone())).into_iter().collect();
    lists.sort_by(|a, b| b.1.cmp(&a.1));
    Ok(VocabDictationMistakeFacets {
        dates: dates
            .into_iter()
            .map(|(day, count)| VocabDictationDateFacet { date: day.0.to_string(), count })
            .collect(),
        wrong_counts: tally(mistakes.iter().map(|miss| miss.wrong_count))
            .into_iter()
            .map(|(wrong_count, count)| VocabDictationWrongCountFacet { wrong_count, count })
            .collect(),
        modes: tally(mistakes.iter().map(|miss| miss.practice_mode.clone().unwrap_or_else(|| "dictation".into())))
            .into_iter()
            .map(|(practice_mode, count)| VocabDictationModeFacet { practice_mode, count })
            .collect(),
        lists: lists
            .into_iter()
            .map(|(list_id, count)| VocabDictationListFacet { list_id, count })
            .collect(),
    })
}

pub fn load_vocab_dictation_stats(
    conn: &Connection,
    days: u32,
    utc_offset_minutes: i32,
) -> DbResult<VocabDictationStats> {
    stats_at(conn, days, utc_offset_minutes, Utc::now())
}

fn stats_at(
    conn: &Connection,
    days: u32,
    utc_offset_minutes: i32,
    now: DateTime<Utc>,
) -> DbResult<VocabDictationStats> {
    if !(1..=MAX_DAYS).contains(&days) {
        return Err(invalid("days"));
    }
    let zone = zone_of(utc_offset_minutes)?;
    let today = day_of(now, zone);
    let window_start = today - Duration::days(i64::from(days) - 1);
    let answers = load_answers(conn)?;
    let first = first_days(&answers, zone);
    let per_day = accumulate(&answers, zone);
    let daily: Vec<VocabDictationDay> = (0..i64::from(days))
        .map(|offset| window_start + Duration::days(offset))
        .map(|date| day_stats(date, per_day.get(&date), &first))
        .collect();
    let totals = VocabDictationTotals {
        learned: first.len() as u32,
        minutes: minutes(per_day.values().map(|day| day.secs).sum()),
        open_mistakes: list_vocab_dictation_mistakes(conn)?.len() as u32,
        known: count(conn, "SELECT COUNT(*) FROM vocabulary_dictation_known")?,
    };
    Ok(VocabDictationStats {
        today: daily.last().cloned().unwrap_or_default(),
        totals,
        daily,
        due: due_buckets(conn, zone, today)?,
        by_mode: by_mode(&answers, zone, window_start),
    })
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/dictation_stats.rs"]
mod tests;
