//! Retain the imported FSRS baseline. Daily outcomes are immutable, ordered by
//! their original calendar day, never the clock of the receiving computer.
use super::*;
use crate::{
    local_day::local_day_of,
    review_schedule::{parse_instant, ReviewState},
};
use chrono::{DateTime, Days, FixedOffset, Local, NaiveDate, Utc};
use ielts_domain::srs::{Grade, Memory};

#[derive(Serialize, Deserialize, PartialEq)]
struct Outcome {
    at: String,
    offset: i32,
    grade: Grade,
}
#[derive(Serialize, Deserialize)]
struct Schedule {
    algorithm: u8,
    baseline: Option<ReviewState>,
    day: Option<NaiveDate>,
    days: BTreeMap<NaiveDate, Outcome>,
}
impl Schedule {
    fn load(c: &Connection, id: &str, baseline: Option<ReviewState>) -> DbResult<Self> {
        let raw: Option<String> = c
            .query_row(
                "SELECT schedule FROM sync_schedules WHERE item_id=?1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(s) = raw {
            return serde_json::from_str(&s).map_err(|_| invalid());
        }
        let day = baseline
            .as_ref()
            .map(|s| {
                parse_instant(&s.last_reviewed_at).map(|at| at.with_timezone(&Local).date_naive())
            })
            .transpose()?;
        Ok(Self {
            algorithm: 1,
            baseline,
            day,
            days: BTreeMap::new(),
        })
    }
    fn save(&self, c: &Connection, id: &str) -> DbResult<()> {
        c.execute("INSERT INTO sync_schedules VALUES(?1,?2) ON CONFLICT(item_id) DO UPDATE SET schedule=excluded.schedule",
          rusqlite::params![id,serde_json::to_string(self).map_err(|_|invalid())?])?;
        Ok(())
    }
    fn replay(&self) -> DbResult<ReviewState> {
        if self.algorithm != 1 || self.baseline.is_some() != self.day.is_some() {
            return Err(invalid());
        }
        let mut state = self.baseline.clone();
        let mut previous = self.day;
        if let Some(old) = &state {
            parse_instant(&old.last_reviewed_at)?;
            parse_instant(&old.due_at)?;
            if old.stability <= 0.0 || !(1.0..=10.0).contains(&old.difficulty) {
                return Err(invalid());
            }
        }
        for (day, event) in &self.days {
            let zone = FixedOffset::east_opt(event.offset).ok_or_else(invalid)?;
            let at = parse_instant(&event.at)?;
            if at.with_timezone(&zone).date_naive() != *day || previous.is_some_and(|p| p >= *day) {
                return Err(invalid());
            }
            let grade = event.grade;
            let memory = match (&state, previous) {
                (Some(s), Some(p)) => Memory {
                    stability: s.stability,
                    difficulty: s.difficulty,
                }
                .next(grade, (*day - p).num_days() as f64),
                _ => Memory::first(grade),
            };
            let interval_days = memory.interval_days().max(1);
            let due = day
                .checked_add_days(Days::new(interval_days.into()))
                .ok_or_else(invalid)?;
            let due_at = crate::local_day::day_bounds_in(&due.to_string(), &zone)?.0;
            let (count, lapses) = state
                .as_ref()
                .map_or((0, 0), |s| (s.correct_count, s.lapses));
            state = Some(ReviewState {
                stability: memory.stability,
                difficulty: memory.difficulty,
                interval_days,
                due_at,
                last_grade: grade,
                last_reviewed_at: event.at.clone(),
                correct_count: if grade >= Grade::Good {
                    count.saturating_add(1)
                } else {
                    0
                },
                lapses: lapses.saturating_add(u32::from(grade == Grade::Forgot)),
            });
            previous = Some(*day);
        }
        state.ok_or_else(invalid)
    }
}
pub(crate) fn record(
    c: &Connection,
    id: &str,
    baseline: Option<ReviewState>,
    grade: Grade,
    at: DateTime<Utc>,
) -> DbResult<()> {
    let mut schedule = Schedule::load(c, id, baseline)?;
    let day = local_day_of(&at).parse().map_err(|_| invalid())?;
    let offset = at.with_timezone(&Local).offset().local_minus_utc();
    schedule.days.insert(
        day,
        Outcome {
            at: at.to_rfc3339(),
            offset,
            grade,
        },
    );
    schedule.save(c, id)
}
pub(super) fn body(c: &Connection, id: &str) -> DbResult<Option<Value>> {
    let Some(state) = crate::vocab::read_memory(c, id)? else {
        return Ok(None);
    };
    Ok(Some(
        serde_json::to_value(Schedule::load(c, id, Some(state))?).map_err(|_| invalid())?,
    ))
}
/// A join of two devices' histories: the later baseline, then every day either
/// side reviewed. One day counts once, at its lower grade.
pub(super) fn merge(a: &Value, b: &Value) -> Option<Value> {
    let (x, y): (Schedule, Schedule) = (
        serde_json::from_value(a.clone()).ok()?,
        serde_json::from_value(b.clone()).ok()?,
    );
    if x.algorithm != y.algorithm {
        return None;
    }
    let rank = |s: &Schedule| (s.day, super::merge::canonical(&serde_json::json!(s.baseline)));
    let (mut joined, other) = if rank(&x) >= rank(&y) { (x, y) } else { (y, x) };
    for (day, event) in other.days {
        let slot = joined.days.entry(day).or_insert_with(|| Outcome {
            grade: event.grade,
            at: event.at.clone(),
            offset: event.offset,
        });
        if (event.grade, &event.at, event.offset) < (slot.grade, &slot.at, slot.offset) {
            *slot = event
        }
    }
    if let Some(floor) = joined.day {
        joined.days.retain(|day, _| *day > floor);
    }
    joined.replay().ok()?;
    serde_json::to_value(joined).ok()
}
pub(super) fn apply(c: &Connection, id: &str, value: &Value) -> DbResult<()> {
    let schedule: Schedule = serde_json::from_value(value.clone()).map_err(|_| invalid())?;
    let state = schedule.replay()?;
    schedule.save(c, id)?;
    crate::vocab::store_memory(c, id, &state)
}
