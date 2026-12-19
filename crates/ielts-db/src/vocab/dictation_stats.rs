//! Dictation practice statistics: daily activity, time estimate, due reviews.
//!
//! Use the desktop calendar's zone at each answer or due instant. Only older
//! clients explicitly requesting a fixed offset retain the old convention.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Duration, FixedOffset, Local, NaiveDate, Utc};
use ielts_domain::dto::{
    VocabDictationDateFacet, VocabDictationDay, VocabDictationDue, VocabDictationListFacet,
    VocabDictationMistakeFacets, VocabDictationModeFacet, VocabDictationModeStat,
    VocabDictationStats, VocabDictationTotals, VocabDictationWrongCountFacet,
};
use rusqlite::Connection;

use super::{answer_log::count_vocab_dictation_mistakes, list_vocab_dictation_mistakes};
use crate::sqlite::{DbError, DbResult};

const MAX_DAYS: u32 = 30;
const MAX_OFFSET_MINUTES: i32 = 14 * 60;
const FIRST_ANSWER_SECS: i64 = 8;
const MAX_GAP_SECS: i64 = 60;
const DUE_DAYS_AHEAD: i64 = 3;

#[derive(Default)]
struct DayAcc {
    items: HashSet<String>,
    answers: u32,
    correct: u32,
    secs: i64,
}

#[derive(Default)]
struct History {
    first_days: HashMap<String, NaiveDate>,
    days: BTreeMap<NaiveDate, DayAcc>,
    modes: BTreeMap<String, (u32, u32)>,
    secs: i64,
}

fn invalid(what: &str) -> DbError {
    DbError::Validation(format!("invalid dictation stats request: {what}"))
}

fn accumulate(
    conn: &Connection,
    day_of: &impl Fn(DateTime<Utc>) -> NaiveDate,
    window_start: NaiveDate,
    today: NaiveDate,
) -> DbResult<History> {
    let mut query = conn.prepare(
        "SELECT item_id, COALESCE(session_id, ''), answered_at, grade = 3, COALESCE(practice_mode, 'dictation')
           FROM vocabulary_answer_log WHERE answer_mode = 'dictation'
          ORDER BY session_id, julianday(answered_at), rowid",
    )?;
    let mut rows = query.query([])?;
    let mut history = History::default();
    let mut previous: Option<(String, DateTime<Utc>)> = None;
    while let Some(row) = rows.next()? {
        let raw_at: String = row.get(2)?;
        let Ok(at) = DateTime::parse_from_rfc3339(&raw_at) else { continue };
        let at = at.with_timezone(&Utc);
        let date = day_of(at);
        let item_id: String = row.get(0)?;
        let session_id: String = row.get(1)?;
        // Keep the predecessor across day and window boundaries.
        let secs = previous.as_ref()
            .filter(|(session, _)| *session == session_id)
            .map_or(FIRST_ANSWER_SECS, |(_, prior)| (at - *prior).num_seconds().clamp(0, MAX_GAP_SECS));
        previous = Some((session_id, at));
        history.secs += secs;
        if (window_start..=today).contains(&date) {
            let correct = u32::from(row.get::<_, bool>(3)?);
            let mode: String = row.get(4)?;
            let (answers, hits) = history.modes.entry(mode).or_default();
            *answers += 1;
            *hits += correct;
            let day = history.days.entry(date).or_default();
            day.items.insert(item_id.clone());
            day.answers += 1;
            day.correct += correct;
            day.secs += secs;
        }
        let first = history.first_days.entry(item_id).or_insert(date);
        *first = (*first).min(date);
    }
    Ok(history)
}

fn minutes(secs: i64) -> u32 {
    ((secs + 30) / 60) as u32
}

fn day_stats(
    date: NaiveDate,
    acc: Option<&DayAcc>,
    first: &HashMap<String, NaiveDate>,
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

/// Due counts for today (including overdue) and the next days.
fn due_buckets(
    conn: &Connection,
    day_of: &impl Fn(DateTime<Utc>) -> NaiveDate,
    today: NaiveDate,
) -> DbResult<Vec<VocabDictationDue>> {
    let mut query = conn.prepare(
        "SELECT due_at FROM vocabulary_memory",
    )?;
    let mut counts = [0_u32; DUE_DAYS_AHEAD as usize + 1];
    for due in query.query_map([], |row| row.get::<_, String>(0))? {
        let Ok(due) = DateTime::parse_from_rfc3339(&due?) else { continue };
        let ahead = (day_of(due.with_timezone(&Utc)) - today).num_days().max(0);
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

fn calendar(offset_minutes: Option<i32>) -> DbResult<impl Fn(DateTime<Utc>) -> NaiveDate> {
    let fixed = match offset_minutes {
        Some(minutes) if !(-MAX_OFFSET_MINUTES..=MAX_OFFSET_MINUTES).contains(&minutes) => {
            return Err(invalid("UTC offset"));
        }
        Some(minutes) => FixedOffset::east_opt(minutes * 60),
        None => None,
    };
    Ok(move |at: DateTime<Utc>| match fixed {
        Some(zone) => at.with_timezone(&zone).date_naive(),
        None => at.with_timezone(&Local).date_naive(),
    })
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
    utc_offset_minutes: impl Into<Option<i32>>,
) -> DbResult<VocabDictationMistakeFacets> {
    let day_of = calendar(utc_offset_minutes.into())?;
    let mistakes = list_vocab_dictation_mistakes(conn)?;
    let dates = tally(mistakes.iter().filter_map(|miss| {
        let at = DateTime::parse_from_rfc3339(&miss.last_wrong_at).ok()?;
        Some(std::cmp::Reverse(day_of(at.with_timezone(&Utc))))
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
    utc_offset_minutes: impl Into<Option<i32>>,
) -> DbResult<VocabDictationStats> {
    stats_at(conn, days, utc_offset_minutes, Utc::now())
}

fn stats_at(
    conn: &Connection,
    days: u32,
    utc_offset_minutes: impl Into<Option<i32>>,
    now: DateTime<Utc>,
) -> DbResult<VocabDictationStats> {
    if !(1..=MAX_DAYS).contains(&days) {
        return Err(invalid("days"));
    }
    let day_of = calendar(utc_offset_minutes.into())?;
    let today = day_of(now);
    let window_start = today - Duration::days(i64::from(days) - 1);
    let history = accumulate(conn, &day_of, window_start, today)?;
    let daily: Vec<VocabDictationDay> = (0..i64::from(days))
        .map(|offset| window_start + Duration::days(offset))
        .map(|date| day_stats(date, history.days.get(&date), &history.first_days))
        .collect();
    let totals = VocabDictationTotals {
        learned: history.first_days.len() as u32,
        minutes: minutes(history.secs),
        open_mistakes: count_vocab_dictation_mistakes(conn)?,
        known: count(conn, "SELECT COUNT(*) FROM vocabulary_dictation_known")?,
    };
    Ok(VocabDictationStats {
        today: daily.last().cloned().unwrap_or_default(),
        totals,
        daily,
        due: due_buckets(conn, &day_of, today)?,
        by_mode: history.modes.into_iter()
            .map(|(practice_mode, (answers, correct))| VocabDictationModeStat { practice_mode, answers, correct })
            .collect(),
    })
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/dictation_stats.rs"]
mod tests;
