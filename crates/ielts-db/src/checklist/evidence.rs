//! Linking tasks to real submissions, and what that proves.
use std::collections::{BTreeMap, HashMap, HashSet};

use ielts_domain::domain::Activity;

use super::*;
use crate::{learner::canonical_reading_skill_key, WeeklyWindow};

/// Submissions older than this can no longer complete a task.
const LOOKBACK_DAYS: i64 = 30;

#[derive(Default, Clone, Copy)]
struct SkillScore {
    answered: bool,
    correct: u32,
    total: u32,
}

struct Submission {
    id: String,
    activity: String,
    asset: Option<String>,
    at: DateTime<Utc>,
    repeated: bool,
    band: Option<f64>,
    scores: HashMap<String, SkillScore>,
}

/// Submitted work with `start <= time < end`, oldest first.
fn submissions(
    conn: &Connection,
    start: &DateTime<Utc>,
    end: &DateTime<Utc>,
) -> DbResult<Vec<Submission>> {
    let (start, end) = (start.to_rfc3339(), end.to_rfc3339());
    use crate::attempts::time::TIMED_ATTEMPTS;
    let estimate = crate::history::writing_estimate_sql();
    let mut stmt = conn.prepare(&format!(
        "SELECT h.id,h.activity,h.asset_id,h.submitted_at,
                CASE WHEN NOT ({estimate}) THEN h.score_value END,
                EXISTS(SELECT 1 FROM {TIMED_ATTEMPTS} p WHERE p.asset_id=h.asset_id AND p.id<>h.id
                       AND julianday(p.submitted_at)<julianday(h.submitted_at))
         FROM {TIMED_ATTEMPTS} h WHERE julianday(h.submitted_at)>=julianday(?1) AND julianday(h.submitted_at)<julianday(?2)
           AND ((h.activity IN ('reading','listening') AND h.status='completed') OR
                (h.activity='writing' AND h.status NOT IN ('draft','active') AND trim(h.content_text)<>''))
         ORDER BY julianday(h.submitted_at),h.id"
    ))?;
    let mut attempts = Vec::new();
    let mut rows = stmt.query(params![start, end])?;
    while let Some(r) = rows.next()? {
        // SQLite accepts calendar dates as well as instants. Only a known
        // instant can automatically complete a task.
        let Ok(at) = instant(&r.get::<_, String>(3)?) else { continue };
        attempts.push(Submission {
            id: r.get(0)?,
            activity: r.get(1)?,
            asset: r.get(2)?,
            at,
            band: r.get(4)?,
            repeated: r.get(5)?,
            scores: HashMap::new(),
        });
    }
    let mut answers=conn.prepare("SELECT question_kind,answer_json,is_correct FROM attempt_answers WHERE attempt_id=?1 AND weight>0")?;
    for attempt in &mut attempts {
        let mut rows = answers.query([&attempt.id])?;
        while let Some(row) = rows.next()? {
            let answer = serde_json::from_str(&row.get::<_, String>(1)?).unwrap_or(Value::Null);
            let kind =
                canonical_reading_skill_key(&row.get::<_, Option<String>>(0)?.unwrap_or_default());
            let score = attempt.scores.entry(kind).or_default();
            // A graded blank counts toward accuracy but cannot complete a task.
            score.answered |= ielts_domain::dto::answer_value_is_given(&answer);
            if let Some(correct) = row.get::<_, Option<bool>>(2)? {
                score.correct += u32::from(correct);
                score.total += 1;
            }
        }
    }
    // SQLite returns the stamp from the row with the minimum Julian day.
    let mut dictation = conn.prepare(
        "SELECT coalesce(session_id,id), ielts_attempt_time(answered_at) AS stamp,
                sum(grade=3), count(*), min(julianday(ielts_attempt_time(answered_at)))
         FROM vocabulary_answer_log
         WHERE answer_mode='dictation' AND practice_mode='dictation' AND skipped=0
           AND julianday(stamp)>=julianday(?1) AND julianday(stamp)<julianday(?2)
         GROUP BY coalesce(session_id,id) ORDER BY 5,1"
    )?;
    let mut rows = dictation.query(params![start, end])?;
    while let Some(r) = rows.next()? {
        let Ok(at) = instant(&r.get::<_, String>(1)?) else { continue };
        attempts.push(Submission {
            id: r.get(0)?,
            at,
            activity: "vocabulary".into(),
            asset: None,
            band: None,
            repeated: false,
            scores: HashMap::from([(
                "dictation".into(),
                SkillScore {
                    answered: true,
                    correct: r.get(2)?,
                    total: r.get(3)?,
                },
            )]),
        });
    }
    attempts.sort_by_key(|submission| submission.at);
    Ok(attempts)
}

