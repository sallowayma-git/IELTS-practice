//! A suite is the presentation unit; child attempts remain the scoring evidence.
use super::*;
use crate::sqlite::{DbError, DbResult};
use ielts_domain::{AttemptStatus, SuiteStatus};
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub fn suite_for_attempt(conn: &Connection, attempt_id: &str) -> DbResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT s.id FROM attempts a JOIN reading_suites s ON s.id=a.suite_id WHERE a.id=?1",
            [attempt_id],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn get_suite_review(conn: &Connection, id: &str) -> DbResult<Value> {
    let snapshot = if conn.is_autocommit() {
        Some(conn.unchecked_transaction()?)
    } else {
        None
    };
    let conn = snapshot.as_deref().unwrap_or(conn);
    let suite = suite_session(conn, id)?;
    let mut offset = 0u32;
    let mut passages = Vec::new();
    for entry in &suite.sequence {
        let detail = entry
            .attempt_id
            .as_ref()
            .and_then(|id| crate::get_history_detail(conn, id).ok());
        let retained = detail
            .as_ref()
            .filter(|d| d.attempt.status == AttemptStatus::Completed && d.attempt.suite_id.as_deref()==Some(id) && d.attempt.asset_id.as_deref()==Some(entry.asset_id.as_str()));
        let frozen = suite
            .workflow
            .as_ref()
            .and_then(|w| w.passages.get(entry.index as usize))
            .filter(|p| p.asset_id == entry.asset_id);
        let expected = retained.and_then(|d| d.submitted_asset_fingerprint.as_ref())
            .or_else(|| frozen.map(|p| &p.fingerprint));
        // Even the display order must come from the version used for this
        // attempt. Otherwise a new answer key could renumber old answers.
        let loaded = expected.and_then(|fingerprint| {
            super::suite_workflow::load_suite_payload(conn, &entry.asset_id).ok()
                .filter(|p| &p.asset.fingerprint == fingerprint)
        });
        let mut display = BTreeMap::new();
        if let Some(manifest) = frozen {
            display = manifest.display_map.clone();
            offset += manifest.question_count;
        } else if let Some(detail) = retained {
            let mut answers: Vec<_> = detail.attempt.answers.iter().collect();
            let order = loaded
                .as_ref()
                .and_then(|p| p.payload["questionOrder"].as_array());
            answers.sort_by_key(|a| {
                order
                    .and_then(|o| o.iter().position(|v| v.as_str() == Some(&a.question_id)))
                    .unwrap_or_else(|| {
                        a.question_id
                            .trim_start_matches('q')
                            .parse()
                            .unwrap_or(usize::MAX)
                    })
            });
            for answer in answers {
                let first = offset + 1;
                offset += (answer.weight as u32).max(1);
                display.insert(
                    answer.question_id.clone(),
                    if first == offset {
                        first.to_string()
                    } else {
                        format!("{first}–{offset}")
                    },
                );
            }
        }
        let available = loaded.is_some();
        passages.push(json!({"entry":entry,"detail":retained,"displayMap":display,"resourceAvailable":available,
            "resourceMessage":if available {""} else {"原题资源缺失、版本已变化或旧版本无法验证；已保留成绩与作答。"}}));
    }
    let can_ai_review = supports_suite_ai(conn, &suite)?;
    Ok(json!({"suite":suite,"passages":passages,"canAiReview":can_ai_review}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RestartSuiteCommand {
    pub suite_id: String,
    pub flow_mode: String,
    pub idempotency_key: String,
}

/// A retry after a lost reply must not require the source to be online again.
pub fn restarted_suite(conn: &Connection, cmd: &RestartSuiteCommand) -> DbResult<Option<ReadingSuiteSession>> {
    let id: Option<String> = conn.query_row(
        "SELECT entity_id FROM mode_idempotency WHERE scope='suite.create' AND idempotency_key=?1",
        [&cmd.idempotency_key], |r| r.get(0),
    ).optional()?;
    let Some(id) = id else { return Ok(None) };
    let prior = suite_session(conn, &id)?;
    let parent = prior.workflow.as_ref().and_then(|w| w.parent_suite_id.as_ref());
    if parent != Some(&cmd.suite_id)
        || serde_json::to_value(prior.flow_mode).unwrap_or_default().as_str() != Some(cmd.flow_mode.as_str())
    {
        return Err(DbError::Validation("重做标识与原套题不匹配".into()));
    }
    Ok(Some(prior))
}

pub fn restart_suite(
    conn: &Connection,
    cmd: &RestartSuiteCommand,
) -> DbResult<ReadingSuiteSession> {
    let tx = conn.unchecked_transaction()?;
    let conn = &tx;
    let source = suite_session(conn, &cmd.suite_id)?;
    if source.status != SuiteStatus::Completed {
        return Err(DbError::Validation("完成整套后才能重做".into()));
    }
    if let Some(prior) = restarted_suite(conn, cmd)? {
        return Ok(prior);
    }
    let review = get_suite_review(conn, &cmd.suite_id)?;
    if review["passages"].as_array().is_none_or(|p| {
        p.len() != suite_parts(source.subject())
            || p.iter()
                .any(|p| p["resourceAvailable"] != true || p["detail"].is_null())
    }) {
        return Err(DbError::Validation(
            "原题或作答不完整，不能创建同套重做".into(),
        ));
    }
    let prepared = prepare_suite(
        conn,
        &PrepareSuiteCommand {
            frequency_scope: "all".into(),
            source_scope: "all".into(),
            seed: None,
            sequence: source
                .sequence
                .iter()
                .map(|p| SuiteAssetSeed {
                    asset_id: p.asset_id.clone(),
                    title: None,
                    category: None,
                })
                .collect(),
        },
    )?;
    let mut result = super::suite_workflow::start_suite_in_transaction(
        conn,
        &StartSuiteCommand {
            create: CreateSuiteCommand {
                flow_mode: Some(cmd.flow_mode.clone()),
                frequency_scope: Some("all".into()),
                sequence: prepared.sequence,
                seed: None,
                timer: None,
                idempotency_key: Some(cmd.idempotency_key.clone()),
            },
            selection_mode: "custom".into(),
            source_scope: "all".into(),
            fingerprints: prepared
                .passages
                .iter()
                .map(|p| (p.asset_id.clone(), p.fingerprint.clone()))
                .collect(),
        },
    )?;
    if let Some(workflow) = result.workflow.as_mut() {
        workflow.parent_suite_id = Some(source.session_id);
    }
    super::suite::persist_suite(conn, &result)?;
    tx.commit()?;
    Ok(result)
}

pub fn compare_suites(conn: &Connection, id: &str) -> DbResult<Value> {
    let current = suite_session(conn, id)?;
    use crate::attempts::time::TIMED_SUITES;
    let mut stmt = conn.prepare(&format!(
        "SELECT s.id FROM {TIMED_SUITES} s WHERE s.status='completed'
           AND (SELECT COUNT(*) FROM reading_suite_items i JOIN reading_suite_items j
                ON j.suite_id=?1 AND j.item_index=i.item_index AND j.asset_id=i.asset_id WHERE i.suite_id=s.id)
             = (SELECT COUNT(*) FROM reading_suite_items WHERE suite_id=?1)
         ORDER BY julianday(s.completed_at) DESC,s.id DESC LIMIT 100"
    ))?;
    let ids = stmt
        .query_map([id], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let expected = get_suite_review(conn, id)?;
    let mut matches = Vec::new();
    for candidate in ids {
        let other = suite_session(conn, &candidate)?;
        if !other
            .sequence
            .iter()
            .map(|p| &p.asset_id)
            .eq(current.sequence.iter().map(|p| &p.asset_id))
        {
            continue;
        }
        let detail = get_suite_review(conn, &candidate)?;
        let compatible = other.sequence.iter().enumerate().all(|(i, _)| {
            let a = &detail["passages"][i]["detail"]["attempt"];
            let b = &expected["passages"][i]["detail"]["attempt"];
            a["questionCount"] == b["questionCount"]
                && a["answers"].as_array().map(|v| {
                    v.iter()
                        .map(|a| (&a["questionId"], &a["weight"]))
                        .collect::<Vec<_>>()
                }) == b["answers"].as_array().map(|v| {
                    v.iter()
                        .map(|a| (&a["questionId"], &a["weight"]))
                        .collect::<Vec<_>>()
                })
        });
        // Fingerprints are independent of whether the current resource exists.
        let fingerprints = |suite: &ReadingSuiteSession| -> DbResult<Vec<Option<String>>> {
            suite
                .sequence
                .iter()
                .map(|p| match &p.attempt_id {
                    Some(a) => Ok(conn.query_row(
                        "SELECT submitted_asset_fingerprint FROM attempts WHERE id=?1",
                        [a],
                        |r| r.get::<_,Option<String>>(0),
                    ).optional()?.flatten()),
                    None => Ok(None),
                })
                .collect()
        };
        let expected_fingerprints=fingerprints(&current)?;
        if compatible && expected_fingerprints.iter().all(Option::is_some) && fingerprints(&other)? == expected_fingerprints {
            matches.push(json!({"suiteId":other.session_id,"completedAt":other.completed_at,"mode":other.flow_mode,"aggregate":other.aggregate,"passages":other.sequence}));
        }
    }
    Ok(json!({"attempts":matches,"repeatFamiliarityWarning":true}))
}

fn supports_suite_ai(conn: &Connection, suite: &ReadingSuiteSession) -> DbResult<bool> {
    if suite.activity != "reading" || suite.status != SuiteStatus::Completed {
        return Ok(false);
    }
    Ok(conn.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM reading_suite_items i
         LEFT JOIN practice_assets a ON a.id=i.asset_id
         WHERE i.suite_id=?1 AND (a.id IS NULL OR json_extract(a.metadata_json,'$.remoteProvider') IS NOT NULL))",
        [&suite.session_id], |row| row.get(0),
    )?)
}

pub fn suite_ai_review(conn: &Connection, id: &str) -> DbResult<Value> {
    let suite = suite_session(conn, id)?;
    if suite.status != SuiteStatus::Completed {
        return Err(DbError::Validation("整套完成后才能生成 AI 复盘".into()));
    }
    // The evidence builder and its tools read reading passages only.
    if suite.activity != "reading" {
        return Err(DbError::Validation("听力套题暂不支持整套 AI 复盘".into()));
    }
    if !supports_suite_ai(conn, &suite)? {
        return Err(DbError::Validation("含在线题目的套题暂不支持整套 AI 复盘".into()));
    }
    let first = suite
        .sequence
        .first()
        .and_then(|p| p.attempt_id.clone())
        .ok_or_else(|| DbError::Validation("套题作答缺失".into()))?;
    let mut evidence = Vec::new();
    for entry in &suite.sequence {
        let attempt = crate::history::load_attempt(
            conn,
            entry
                .attempt_id
                .as_deref()
                .ok_or_else(|| DbError::Validation("套题子记录缺失".into()))?,
        )?;
        if attempt.status!=AttemptStatus::Completed || attempt.suite_id.as_deref()!=Some(id) || attempt.asset_id.as_deref()!=Some(entry.asset_id.as_str()) {return Err(DbError::Validation("套题子记录身份不一致".into()));}
        evidence.push(json!({"id":attempt.id,"assetId":attempt.asset_id,"answers":attempt.answers,"correct":attempt.correct_count,"total":attempt.question_count,"duration":attempt.duration_ms}));
    }
    let version = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&evidence).map_err(|e| DbError::Message(e.to_string()))?)
    );
    let kind = format!("suite_review.{version}");
    let thread = crate::ensure_coach_thread(
        conn,
        &crate::EnsureCoachThreadCommand {
            thread_id: Some(format!("suite-review-{id}-{version}")),
            attempt_id: Some(first),
            asset_id: None,
            kind,
        },
    )?;
    let messages = crate::list_coach_messages(conn, &thread.id, None, 500)?;
    Ok(json!({"thread":thread,"messages":messages}))
}
