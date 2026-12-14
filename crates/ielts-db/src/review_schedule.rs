//! Turns a graded answer into the next due date, for words and passages alike.
//! One local day counts once: the first answer of a day decides, whatever is
//! answered later that day.

use chrono::{DateTime, Days, Local, NaiveDate, TimeZone, Utc};
use ielts_domain::srs::{Grade, Memory};
use serde::{Deserialize, Serialize};

use crate::local_day::{day_bounds_in, day_of_in};
use crate::sqlite::{DbError, DbResult};

/// The memory of one word or passage as stored and shown.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReviewState {
    /// Days until recall falls to 90%.
    pub stability: f64,
    /// 1 (easy) to 10 (hard).
    pub difficulty: f64,
    pub interval_days: u32,
    /// A local midnight.
    pub due_at: String,
    pub last_reviewed_at: String,
    pub last_grade: Grade,
    /// Good or easy reviews in a row.
    pub correct_count: u32,
    pub lapses: u32,
}

/// The state after answering `grade` at `at`, or `None` when that day already
/// counted. `min_days` is the shortest allowed interval.
pub fn advance(
    old: Option<&ReviewState>,
    grade: Grade,
    at: DateTime<Utc>,
    min_days: u32,
) -> DbResult<Option<ReviewState>> {
    advance_in(old, grade, at, min_days, &Local)
}

pub(crate) fn advance_in<Tz: TimeZone>(
    old: Option<&ReviewState>,
    grade: Grade,
    at: DateTime<Utc>,
    min_days: u32,
    tz: &Tz,
) -> DbResult<Option<ReviewState>> {
    let today = day(&at, tz)?;
    let memory = match old {
        None => Memory::first(grade),
        Some(old) => {
            let elapsed = (today - day(&parse_instant(&old.last_reviewed_at)?, tz)?).num_days();
            if elapsed <= 0 {
                return Ok(None);
            }
            Memory { stability: old.stability, difficulty: old.difficulty }.next(grade, elapsed as f64)
        }
    };
    let interval_days = memory.interval_days().max(min_days);
    let due = today
        .checked_add_days(Days::new(u64::from(interval_days)))
        .ok_or_else(|| DbError::Validation("review date out of range".into()))?;
    let (correct_count, lapses) = old.map_or((0, 0), |old| (old.correct_count, old.lapses));
    Ok(Some(ReviewState {
        stability: memory.stability,
        difficulty: memory.difficulty,
        interval_days,
        due_at: day_bounds_in(&due.to_string(), tz)?.0,
        last_reviewed_at: at.to_rfc3339(),
        last_grade: grade,
        correct_count: if grade >= Grade::Good { correct_count.saturating_add(1) } else { 0 },
        lapses: lapses.saturating_add(u32::from(grade == Grade::Forgot)),
    }))
}

pub(crate) fn parse_instant(value: &str) -> DbResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|at| at.with_timezone(&Utc))
        .map_err(|error| DbError::Validation(format!("invalid review time: {error}")))
}

fn day<Tz: TimeZone>(at: &DateTime<Utc>, tz: &Tz) -> DbResult<NaiveDate> {
    NaiveDate::parse_from_str(&day_of_in(at, tz), "%Y-%m-%d")
        .map_err(|error| DbError::Validation(format!("invalid review day: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn at(value: &str) -> DateTime<Utc> {
        parse_instant(value).unwrap()
    }

    fn step(old: Option<&ReviewState>, grade: Grade, time: &str) -> Option<ReviewState> {
        let beijing = FixedOffset::east_opt(8 * 3600).unwrap();
        advance_in(old, grade, at(time), 1, &beijing).unwrap()
    }

    #[test]
    fn only_the_first_answer_of_a_local_day_counts() {
        // 15:00Z on the 1st is 23:00 in Beijing; 17:00Z is already the 2nd.
        let first = step(None, Grade::Good, "2026-12-01T15:00:00Z").unwrap();
        assert_eq!(step(Some(&first), Grade::Forgot, "2026-12-01T15:30:00Z"), None);
        let next_day = step(Some(&first), Grade::Forgot, "2026-12-01T17:00:00Z").unwrap();
        assert_eq!((next_day.lapses, next_day.correct_count, next_day.interval_days), (1, 0, 1));
        assert_eq!(step(Some(&next_day), Grade::Good, "2026-11-30T00:00:00Z"), None, "older answers change nothing");
    }

    #[test]
    fn words_come_due_at_local_midnight() {
        let state = step(None, Grade::Good, "2026-12-01T15:00:00Z").unwrap();
        assert_eq!(state.interval_days, 2);
        // Midnight of the 3rd in Beijing.
        assert_eq!(state.due_at, "2026-12-02T16:00:00+00:00");
    }

    #[test]
    fn streaks_need_a_clear_answer_and_the_minimum_interval_holds() {
        let first = step(None, Grade::Good, "2026-12-01T02:00:00Z").unwrap();
        let second = step(Some(&first), Grade::Easy, "2026-12-03T02:00:00Z").unwrap();
        assert_eq!(second.correct_count, 2);
        let vague = step(Some(&second), Grade::Vague, "2026-12-20T02:00:00Z").unwrap();
        assert_eq!((vague.correct_count, vague.lapses), (0, 0));
        let passage = advance_in(None, Grade::Vague, at("2026-12-01T02:00:00Z"), 3, &Utc).unwrap().unwrap();
        assert_eq!(passage.interval_days, 3);
        assert_eq!(passage.due_at, "2026-12-04T00:00:00+00:00");
    }
}