/// What `submission` says about `task`; `None` when it does not match it.
fn outcome(task: &Task, submission: &Submission) -> Option<Value> {
    if task.list_id != submission.activity {
        return None;
    }
    if submission.activity == "writing" {
        return Some(json!({"band": submission.band}));
    }
    let score = match &task.probe {
        Some(probe) => probe_score(probe, task.skill(), submission)?,
        None => overall_score(submission),
    };
    score
        .answered
        .then(|| json!({"correct": score.correct, "total": score.total}))
}

/// A suggestion is checked on material the learner has not seen.
fn probe_score(probe: &Value, skill: &str, submission: &Submission) -> Option<SkillScore> {
    let asset = submission.asset.as_ref()?;
    let avoided = probe["avoidAssetIds"].as_array()?.iter().any(|id| id == asset);
    if submission.repeated || avoided {
        return None;
    }
    submission.scores.get(skill).copied()
}

fn overall_score(submission: &Submission) -> SkillScore {
    let mut overall = SkillScore::default();
    for part in submission.scores.values() {
        overall.answered |= part.answered;
        overall.correct += part.correct;
        overall.total += part.total;
    }
    overall
}

/// In v9 only manual check-ins had a stored flag. Replay each daily plan
/// against its own local day, including dates outside the live lookback.
pub(crate) fn restore_daily_receipts(conn: &Connection) -> DbResult<()> {
    let tasks = select_tasks(conn, "t.status='open' AND t.armed_at IS NOT NULL", [])?;
    let mut days = BTreeMap::<String, Vec<_>>::new();
    for task in tasks {
        let day = task.due_date.clone().ok_or_else(invalid)?;
        let armed = instant(task.armed_at.as_deref().ok_or_else(invalid)?)?;
        days.entry(day).or_default().push((armed, task));
    }
    let mut used = HashSet::new();
    for (day, mut pending) in days {
        let (from, to) = crate::local_day::day_bounds(&day)?;
        pending.sort_by_key(|(_, task)| task.probe.is_none());
        for submission in submissions(conn, &instant(&from)?, &instant(&to)?)? {
            let hit = pending.iter().position(|(armed, task)| {
                submission.at > *armed && outcome(task, &submission).is_some()
            });
            let Some(index) = hit else { continue };
            // A dictation session can span midnight, but has only one receipt.
            if used.insert(submission.id.clone()) {
                let (_, task) = pending.remove(index);
                tasks::complete(conn, &task, &submission.at, Some(&submission.id))?;
            }
        }
    }
    // Unfinished past plans stay editable, without claiming later work.
    conn.execute(
        "UPDATE checklist_tasks SET armed_at=NULL
         WHERE status='open' AND origin='user' AND due_date<?1 AND armed_at IS NOT NULL",
        [local_day(&Utc::now())],
    )?;
    Ok(())
}

/// Not before its day; a suggestion only on its day.
fn counts_on(task: &Task, day: &str) -> bool {
    match task.due_date.as_deref() {
        Some(due) if task.origin == Origin::Rule => due == day,
        Some(due) => due <= day,
        None => true,
    }
}

