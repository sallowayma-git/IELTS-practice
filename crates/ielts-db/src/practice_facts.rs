use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};

use crate::sqlite::DbResult;

/// Completion timestamps for attempts and vocabulary reviews in (from, to].
pub(crate) fn practice_times(
    conn: &Connection, from: &str, to: &str, limit: i64,
) -> DbResult<Vec<DateTime<Utc>>> {
    let mut query = conn.prepare(
        "SELECT at FROM (
            SELECT ielts_attempt_time(completed_at) AS at FROM attempts
            WHERE status='completed' AND mode!='memorize'
            UNION ALL
            SELECT occurred_at FROM learning_events
            WHERE user_id='local' AND event_type='vocabulary_review_completed'
        )
        WHERE julianday(at) > julianday(?1) AND julianday(at) <= julianday(?2)
        ORDER BY julianday(at) LIMIT ?3",
    )?;
    let rows = query.query_map(params![from, to, limit], |row| row.get::<_, String>(0))?;
    let mut times = Vec::new();
    for at in rows {
        if let Ok(at) = DateTime::parse_from_rfc3339(&at?) {
            times.push(at.to_utc());
        }
    }
    Ok(times)
}
