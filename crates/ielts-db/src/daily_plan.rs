//! One local-day plan. Only deliberate check-ins set done; actual completions
//! are derived from surviving submissions, including after restore or deletion.
use crate::{
    agent_thread::{create_study_plan_item_inner, stored_plan_items},
    learner::canonical_reading_skill_key,
    weekly_report::skills::next_week_plan::{ranked_needs, skill_label},
    DbError, DbResult, WeeklyWindow,
};
use chrono::{DateTime, Utc};
use ielts_domain::{CreateStudyPlanItemCommand as NewItem, SkillReviewNeedsQuery, StudyPlanItem};
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Read,
    Today,
    Add {
        activity: String,
        title: String,
        minutes: u32,
    },
    Edit {
        id: String,
        activity: String,
        title: String,
        minutes: u32,
    },
    Remove {
        id: String,
    },
    Check {
        id: String,
        done: bool,
    },
    Launch {
        id: String,
    },
}

fn invalid() -> DbError {
    DbError::Validation("任务已变化，请刷新后重试".into())
}
fn root(key: &str) -> String {
    key.split('.').take(2).collect::<Vec<_>>().join(".")
}

fn suggestions(conn: &Connection) -> DbResult<Vec<NewItem>> {
    if !crate::background_jobs::automatic_learning_enabled(conn)? {
        return Ok(vec![]);
    }
    let snapshot =
        crate::learner::skill_review_needs_snapshot(conn, &SkillReviewNeedsQuery::default())?;
    let mut seen = HashSet::new();
    let needs = ranked_needs(&snapshot.needs);
    if needs.is_empty() {
        return Ok(vec![]);
    }
    let memories = crate::weekly_pack::active_memories(conn, "local")?;
    let prior = crate::previous_weekly_digest(conn, "local", Utc::now())?.unwrap_or(Value::Null);
    let mut ranked = Vec::new();
    for need in needs {
        let key = root(&need.skill_key);
        let Some((activity, subject)) = key.split_once('.') else {
            continue;
        };
        if !matches!(activity, "reading" | "writing") || skill_label(&key).contains("其他") {
            continue;
        }
        let advice = prior["nextSteps"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["target"]["key"] == key || s["target"]["key"] == subject)
            .and_then(|s| s["text"].as_str())
            .filter(|s| !s.trim().is_empty());
        let memory = memories.iter().find(|m| {
            m.scope == format!("activity:{activity}")
                && m.improvement_state != "improved"
                && m.canonical_key.contains(subject)
        });
        let why = if let Some(note) = advice {
            format!("周记建议 · {}", note.chars().take(100).collect::<String>())
        } else if memory.is_some() {
            format!(
                "长期记忆中有{}的记录，换一份材料检验是否掌握。",
                skill_label(&key)
            )
        } else {
            format!(
                "已有 {} 条练习证据，检查这项技能能否稳定发挥。",
                need.evidence_count
            )
        };
        let writing = activity == "writing";
        let probe = json!({"skillKey":key,"probeKind":if writing {"writing_rewrite"} else {"novel_item"},
            "avoidAssetIds":if writing {vec![]} else {need.avoid_asset_ids.iter().take(32).collect::<Vec<_>>()},
            "reasonCodes":need.reason_codes});
        ranked.push((
            advice.is_none(),
            memory.is_none(),
            if writing { "writing".to_string() } else { key },
            NewItem {
                skill_probe: probe.to_string(),
                why_text: why,
                estimated_minutes: 15,
            },
        ));
    }
    ranked.sort_by_key(|v| (v.0, v.1));
    Ok(ranked
        .into_iter()
        .filter(|v| seen.insert(v.2.clone()))
        .take(3)
        .map(|v| v.3)
        .collect())
}

fn custom(activity: String, title: String, minutes: u32) -> DbResult<NewItem> {
    if !matches!(
        activity.as_str(),
        "reading" | "listening" | "writing" | "dictation" | "manual"
    ) || title.trim().is_empty()
        || title.chars().count() > 80
        || !(1..=180).contains(&minutes)
    {
        return Err(invalid());
    }
    Ok(NewItem {
        skill_probe: activity,
        why_text: title.trim().into(),
        estimated_minutes: minutes,
    })
}

