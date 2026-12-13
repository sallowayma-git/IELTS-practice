//! The mood monster of a calendar day. One rule for every page: what the
//! learner picked, else what the daily notes of the last five days say.
//! Picks live in `settings` as `day-mood` / `YYYY-MM-DD`, so they travel with
//! backups and no later note can replace them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};

use crate::local_day::local_day_of;
use crate::settings::{delete_setting, list_settings, upsert_setting};
use crate::sqlite::{DbError, DbResult};

const NAMESPACE: &str = "day-mood";
/// Days before this one whose notes still speak for it.
const WINDOW_BEFORE: i64 = 4;
const LONG_STREAK: i64 = 7;
const MAX_RANGE_DAYS: i64 = 366;

/// Every monster there is; `components/mascot/moods.js` draws them.
pub const MOODS: [&str; 16] = [
    "excited", "joyful", "grateful", "energized", "calm", "focused", "sensitive", "confused",
    "bored", "stressed", "tired", "angry", "insecure", "hurt", "guilty", "proud",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayMood {
    pub mood: String,
    /// Picked by the learner rather than derived from the notes.
    pub chosen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DayMoods {
    pub today: String,
    pub moods: BTreeMap<String, DayMood>,
}

/// Moods of the days in `from..=to` that have one, and always today's. A day
/// has one when it is today, was practised, has a note, or was given one.
pub fn day_moods(conn: &Connection, from: &str, to: &str, now: &DateTime<Utc>) -> DbResult<DayMoods> {
    let today = local_day_of(now);
    let (first, last) = (date(from)?, date(to)?);
    if !(0..MAX_RANGE_DAYS).contains(&(last - first).num_days()) {
        return Err(DbError::Validation("日期范围无效".into()));
    }
    let current = date(&today)?;
    let mut moods = between(conn, first, last.min(current), current)?;
    moods.extend(between(conn, current, current, current)?);
    Ok(DayMoods { today, moods })
}

/// Keep the learner's pick for a day, or return it to the rule with `None`.
pub fn set_day_mood(conn: &Connection, day: &str, mood: Option<&str>, now: &DateTime<Utc>) -> DbResult<DayMoods> {
    if date(day)? > date(&local_day_of(now))? {
        return Err(DbError::Validation("还没到这一天".into()));
    }
    match mood {
        Some(mood) if MOODS.contains(&mood) => {
            upsert_setting(conn, NAMESPACE, day, &json!(mood))?;
        }
        Some(_) => return Err(DbError::Validation("没有这个情绪".into())),
        None => {
            delete_setting(conn, NAMESPACE, day)?;
        }
    }
    day_moods(conn, day, day, now)
}

fn between(conn: &Connection, first: NaiveDate, last: NaiveDate, today: NaiveDate) -> DbResult<BTreeMap<String, DayMood>> {
    if first > last {
        return Ok(BTreeMap::new());
    }
    let notes = note_changes(conn, first - Duration::days(WINDOW_BEFORE), last)?;
    let practised = practised_days(conn, first - Duration::days(LONG_STREAK - 1), last)?;
    let picks = picks(conn)?;
    let mut moods = BTreeMap::new();
    for day in first.iter_days().take_while(|day| *day <= last) {
        let key = text(day);
        if let Some(mood) = picks.get(&key) {
            moods.insert(key, DayMood { mood: mood.clone(), chosen: true });
        } else if day == today || notes.contains_key(&day) || practised.contains(&day) {
            moods.insert(key, derived(rule(day, &notes, &practised)));
        }
    }
    Ok(moods)
}

/// The rule: the average of "skills up minus skills down" over the notes of
/// the day and the four before it. A bad stretch is `focused`, never a sad one.
fn rule(day: NaiveDate, notes: &HashMap<NaiveDate, Option<i64>>, practised: &BTreeSet<NaiveDate>) -> &'static str {
    let recent: Vec<i64> = (0..=WINDOW_BEFORE)
        .filter_map(|back| notes.get(&(day - Duration::days(back))).copied().flatten())
        .collect();
    let total: i64 = recent.iter().sum();
    match total {
        0 => "calm",
        ..=-1 => "focused",
        _ if (0..LONG_STREAK).all(|back| practised.contains(&(day - Duration::days(back)))) => "energized",
        _ if total >= 2 * recent.len() as i64 => "proud",
        _ => "joyful",
    }
}

/// Skills up minus skills down in each day's current note; `None` when the
/// note compares nothing. Reading notes only: this never writes a note.
fn note_changes(conn: &Connection, first: NaiveDate, last: NaiveDate) -> DbResult<HashMap<NaiveDate, Option<i64>>> {
    let mut stmt = conn.prepare(
        "SELECT j.journal_date, j.facts_json FROM daily_journals j
         WHERE j.user_id = 'local' AND j.journal_date BETWEEN ?1 AND ?2
           AND j.version = (SELECT MAX(version) FROM daily_journals WHERE user_id = j.user_id AND journal_date = j.journal_date)",
    )?;
    let rows = stmt.query_map(params![text(first), text(last)], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
    let mut changes = HashMap::new();
    for row in rows {
        let (day, facts) = row?;
        // One unreadable note must not take the monster away from every other day.
        let facts: Value = serde_json::from_str(&facts).unwrap_or_default();
        changes.insert(date(&day)?, change_of(&facts));
    }
    Ok(changes)
}

fn change_of(facts: &Value) -> Option<i64> {
    // A reading question kind may be listed under several keys; its biggest move counts once.
    let mut strongest: BTreeMap<&str, (f64, i64)> = BTreeMap::new();
    for skill in facts["skillDeltas"].as_array()? {
        let step = match skill["trend"].as_str() {
            Some("improving") => 1,
            Some("recurring") => -1,
            Some("steady") => 0,
            _ => continue,
        };
        let key = skill["skillKey"].as_str().unwrap_or_default();
        let kind = key.strip_prefix("reading.").map_or(key, |rest| rest.split('.').next().unwrap_or(rest));
        let size = skill["delta"].as_f64().unwrap_or_default().abs();
        if strongest.get(kind).is_none_or(|(known, _)| size > *known) {
            strongest.insert(kind, (size, step));
        }
    }
    (!strongest.is_empty()).then(|| strongest.values().map(|(_, step)| step).sum())
}

fn practised_days(conn: &Connection, first: NaiveDate, last: NaiveDate) -> DbResult<BTreeSet<NaiveDate>> {
    crate::history::history_activity_days(conn, Some(&text(first)), Some(&text(last)))?
        .iter()
        .map(|row| date(&row.day))
        .collect()
}

fn picks(conn: &Connection) -> DbResult<HashMap<String, String>> {
    Ok(list_settings(conn, Some(NAMESPACE))?
        .into_iter()
        .filter_map(|entry| Some((entry.key, entry.value.as_str().filter(|mood| MOODS.contains(mood))?.to_owned())))
        .collect())
}

fn derived(mood: &str) -> DayMood {
    DayMood { mood: mood.into(), chosen: false }
}

fn text(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

fn date(day: &str) -> DbResult<NaiveDate> {
    NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .ok()
        .filter(|parsed| text(*parsed) == day)
        .ok_or_else(|| DbError::Validation("日期无效".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate(&mut conn).unwrap();
        conn
    }

    /// Noon UTC keeps the local day stable in every zone the tests run in.
    fn now() -> DateTime<Utc> {
        "2026-10-16T12:00:00Z".parse().unwrap()
    }

    fn note(conn: &Connection, day: &str, version: i64, trends: &[(&str, &str, f64)]) {
        let deltas: Vec<Value> = trends.iter().map(|(key, trend, delta)| json!({"skillKey": key, "trend": trend, "delta": delta, "evidenceCount": 1})).collect();
        conn.execute(
            "INSERT INTO daily_journals (id, user_id, journal_date, version, status, facts_json, source_hash, created_at, updated_at)
             VALUES (?1, 'local', ?2, ?3, 'published', ?4, 'h', 'now', 'now')",
            params![format!("{day}-{version}"), day, version, json!({"skillDeltas": deltas}).to_string()],
        )
        .unwrap();
    }

    fn mood(conn: &Connection, day: &str) -> Option<DayMood> {
        day_moods(conn, day, day, &now()).unwrap().moods.remove(day)
    }

    #[test]
    fn the_notes_of_five_days_decide_until_the_learner_does() {
        let conn = fresh();
        assert_eq!(mood(&conn, "2026-10-16"), Some(derived("calm")), "today always has one");
        assert_eq!(mood(&conn, "2026-10-12"), None, "an empty day has none");

        note(&conn, "2026-10-11", 1, &[("reading.tfng", "recurring", -0.9), ("reading.yng", "recurring", -0.9)]);
        note(&conn, "2026-10-12", 1, &[("writing.grammar", "improving", 0.3)]);
        note(&conn, "2026-10-14", 1, &[("writing.grammar", "improving", 0.3)]);
        assert_eq!(mood(&conn, "2026-10-12"), Some(derived("focused")));
        assert_eq!(mood(&conn, "2026-10-16"), Some(derived("joyful")), "the 11th is out of reach");

        let picked = set_day_mood(&conn, "2026-10-12", Some("bored"), &now()).unwrap();
        assert_eq!(picked.moods["2026-10-12"], DayMood { mood: "bored".into(), chosen: true });
        note(&conn, "2026-10-12", 2, &[("writing.grammar", "recurring", -0.3)]);
        assert_eq!(mood(&conn, "2026-10-12").unwrap().mood, "bored", "a rewritten note keeps the pick");

        set_day_mood(&conn, "2026-10-12", None, &now()).unwrap();
        assert_eq!(mood(&conn, "2026-10-12"), Some(derived("focused")));
    }

    #[test]
    fn a_question_kind_counts_once_and_two_gains_are_proud() {
        let conn = fresh();
        note(&conn, "2026-10-16", 1, &[("reading.tfng.a", "improving", 0.4), ("reading.tfng.b", "recurring", -0.2)]);
        assert_eq!(mood(&conn, "2026-10-16").unwrap().mood, "joyful");
        note(&conn, "2026-10-16", 2, &[("reading.tfng", "improving", 0.4), ("writing.grammar", "improving", 0.2)]);
        assert_eq!(mood(&conn, "2026-10-16").unwrap().mood, "proud");

        let day = date("2026-10-16").unwrap();
        let week = (0..7).map(|back| day - Duration::days(back)).collect();
        assert_eq!(rule(day, &HashMap::from([(day, Some(1))]), &week), "energized");
        assert_eq!(rule(day, &HashMap::from([(day, None)]), &week), "calm");
    }

    #[test]
    fn unknown_moods_future_days_and_bad_ranges_are_refused() {
        let conn = fresh();
        assert!(set_day_mood(&conn, "2026-10-16", Some("smug"), &now()).is_err());
        assert!(set_day_mood(&conn, "2026-10-18", Some("calm"), &now()).is_err());
        assert!(set_day_mood(&conn, "2026-2-3", Some("calm"), &now()).is_err());
        assert!(day_moods(&conn, "2026-10-16", "2026-10-15", &now()).is_err());
        let later = day_moods(&conn, "2026-11-01", "2026-11-30", &now()).unwrap();
        assert_eq!(later.moods.keys().collect::<Vec<_>>(), ["2026-10-16"], "only today, no future days");
    }
}
