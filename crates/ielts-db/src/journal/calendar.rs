//! One snapshot for closed-day catch-up. Only bounded facts and opaque
//! freshness markers leave this reader. A normal notebook read remains an
//! independent, single-day recomputation.
use super::*;
use crate::learning_observations::{read_marker, write_marker};
use crate::local_day::day_bounds_in;
use std::collections::BTreeSet;

const CALENDAR_VERSION: i64 = 1;

pub(crate) struct DayUpdate {
    pub day: String,
    pub facts: Option<JournalFacts>,
    pub previous_version: Option<u32>,
    stamp: String,
}

fn marker_prefix(day: &str) -> String {
    format!("daily_calendar:{}:", hex::encode(Sha256::digest(day.as_bytes())))
}

impl DayUpdate {
    pub fn mark(&self, conn: &Connection, version: u32) -> DbResult<()> {
        conn.execute("DELETE FROM learning_projection_runs WHERE projector_key GLOB ?1",
            [format!("{}*", marker_prefix(&self.day))])?;
        write_marker(conn, &self.stamp, CALENDAR_VERSION, i64::from(version))
    }
}

fn blank(day: &str) -> JournalFacts {
    JournalFacts {
        journal_date: day.into(), attempts_count: 0,
        writing_eval_summary: WritingEvalSummary { completed: 0, degraded: 0, average_band: None, scored: None },
        skill_deltas: Vec::new(), memory_changes: MemoryChangeSummary::default(),
        coach_feedback_count: 0, coach_reask_count: 0, time_spent_ms: 0,
        source_hash: String::new(), today_observation_ids: Vec::new(),
        memory_events: Vec::new(), daily_review: None,
    }
}

/// Include published dates even if their *last* event was deleted or moved
/// across midnight in the new zone. Never discover new blank days.
pub(crate) fn changed_days(
    conn: &Connection, mut days: BTreeSet<String>, today: &str, zone: &impl chrono::TimeZone,
) -> DbResult<Vec<DayUpdate>> {
    let mut previous = BTreeMap::new();
    let mut query = conn.prepare(
        "SELECT journal_date, version, source_hash FROM daily_journals
         WHERE user_id='local' AND journal_date < ?1 AND status='published'
         ORDER BY journal_date, version",
    )?;
    let mut rows = query.query([today])?;
    while let Some(row) = rows.next()? {
        let day: String = row.get(0)?;
        if day_bounds_in(&day, zone).is_err() { continue }
        days.insert(day.clone());
        previous.insert(day, (row.get::<_, u32>(1)?, row.get::<_, String>(2)?));
    }
    let (Some(first), Some(last)) = (days.first(), days.last()) else { return Ok(Vec::new()) };
    let reviews = daily_review::ReviewHistory::load(conn, first, last, zone)?;
    let mut facts: BTreeMap<_, _> = days.into_iter().map(|day| (day.clone(), blank(&day))).collect();
    activity_counts(conn, &mut facts)?;
    writing(conn, &mut facts)?;
    skills(conn, &mut facts)?;
    observations(conn, &mut facts)?;
    memories(conn, &mut facts, zone)?;

    let mut changed = Vec::new();
    for (day, raw) in facts {
        let previous = previous.remove(&day);
        let mut digest = Sha256::new();
        let bytes = serde_json::to_vec(&(&raw, day_bounds_in(&day, zone)?))
            .map_err(|error| DbError::Message(error.to_string()))?;
        digest.update(bytes);
        reviews.hash_window(&day, &mut digest)?;
        let stamp = |source: &str| {
            let hash = digest.clone().chain_update(source.as_bytes()).finalize();
            format!("{}{}", marker_prefix(&day), hex::encode(hash))
        };
        if let Some((version, source)) = &previous {
            if read_marker(conn, &stamp(source), CALENDAR_VERSION)?
                .is_some_and(|(epoch, _)| epoch == i64::from(*version))
            {
                continue;
            }
        }
        let facts = complete_facts(raw, reviews.review(&day)?);
        let stamp = stamp(&facts.source_hash);
        let different = previous.as_ref().is_none_or(|(_, hash)| hash != &facts.source_hash);
        changed.push(DayUpdate {
            day, previous_version: previous.map(|(version, _)| version),
            stamp, facts: different.then_some(facts),
        });
    }
    Ok(changed)
}

type Calendar = BTreeMap<String, JournalFacts>;

fn activity_counts(conn: &Connection, facts: &mut Calendar) -> DbResult<()> {
    let mut statement = conn.prepare(
        "SELECT day, SUM(attempts), SUM(duration), SUM(feedback), SUM(reask) FROM (
           SELECT ielts_local_day(COALESCE(submitted_at,started_at)) day, 1 attempts,
                  duration_ms duration, 0 feedback, 0 reask FROM attempts
           UNION ALL SELECT ielts_local_day(created_at),0,0,1,0 FROM coach_feedback
           UNION ALL SELECT ielts_local_day(created_at),0,0,0,1 FROM coach_reask_links
         ) WHERE day IS NOT NULL GROUP BY day",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let Some(day) = facts.get_mut(&row.get::<_, String>(0)?) else { continue };
        day.attempts_count = row.get(1)?;
        day.time_spent_ms = row.get::<_, i64>(2)? as u64;
        day.coach_feedback_count = row.get(3)?;
        day.coach_reask_count = row.get(4)?;
    }
    Ok(())
}