fn target(item: &StudyPlanItem) -> DbResult<Value> {
    ielts_domain::study_plan_probe_value(&item.skill_probe).map_err(DbError::Validation)
}
fn key(probe: &Value) -> &str {
    probe
        .as_str()
        .or_else(|| probe["skillKey"].as_str())
        .unwrap_or("")
}
fn activity(key: &str) -> &str {
    key.split('.').next().unwrap_or("")
}

pub fn apply(conn: &Connection, day: &str, action: Action) -> DbResult<Value> {
    let now = Utc::now();
    let today = crate::local_day::local_day_of(&now);
    let plan = format!("daily:{day}");
    crate::local_day::day_bounds(day)?;
    if day.len() != 10 || day > today.as_str() {
        return Err(invalid());
    }
    if matches!(action, Action::Read) {
        return view(conn, day, &plan);
    }
    if day != today {
        return Err(invalid());
    }
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM study_plans WHERE id=?1 AND user_id='local')",
        [&plan],
        |r| r.get(0),
    )?;
    let seed = if !exists { suggestions(conn)? } else { vec![] };
    if !exists && seed.is_empty() && matches!(action, Action::Today) {
        return Ok(json!([]));
    }
    let tx = conn.unchecked_transaction()?;
    let stamp = now.to_rfc3339();
    if !exists {
        tx.execute("INSERT INTO study_plans(id,user_id,goal,available_minutes,created_at,updated_at) VALUES(?1,'local',?2,0,?3,?3)",params![plan,format!("{day} 今日学习"),stamp])?;
        for item in seed {
            create_study_plan_item_inner(&tx, &plan, &item, &stamp)?;
        }
    }
    let changed = match action {
        Action::Read | Action::Today => false,
        Action::Launch { id } => {
            let items = stored_plan_items(&tx, &plan)?;
            let item = items.iter().find(|i| i.id == id).ok_or_else(invalid)?;
            return launch(&tx, &target(item)?);
        }
        Action::Add {
            activity,
            title,
            minutes,
        } => {
            let count: i64 = tx.query_row(
                "SELECT count(*) FROM study_plan_items WHERE plan_id=?1",
                [&plan],
                |r| r.get(0),
            )?;
            if count >= 64 {
                return Err(invalid());
            }
            create_study_plan_item_inner(&tx, &plan, &custom(activity, title, minutes)?, &stamp)?;
            true
        }
        Action::Edit {
            id,
            activity,
            title,
            minutes,
        } => {
            let item = custom(activity, title, minutes)?;
            // A changed goal starts a new observation interval, without the agent's hypothesis.
            require_one(tx.execute("UPDATE study_plan_items SET skill_probe=?1,why_text=?2,estimated_minutes=?3,created_at=?4,done=0 WHERE id=?5 AND plan_id=?6",params![item.skill_probe,item.why_text,item.estimated_minutes,stamp,id,plan])?)?
        }
        Action::Remove { id } => crate::safety::with_delete_gate(&tx, || {
            require_one(tx.execute(
                "DELETE FROM study_plan_items WHERE id=?1 AND plan_id=?2",
                params![id, plan],
            )?)
        })?,
        Action::Check { id, done } => require_one(tx.execute(
            "UPDATE study_plan_items SET done=?1 WHERE id=?2 AND plan_id=?3",
            params![done, id, plan],
        )?)?,
    };
    if changed || !exists {
        tx.execute("UPDATE study_plans SET updated_at=?1,available_minutes=(SELECT coalesce(sum(estimated_minutes),0) FROM study_plan_items WHERE plan_id=?2) WHERE id=?2",params![stamp,plan])?;
    }
    let result = view(&tx, day, &plan)?;
    tx.commit()?;
    Ok(result)
}
fn require_one(n: usize) -> DbResult<bool> {
    if n == 1 {
        Ok(true)
    } else {
        Err(invalid())
    }
}

