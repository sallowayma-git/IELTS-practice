//! Practice as it really happened: when it ended and how long it took.
use super::*;

/// A longer span means the learner left and came back, not that they worked.
const LONGEST: i64 = 4 * 3600;
/// Without a recorded duration, a shorter span only marks the save before submitting.
const SHORTEST: i64 = 60;
/// A pause this long starts another word session.
const WORD_GAP: i64 = 30 * 60;

/// Practice that ended within `[from, to)`, oldest first. `start` is null when
/// only the end is known.
pub(super) fn between(conn: &Connection, from: &str, to: &str) -> DbResult<Vec<Value>> {
    collect(conn, from, to, None)
}

/// A calendar day also contains the part of a practice submitted the next day.
/// Return its original endpoints so day/week/month can all split it identically.
pub(super) fn overlapping(conn: &Connection, from: &str, to: &str) -> DbResult<Vec<Value>> {
    collect(conn, from, to, Some((instant(from)?, instant(to)?)))
}

fn collect(conn: &Connection, from: &str, to: &str, window: Option<(DateTime<Utc>, DateTime<Utc>)>) -> DbResult<Vec<Value>> {
    let mut sessions = Vec::new();
    // No duration longer than LONGEST can produce a calendar block.
    let until = window.map(|(_, right)| (right + Duration::seconds(LONGEST)).to_rfc3339());
    for (record, first_saved) in crate::history::finished_between(conn, from, until.as_deref().unwrap_or(to))? {
        let Ok(end) = instant(record.submitted_at.as_deref().unwrap_or_default()) else {
            continue;
        };
        let timed = i64::try_from(record.duration_ms).ok().filter(|ms| *ms > 0);
        let start = match timed {
            Some(ms) => end.checked_sub_signed(Duration::milliseconds(ms)),
            None => instant(&first_saved).ok().filter(|start| (end - *start).num_seconds() >= SHORTEST),
        };
        let start = plausible(start, end);
        if let Some((left, right)) = window {
            let overlaps = match start {
                Some(at) => at < right && end > left,
                None => left <= end && end < right,
            };
            if !overlaps {
                continue;
            }
        }
        sessions.push((end, json!({"start": start.map(|at| at.to_rfc3339()), "end": end.to_rfc3339(), "record": record})));
    }
    sessions.extend(words(conn, from, to)?);
    sessions.sort_by_key(|(end, _)| *end);
    Ok(sessions.into_iter().map(|(_, view)| view).collect())
}

fn plausible(start: Option<DateTime<Utc>>, end: DateTime<Utc>) -> Option<DateTime<Utc>> {
    start.filter(|start| *start < end && end - *start <= Duration::seconds(LONGEST))
}

struct Words {
    mode: String,
    session: Option<String>,
    day: NaiveDate,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    words: u32,
    correct: u32,
}

impl Words {
    fn continues(&self, mode: &str, session: &Option<String>, day: NaiveDate, at: DateTime<Utc>) -> bool {
        self.day == day && self.mode == mode && self.session == *session && (at - self.end).num_seconds() <= WORD_GAP
    }

    fn view(self) -> (DateTime<Utc>, Value) {
        let words = json!({"mode": self.mode, "count": self.words, "correct": self.correct});
        (self.end, json!({"start": plausible(Some(self.start), self.end).map(|at| at.to_rfc3339()), "end": self.end.to_rfc3339(), "words": words}))
    }
}

/// Word practice is logged answer by answer; a review round counts once, by its first answer.
fn words(conn: &Connection, from: &str, to: &str) -> DbResult<Vec<(DateTime<Utc>, Value)>> {
    let mut stmt = conn.prepare(
        "SELECT answer_mode, session_id, ielts_attempt_time(answered_at) AS stamp,
                CASE WHEN answer_mode = 'dictation' THEN grade = 3 ELSE grade >= 2 END
         FROM vocabulary_answer_log
         WHERE skipped = 0 AND (answer_mode = 'dictation' OR cycle_type IS NULL)
           AND julianday(stamp) >= julianday(?1) AND julianday(stamp) < julianday(?2)
         ORDER BY answer_mode, session_id, julianday(stamp)",
    )?;
    let mut rows = stmt.query([from, to])?;
    let mut sessions: Vec<Words> = Vec::new();
    while let Some(row) = rows.next()? {
        let (mode, session): (String, Option<String>) = (row.get(0)?, row.get(1)?);
        let Ok(at) = instant(&row.get::<_, String>(2)?) else { continue };
        // The grade belongs to this answer's local day, even in a multi-day query.
        let day = at.with_timezone(&chrono::Local).date_naive();
        let correct = u32::from(row.get::<_, bool>(3)?);
        match sessions.last_mut().filter(|last| last.continues(&mode, &session, day, at)) {
            Some(last) => {
                last.end = at;
                last.words += 1;
                last.correct += correct;
            }
            None => sessions.push(Words { mode, session, day, start: at, end: at, words: 1, correct }),
        }
    }
    Ok(sessions.into_iter().map(Words::view).collect())
}