fn writing(conn: &Connection, facts: &mut Calendar) -> DbResult<()> {
    let mut statement = conn.prepare(&format!(
        "SELECT day, SUM(completed), SUM(degraded), AVG(score), COUNT(score) FROM (
            SELECT ielts_local_day(COALESCE(e.completed_at,e.updated_at)) day,
                   e.status='completed' completed,
                   (e.degradation_json IS NOT NULL AND e.degradation_json!='[]') degraded,
                   CASE WHEN e.status='completed' AND e.result_json IS NOT NULL
                          AND lower(trim(COALESCE({EVALUATION_PROVIDER_SQL},'')))<>?1
                        THEN json_extract(e.result_json,'$.score.overall') END score
            FROM writing_evaluations e
         ) WHERE day IS NOT NULL GROUP BY day",
    ))?;
    let mut rows = statement.query([DETERMINISTIC_PROVIDER_ID])?;
    while let Some(row) = rows.next()? {
        let Some(day) = facts.get_mut(&row.get::<_, String>(0)?) else { continue };
        let completed: u64 = row.get(1)?;
        let scored: u64 = row.get(4)?;
        day.writing_eval_summary = WritingEvalSummary {
            completed, degraded: row.get(2)?, average_band: row.get(3)?,
            scored: (scored != completed).then_some(scored),
        };
    }
    Ok(())
}

/// The preceding peer groups are exactly the observations before this local
/// midnight. Use the mean over observations, never a mean of daily means.
fn skills(conn: &Connection, facts: &mut Calendar) -> DbResult<()> {
    let mut statement = conn.prepare(
        "WITH samples AS (
           SELECT skill_key, ielts_local_day(observed_at) day, outcome
           FROM learner_skill_observations WHERE user_id='local'
         ), baseline AS (
           SELECT *, AVG(outcome) OVER prior AS prior_mean,
                     SUM(outcome < ?1) OVER prior AS prior_failed
           FROM samples WHERE day IS NOT NULL
           WINDOW prior AS (PARTITION BY skill_key ORDER BY day
                            GROUPS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING)
         )
         SELECT day, skill_key, COUNT(*), AVG(outcome), SUM(outcome < ?1),
                MAX(prior_mean), COALESCE(MAX(prior_failed),0)
         FROM baseline GROUP BY day, skill_key ORDER BY day, skill_key",
    )?;
    let mut rows = statement.query([SKILL_FAIL_OUTCOME])?;
    while let Some(row) = rows.next()? {
        let Some(day) = facts.get_mut(&row.get::<_, String>(0)?) else { continue };
        if day.skill_deltas.len() >= MAX_SKILL_DELTAS { continue }
        let today: f64 = row.get(3)?;
        let prior: Option<f64> = row.get(5)?;
        let delta = prior.map_or(0.0, |value| today - value);
        day.skill_deltas.push(SkillDelta {
            skill_key: row.get(1)?, evidence_count: row.get(2)?, delta,
            trend: skill_trend(prior.is_some(), delta, row.get(4)?, row.get(6)?),
        });
    }
    Ok(())
}

fn observations(conn: &Connection, facts: &mut Calendar) -> DbResult<()> {
    use crate::attempts::time::TIMED_OBSERVATIONS;
    let mut statement = conn.prepare(
        &format!("SELECT ielts_local_day(observed_at), id FROM {TIMED_OBSERVATIONS}
         WHERE user_id='local'
           AND NOT (observation_type IN ('writing.evaluation.overall_band', 'writing.evaluation.criterion_score')
                    AND evidence_strength=0)
         ORDER BY julianday(observed_at) DESC, id ASC"),
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let Some(date) = row.get::<_, Option<String>>(0)? else { continue };
        let Some(day) = facts.get_mut(&date) else { continue };
        if day.today_observation_ids.len() < MAX_TODAY_OBSERVATION_IDS {
            day.today_observation_ids.push(row.get(1)?);
        }
    }
    Ok(())
}

fn memories(conn: &Connection, facts: &mut Calendar, zone: &impl chrono::TimeZone) -> DbResult<()> {
    let mut statement = conn.prepare(
        "SELECT ielts_local_day(m.created_at), m.id, m.memory_id, mi.namespace, mi.canonical_key, m.operation
         FROM memory_mutations m JOIN memory_items mi ON mi.id=m.memory_id
         WHERE mi.user_id='local' ORDER BY m.created_at, m.id",
    )?;
    let mut rows = statement.query([])?;
    let mut events = BTreeMap::<String, Vec<(String, JournalMemoryEvent)>>::new();
    while let Some(row) = rows.next()? {
        let Some(date) = row.get::<_, Option<String>>(0)? else { continue };
        let Some(day) = facts.get_mut(&date) else { continue };
        let operation: String = row.get(5)?;
        count_mutation(&mut day.memory_changes, &operation, 1);
        let bucket = events.entry(date).or_default();
        if bucket.len() > MAX_MEMORY_EVENTS { continue }
        bucket.push((row.get(1)?, JournalMemoryEvent {
            memory_id: row.get(2)?, namespace: row.get(3)?, canonical_key: row.get(4)?,
            change_kind: past_tense_change_kind(&operation), evidence_observation_ids: Vec::new(),
        }));
    }
    for (date, bucket) in events {
        if bucket.len() > MAX_MEMORY_EVENTS { continue }
        let (start, end) = day_bounds_in(&date, zone)?;
        let day = facts.get_mut(&date).expect("event was collected for this day");
        for (id, mut event) in bucket {
            event.evidence_observation_ids = memory_evidence_for_event(conn, &id, "local", &start, &end)?;
            day.memory_events.push(event);
        }
    }
    Ok(())
}