fn view(conn: &Connection, day: &str, plan: &str) -> DbResult<Value> {
    let items = stored_plan_items(conn, plan)?;
    let results = matches(conn, day, &items)?;
    let mut rows = Vec::new();
    for item in items {
        let probe = target(&item)?;
        let skill = key(&probe);
        let auto = probe.is_object();
        let result = results.get(&item.id);
        rows.push(
            json!({"id":item.id,"activity":activity(skill),"skill":skill,
            "title":if auto{skill_label(skill)}else{item.why_text.clone()},
            "why":auto.then_some(item.why_text),"minutes":item.estimated_minutes,
            "manual":item.done,"result":result,"done":item.done || result.is_some()}),
        );
    }
    Ok(Value::Array(rows))
}

fn launch(conn: &Connection, probe: &Value) -> DbResult<Value> {
    let skill = key(probe);
    let subject = activity(skill);
    if !matches!(subject, "reading" | "listening") {
        return Ok(Value::Null);
    }
    use ielts_domain::domain::Activity;
    let tag =
        crate::reading::question_kinds::library_tag(skill.strip_prefix("reading.").unwrap_or(""));
    let mut stmt=conn.prepare("SELECT p.id FROM practice_assets p WHERE p.activity=?1 AND p.pdf_only=0 AND p.content_ref IS NOT NULL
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
        if probe.is_string() {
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

fn instant(raw: &str) -> DbResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .map(|v| v.with_timezone(&Utc))
        .map_err(|_| invalid())
}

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
    at: String,
    repeated: bool,
    band: Option<f64>,
    scores: HashMap<String, SkillScore>,
}

fn submissions(conn: &Connection, day: &str) -> DbResult<Vec<Submission>> {
    let (start, end) = crate::local_day::day_bounds(day)?;
    let mut stmt=conn.prepare("SELECT a.id,a.activity,a.asset_id,a.submitted_at,a.score_value,
        EXISTS(SELECT 1 FROM attempts p WHERE p.asset_id=a.asset_id AND p.id<>a.id AND julianday(p.submitted_at)<julianday(a.submitted_at))
        FROM attempts a WHERE julianday(a.submitted_at)>=julianday(?1) AND julianday(a.submitted_at)<julianday(?2)
        AND ((a.activity IN ('reading','listening') AND a.status='completed') OR
        (a.activity='writing' AND a.status NOT IN ('draft','active') AND trim(a.content_text)<>'')) ORDER BY julianday(a.submitted_at),a.id")?;
    let mut attempts = stmt
        .query_map(params![start, end], |r| {
            Ok(Submission {
                id: r.get(0)?,
                activity: r.get(1)?,
                asset: r.get(2)?,
                at: r.get(3)?,
                band: r.get(4)?,
                repeated: r.get(5)?,
                scores: HashMap::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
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
    let mut dictation=conn.prepare("SELECT coalesce(session_id,id),min(answered_at),sum(grade=3),count(*) FROM vocabulary_answer_log
        WHERE answer_mode='dictation' AND practice_mode='dictation' AND skipped=0
        AND julianday(answered_at)>=julianday(?1) AND julianday(answered_at)<julianday(?2)
        GROUP BY coalesce(session_id,id) ORDER BY julianday(min(answered_at)),1")?;
    let sessions = dictation.query_map(params![start, end], |r| {
        Ok(Submission {
            id: r.get(0)?,
            at: r.get(1)?,
            activity: "dictation".into(),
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
        })
    })?;
    for session in sessions {
        attempts.push(session?)
    }
    Ok(attempts)
}

fn outcome(probe: &Value, submission: &Submission) -> Option<Value> {
    let skill = key(probe);
    if activity(skill) != submission.activity {
        return None;
    }
    if submission.activity == "writing" {
        return Some(json!({"band":submission.band}));
    }
    let score = if probe.is_object() {
        let asset = submission.asset.as_ref()?;
        if submission.repeated
            || probe["avoidAssetIds"]
                .as_array()?
                .iter()
                .any(|a| a == asset)
        {
            return None;
        }
        *submission.scores.get(skill)?
    } else {
        let mut overall = SkillScore::default();
        for part in submission.scores.values() {
            overall.answered |= part.answered;
            overall.correct += part.correct;
            overall.total += part.total;
        }
        overall
    };
    score
        .answered
        .then(|| json!({"correct":score.correct,"total":score.total}))
}

pub(crate) fn matches(
    conn: &Connection,
    day: &str,
    items: &[StudyPlanItem],
) -> DbResult<HashMap<String, Value>> {
    let mut results = HashMap::new();
    if items.iter().all(|i| i.done) {
        return Ok(results);
    }
    let mut pending = items
        .iter()
        .filter(|i| !i.done)
        .map(|i| Ok((&i.id, instant(&i.created_at)?, target(i)?)))
        .collect::<DbResult<Vec<_>>>()?;
    pending.sort_by_key(|(_, _, p)| p.is_string());
    for submission in submissions(conn, day)? {
        let time = instant(&submission.at)?;
        let hit = pending
            .iter()
            .enumerate()
            .find_map(|(idx, (_, created, probe))| {
                if time <= *created {
                    return None;
                }
                outcome(probe, &submission).map(|result| (idx, result))
            });
        if let Some((idx, mut result)) = hit {
            let (id, _, _) = pending.remove(idx);
            result["at"] = json!(submission.at);
            result["attemptId"] = json!(submission.id);
            result["assetId"] = json!(submission.asset);
            results.insert(id.clone(), result);
        }
    }
    Ok(results)
}

/// Only host-generated probes are candidates for verification. Task IDs and
/// checkboxes never join the host's allow-list of memory evidence.
pub fn weekly_checks(conn: &Connection, window: &WeeklyWindow) -> DbResult<Vec<Value>> {
    let mut stmt=conn.prepare("SELECT id FROM study_plans WHERE user_id='local' AND id BETWEEN ?1 AND ?2 ORDER BY id DESC LIMIT 29")?;
    let from = format!("daily:{}", crate::local_day::local_day_of(&window.start));
    let to = format!("daily:{}", window.anchor_day());
    let ids = stmt.query_map(params![from, to], |r| r.get::<_, String>(0))?;
    let mut checks = vec![];
    for id in ids {
        let plan = id?;
        let Some(day) = plan.strip_prefix("daily:") else {
            continue;
        };
        let items = stored_plan_items(conn, &plan)?;
        if !items.iter().any(|i| i.skill_probe.starts_with('{')) {
            continue;
        }
        let outcomes = matches(conn, day, &items)?;
        for item in items.iter().filter(|i| i.skill_probe.starts_with('{')) {
            if checks.len() >= 12 {
                return Ok(checks);
            }
            let probe = target(item)?;
            let skill = key(&probe);
            if skill_label(skill).contains("其他") {
                continue;
            }
            let result = outcomes.get(&item.id);
            let time = instant(
                result
                    .and_then(|v| v["at"].as_str())
                    .unwrap_or(&item.created_at),
            )?;
            if time <= window.start || time > window.end {
                continue;
            }
            let mut check = json!({"day":day,"skill":skill,"probe":probe["probeKind"],
                "hypothesis":if activity(skill)=="writing" {"criterion_needs_review"} else {"accuracy_unstable_on_unseen_material"},
                "execution":if item.done{"manual"}else if result.is_some(){"submitted"}else{"unknown"}});
            if let Some(value) = result {
                check["result"] = if activity(skill) == "writing" {
                    json!({"overallBand":value["band"]})
                } else {
                    json!({"correct":value["correct"],"total":value["total"]})
                };
                check["baseline"] = baseline(conn, skill, &item.created_at)?;
            }
            checks.push(check);
        }
    }
    Ok(checks)
}

fn baseline(conn: &Connection, skill: &str, before: &str) -> DbResult<Value> {
    let (count,mean):(i64,Option<f64>)=conn.query_row(
        "SELECT count(*),round(avg(outcome),3) FROM (
           SELECT outcome FROM learner_skill_observations WHERE user_id='local' AND skill_key=?1
           AND julianday(observed_at)<julianday(?2) AND evidence_weight>0 ORDER BY observed_at DESC LIMIT 20)",
        params![skill,before],|r|Ok((r.get(0)?,r.get(1)?)))?;
    Ok(json!({"observations":count,"meanOutcome":mean}))
}

#[cfg(test)]
include!("../../../developer/tests/rust/daily_plan.rs");