fn pending_tasks(conn: &Connection, floor: &DateTime<Utc>) -> DbResult<Vec<(DateTime<Utc>, Task)>> {
    let mut pending = select_tasks(
        conn,
        "t.status='open' AND t.armed_at IS NOT NULL
         AND t.list_id IN ('reading','listening','writing','vocabulary')
         AND (t.origin<>'rule' OR t.due_date IS NULL OR t.due_date>=?1)",
        [local_day(floor)],
    )?
    .into_iter()
    .map(|task| Ok((instant(task.armed_at.as_deref().unwrap_or_default())?, task)))
    .collect::<DbResult<Vec<_>>>()?;
    pending.sort_by_key(|(_, task)| {
        (task.probe.is_none(), task.due_date.is_none(), task.due_date.clone())
    });
    Ok(pending)
}

/// Close armed tasks whose practice has been submitted: one submission, one
/// task, suggestions first.
pub(super) fn reconcile(conn: &Connection, now: &DateTime<Utc>) -> DbResult<()> {
    let floor = *now - Duration::days(LOOKBACK_DAYS);
    let mut pending = pending_tasks(conn, &floor)?;
    let Some(first) = pending.iter().map(|(armed, _)| *armed).min() else {
        return Ok(());
    };
    let used = used_receipts(conn)?;
    let until = *now + Duration::days(1);
    for submission in submissions(conn, &first.max(floor), &until)? {
        if used.contains(&submission.id) {
            continue;
        }
        let day = local_day(&submission.at);
        let hit = pending.iter().position(|(armed, task)| {
            submission.at > *armed && counts_on(task, &day) && outcome(task, &submission).is_some()
        });
        let Some(index) = hit else { continue };
        let task = &pending[index].1;
        let next = tasks::complete(conn, task, &submission.at, Some(&submission.id))?;
        if next.is_some() {
            // Advancing a cycle can reopen children with a new lower bound.
            pending = pending_tasks(conn, &floor)?;
        } else {
            let (_, closed) = pending.remove(index);
            pending.retain(|(_, t)| t.parent_id.as_ref() != Some(&closed.id));
        }
    }
    Ok(())
}

fn used_receipts(conn: &Connection) -> DbResult<HashSet<String>> {
    let mut stmt =
        conn.prepare("SELECT receipt_id FROM checklist_tasks WHERE receipt_id IS NOT NULL")?;
    let ids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(ids)
}

/// The live result behind each automatically completed task. A task whose
/// submission was deleted has no entry.
pub(super) fn receipts(conn: &Connection, tasks: &[Task]) -> DbResult<HashMap<String, Value>> {
    let linked: Vec<&Task> = tasks.iter().filter(|task| task.receipt_id.is_some()).collect();
    let times = linked
        .iter()
        .map(|task| instant(task.closed_at.as_deref().unwrap_or_default()))
        .collect::<DbResult<Vec<_>>>()?;
    let (Some(first), Some(last)) = (times.iter().min(), times.iter().max()) else {
        return Ok(HashMap::new());
    };
    let margin = Duration::seconds(1);
    let work = submissions(conn, &(*first - margin), &(*last + margin))?;
    let result = |task: &Task| {
        let submission = work.iter().find(|work| Some(&work.id) == task.receipt_id.as_ref())?;
        let mut result = outcome(task, submission)?;
        result["attemptId"] = json!(submission.id);
        result["assetId"] = json!(submission.asset);
        Some((task.id.clone(), result))
    };
    Ok(linked.into_iter().filter_map(result).collect())
}

