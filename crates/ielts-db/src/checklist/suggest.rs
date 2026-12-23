//! The day's suggestions: local rules over practice evidence, no model call.
use std::collections::HashSet;

use ielts_domain::SkillReviewNeedsQuery;

use super::*;
use crate::weekly_report::skills::next_week_plan::ranked_needs;

const NAMESPACE: &str = "checklist";
const SEEDED_DAY: &str = "seeded_day";

/// Today's suggestions, unless they were added already. Runs outside the write
/// transaction: refreshing the learner model opens its own.
pub(super) fn due(conn: &Connection, now: &DateTime<Utc>) -> DbResult<Vec<NewTask>> {
    let seeded = crate::get_setting(conn, NAMESPACE, SEEDED_DAY)?;
    if seeded.is_some_and(|entry| entry.value == local_day(now).as_str()) {
        return Ok(vec![]);
    }
    suggestions(conn)
}

/// Add the day's suggestions. The marker, not the rows, records that it
/// happened, so a suggestion the learner removed does not come back.
pub(super) fn plant(conn: &Connection, tasks: Vec<NewTask>, now: &DateTime<Utc>) -> DbResult<()> {
    let today = local_day(now);
    if tasks.is_empty() {
        return Ok(());
    }
    // A suggestion moved to a later day still stands for its skill.
    let planned: HashSet<String> = select_tasks(
        conn,
        "t.status='open' AND t.origin='rule' AND t.due_date>=?1",
        [&today],
    )?
    .iter()
    .map(|task| task.skill().to_string())
    .collect();
    let mut remaining = tasks::available_slots(conn, &today)?;
    for mut task in tasks {
        if remaining == 0 {
            break;
        }
        let skill = task.probe.as_ref().and_then(|probe| probe["skillKey"].as_str());
        if skill.is_some_and(|skill| planned.contains(skill)) {
            continue;
        }
        task.due_date = Some(today.clone());
        tasks::add(conn, task, Origin::Rule, now)?;
        remaining -= 1;
    }
    crate::upsert_setting(conn, NAMESPACE, SEEDED_DAY, &json!(today))?;
    Ok(())
}

fn root(key: &str) -> String {
    key.split('.').take(2).collect::<Vec<_>>().join(".")
}

fn suggestions(conn: &Connection) -> DbResult<Vec<NewTask>> {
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
    let memories = crate::weekly_pack::active_memories(conn, "local", None)?;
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
            if writing { "writing".to_string() } else { key.clone() },
            NewTask {
                list_id: Some(activity.into()),
                minutes: Some(15),
                auto_check: true,
                probe: Some(probe),
                why: Some(why),
                ..NewTask::default()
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