/// The next unseen exercise for a task, or null when its category has no such
/// library. Starting from the task is what binds later submissions to it.
pub(super) fn launch(conn: &Connection, task: &Task, now: &DateTime<Utc>) -> DbResult<Value> {
    if !task.is_open() {
        return Err(invalid());
    }
    conn.execute(
        "UPDATE checklist_tasks SET armed_at=coalesce(armed_at, ?1) WHERE id=?2",
        params![now.to_rfc3339(), task.id],
    )?;
    let skill = task.skill();
    let subject = task.list_id.as_str();
    let probe = task.probe.clone().unwrap_or(Value::Null);
    if !matches!(subject, "reading" | "listening") {
        return Ok(Value::Null);
    }
    let tag =
        crate::reading::question_kinds::library_tag(skill.strip_prefix("reading.").unwrap_or(""));
    let mut stmt=conn.prepare("SELECT p.id FROM practice_assets p WHERE p.activity=?1 AND p.pdf_only=0 AND p.content_ref IS NOT NULL AND p.id NOT LIKE 'idictation-listening-preview-%'
        AND NOT EXISTS(SELECT 1 FROM attempts a WHERE a.asset_id=p.id AND a.submitted_at IS NOT NULL)
        AND NOT EXISTS(SELECT 1 FROM json_each(?2,'$.avoidAssetIds') WHERE value=p.id)
        ORDER BY CASE WHEN ?3 IS NOT NULL AND EXISTS(SELECT 1 FROM json_each(p.question_kinds_json) WHERE value=?3) THEN 0 ELSE 1 END,p.id LIMIT 40")?;
    let ids = stmt.query_map(params![subject, probe.to_string(), tag], |r| {
        r.get::<_, String>(0)
    })?;
    for id in ids {
        let id = id?;
        let Ok(payload) = crate::reading::load_practice_asset_payload_for_activity(
            conn,
            &id,
            if subject == "reading" {
                Activity::Reading
            } else {
                Activity::Listening
            },
        ) else {
            continue;
        };
        if probe.is_null() {
            return Ok(json!(id));
        }
        if crate::reading::load_kinds(&payload.payload)
            .values()
            .filter_map(Value::as_str)
            .any(|kind| canonical_reading_skill_key(kind) == skill)
        {
            return Ok(json!(id));
        }
    }
    Ok(Value::Null)
}

/// What the week's suggestions showed. Only rule-made probes are candidates;
/// task ids, titles and check marks never become memory evidence.
pub fn weekly_checks(conn: &Connection, window: &WeeklyWindow) -> DbResult<Vec<Value>> {
    let tx = conn.unchecked_transaction()?;
    reconcile(&tx, &Utc::now())?;
    tx.commit()?;
    let mut tasks = select_tasks(
        conn,
        "t.skill_probe IS NOT NULL AND t.due_date BETWEEN ?1 AND ?2",
        params![local_day(&window.start), window.anchor_day()],
    )?;
    tasks.sort_by(|a, b| b.due_date.cmp(&a.due_date));
    let results = receipts(conn, &tasks)?;
    let mut checks = vec![];
    for task in &tasks {
        let skill = task.skill();
        let result = results.get(&task.id);
        let closed_at = task.closed_at.as_deref().filter(|_| result.is_some());
        let at = instant(closed_at.unwrap_or(&task.created_at))?;
        if skill_label(skill).contains("其他") || at <= window.start || at > window.end {
            continue;
        }
        let writing = task.list_id == "writing";
        let execution = match result {
            Some(_) => "submitted",
            None if task.status == "done" && task.receipt_id.is_none() => "manual",
            None => "unknown",
        };
        let mut check = json!({"day": task.due_date, "skill": skill,
            "probe": task.probe.as_ref().map(|probe| &probe["probeKind"]),
            "hypothesis": if writing {"criterion_needs_review"} else {"accuracy_unstable_on_unseen_material"},
            "execution": execution});
        // A submitted essay completes the task even without an eligible band.
        if let Some(value) = result.filter(|value| !writing || value["band"].is_number()) {
            check["result"] = if writing {
                json!({"overallBand": value["band"]})
            } else {
                json!({"correct": value["correct"], "total": value["total"]})
            };
            check["baseline"] = baseline(conn, skill, &task.created_at)?;
        }
        checks.push(check);
        if checks.len() == 12 {
            break;
        }
    }
    Ok(checks)
}

fn baseline(conn: &Connection, skill: &str, before: &str) -> DbResult<Value> {
    use crate::attempts::time::TIMED_SKILLS;
    let (count, mean): (i64, Option<f64>) = conn.query_row(
        &format!("SELECT count(*),round(avg(outcome),3) FROM (
           SELECT outcome FROM {TIMED_SKILLS} WHERE user_id='local' AND skill_key=?1
           AND julianday(observed_at)<julianday(?2) AND evidence_weight>0 ORDER BY julianday(observed_at) DESC LIMIT 20)"),
        params![skill,before],|r|Ok((r.get(0)?,r.get(1)?)))?;
    Ok(json!({"observations":count,"meanOutcome":mean}))
}
