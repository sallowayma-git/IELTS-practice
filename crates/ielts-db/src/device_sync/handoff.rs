//! Portable checkpoints. Never execute a submit command, restore a running
//! timer, attach to somebody else's account or overwrite a terminal attempt.
use super::entities::Spec;
use super::*;
use crate::attempts::timeline;
use crate::modes::{
    load_reading_timer_state, save_reading_timer_state, TimerOwnerScope, TimerState,
};
use rusqlite::params;
use serde_json::json;

fn scope(kind: &str) -> TimerOwnerScope {
    match kind {
        "suite" => TimerOwnerScope::Suite,
        "endless" => TimerOwnerScope::Endless,
        _ => TimerOwnerScope::Attempt,
    }
}
fn asset(c: &Connection, id: &str) -> DbResult<String> {
    c.query_row("SELECT fingerprint FROM practice_assets WHERE id=?1
        AND json_extract(metadata_json,'$.jiufenOwner') IS NULL AND json_extract(metadata_json,'$.idictationTestId') IS NULL",
        [id],|r|r.get(0)).optional()?.filter(|s:&String|!s.is_empty()).ok_or_else(unavailable)
}
fn draft(c: &Connection, id: &str, v: &mut Value) -> DbResult<()> {
    if c.query_row("SELECT EXISTS(SELECT 1 FROM writing_simulations WHERE task1_attempt_id=?1 OR task2_attempt_id=?1)",[id],|r|r.get::<_,bool>(0))?{return Err(invalid())}
    if let Some(a) = v["asset_id"].as_str() {
        let hash = asset(c, a)?;
        if !v["submitted_asset_fingerprint"].is_null() && v["submitted_asset_fingerprint"] != hash {
            return Err(invalid());
        }
        v["fingerprint"] = hash.into();
    }
    if let Some(s) = v["chart_image_snapshot"].as_str() {
        let data = crate::charts::expand(c,s.to_owned())?;
        crate::writing::topics::validate_inline_chart_image(&data)?;
        v["chart_image_snapshot"] = data.into();
    }
    if v["activity"] == "writing" {
        let d = crate::writing::get_writing_draft(c, id)?.ok_or_else(invalid)?;
        v["updated_at"] = d.updated_at.into();
        v["content_text"] = d.content_text.into();
        v["prompt_snapshot"] = json!(d.prompt_snapshot);
    }
    let mut answers = BTreeMap::new();
    for row in ANSWER.read(c, id)? {
        answers.insert(row[answer_col::QUESTION].as_str().ok_or_else(invalid)?.to_owned(), row);
    }
    v["answers"] = json!(answers);
    if v["status"] == "completed" {
        v["events"] = json!(EVENT.read(c, id)?);
    } else if matches!(v["activity"].as_str(), Some("reading" | "listening")) {
        if let Some(mut state) = timeline::read(c, id)? {
            state.editing.retain(|q, edit| edit_matches(v, q, edit));
            if !state.is_empty() {
                v["timelineState"] = json!(state);
            }
        }
    }
    if v["activity"] == "listening" {
        v["position"] = crate::settings::get_setting(c, "listening_draft", id)?
            .map(|r| r.value)
            .unwrap_or_default();
    }
    Ok(())
}

fn edit_matches(v: &Value, question: &str, edit: &timeline::TextEdit) -> bool {
    let raw = &v["answers"][question][answer_col::ANSWER];
    json_field(raw).is_ok_and(|answer| crate::reading::fingerprint_payload(&answer) == edit.current_hash)
}

// Version-one answer rows keep their fixed layout. Older drafts omit this
// whole property, including after a peer without round tracking edited them.
fn timeline_state(v: &Value) -> DbResult<timeline::TimelineState> {
    let Some(raw) = v.get("timelineState") else { return Ok(Default::default()) };
    let state: timeline::TimelineState = serde_json::from_value(raw.clone()).map_err(|_| invalid())?;
    if !matches!(v["activity"].as_str(), Some("reading" | "listening"))
        || !matches!(v["status"].as_str(), Some("draft" | "active"))
        || state.is_empty() || json!(&state) != *raw
        || state.change_count_version.is_some_and(|n| n != timeline::ROUND_VERSION)
        || state.editing.iter().any(|(q, edit)| !edit_matches(v, q, edit))
    {
        return Err(invalid());
    }
    Ok(state)
}

fn passage() -> Spec {
    let s = entities::split("v:draft:x").expect("draft projection").0;
    Spec(
        s.0,
        s.1,
        s.2,
        s.3,
        "mode='suite' AND activity='reading' AND suite_id IS NOT NULL",
    )
}

pub(super) fn extend(c: &Connection, kind: &str, id: &str, v: &mut Value) -> DbResult<()> {
    if kind == "draft" {
        draft(c, id, v)?;
    }
    if kind == "suite" {
        let mut stmt=c.prepare_cached("SELECT item_index,asset_id,attempt_id,status,fingerprint FROM reading_suite_items WHERE suite_id=?1 ORDER BY item_index")?;
        let mut rows = stmt.query([id])?;
        let mut parts = Vec::new();
        while let Some(row) = rows.next()? {
            let asset_id: String = row.get(1)?;
            let hash = asset(c, &asset_id)?;
            let fp: Option<String> = row.get(4)?;
            if fp.as_ref().is_some_and(|s| s != &hash) {
                return Err(invalid());
            }
            let mut child = Value::Null;
            if let Some(attempt) = row.get::<_, Option<String>>(2)? {
                child = passage().one(c, &attempt)?.ok_or_else(invalid)?;
                draft(c, &attempt, &mut child)?;
            }
            parts.push(json!({"index":row.get::<_,i64>(0)?,"asset":asset_id,"hash":hash,"fingerprint":fp,"status":row.get::<_,String>(3)?,"attempt":child}));
        }
        if parts.len() != 3 {
            return Err(invalid());
        }
        v["parts"] = Value::Array(parts);
    }
    if kind == "endless" {
        let pool: Vec<String> =
            serde_json::from_value(json_field(&v["pool_json"])?).map_err(|_| invalid())?;
        v["fingerprints"] = json!(pool
            .iter()
            .map(|a| asset(c, a))
            .collect::<DbResult<Vec<_>>>()?);
    }
    if let Some(mut t) = load_reading_timer_state(c, scope(kind), id)? {
        if t.running {
            if t.limit_seconds.is_some() {
                return Err(invalid());
            }
            let stamp = v["updated_at"]
                .as_str()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .ok_or_else(invalid)?;
            t.pause(stamp.timestamp_millis().max(t.anchor_ms));
        }
        v["timer"] = json!(t);
    }
    Ok(())
}

// Validate embedded arrays before a draft can be held for a later merge.
pub(super) fn validate_rows(kind: &str, id: &str, body: &Value) -> DbResult<()> {
    if kind == "draft" {
        return validate_checkpoint(id, body).map(|_| ());
    }
    if kind != "suite" {
        return Ok(());
    }
    let parts = body["parts"].as_array().filter(|p| p.len() == 3).ok_or_else(invalid)?;
    for child in parts.iter().map(|p| &p["attempt"]).filter(|a| !a.is_null()) {
        validate_checkpoint(child["id"].as_str().ok_or_else(invalid)?, child)?;
    }
    Ok(())
}

fn validate_checkpoint(id: &str, v: &Value) -> DbResult<timeline::TimelineState> {
    let answers = v["answers"].as_object().ok_or_else(invalid)?;
    if v["id"] != id || answers.len() > 500 {
        return Err(invalid());
    }
    for (question, raw) in answers {
        let row = raw.as_array().ok_or_else(invalid)?;
        ANSWER.validate(id, row)?;
        if row[answer_col::QUESTION].as_str() != Some(question.as_str()) {
            return Err(invalid());
        }
        json_field(&row[answer_col::ANSWER])?;
    }
    if v["status"] == "completed" {
        let events = v["events"].as_array().filter(|e| e.len() <= 1000).ok_or_else(invalid)?;
        for raw in events {
            validate_event(id, "reading", &[], raw.as_array().ok_or_else(invalid)?)?;
        }
    }
    timeline_state(v)
}

fn store_attempt(c: &Connection, spec: &Spec, id: &str, v: &Value, replace: bool) -> DbResult<()> {
    let old: Option<(String, String, Option<String>, Option<String>)> = c
        .query_row(
            "SELECT status,activity,asset_id,suite_id FROM attempts WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    if let Some((state, activity, asset_id, suite)) = old {
        if state == "completed" {
            let mut existing = passage().one(c, id)?.ok_or_else(invalid)?;
            draft(c, id, &mut existing)?;
            return if existing == *v {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        if !replace
            || !matches!(state.as_str(), "active" | "draft")
            || v["activity"] != activity
            || json!(asset_id) != v["asset_id"]
            || json!(suite) != v["suite_id"]
        {
            return Err(invalid());
        }
    }
    if v["duration_ms"].as_u64().is_none() {
        return Err(invalid());
    }
    if let Some(a) = v["asset_id"].as_str() {
        if v["fingerprint"] != asset(c, a)? {
            return Err(unavailable());
        }
    }
    if v["activity"] == "writing" {
        let mut local = v.clone();
        local["content_text"] = Value::Null;
        local["prompt_snapshot"] = Value::Null;
        if let Some(s) = v["chart_image_snapshot"].as_str() {
            local["chart_image_snapshot"] = crate::charts::store(c,s)?.into();
        }
        spec.write(c,id,&local,replace)?;
    } else {
        spec.write(c, id, v, replace)?;
    }
    let state = validate_checkpoint(id, v)?;
    if replace {
        crate::safety::with_delete_gate(c, || {
            c.execute("DELETE FROM attempt_answers WHERE attempt_id=?1", [id])?;
            Ok(())
        })?;
    }
    for raw in v["answers"].as_object().ok_or_else(invalid)?.values() {
        ANSWER.insert(c, id, raw.as_array().ok_or_else(invalid)?)?;
    }
    if v["status"] == "completed" {
        for raw in v["events"].as_array().ok_or_else(invalid)? {
            EVENT.insert(c, id, raw.as_array().ok_or_else(invalid)?)?;
        }
        timeline::adopt_submission(c, id)?;
    } else if matches!(v["activity"].as_str(), Some("reading" | "listening")) {
        timeline::write(c, id, state)?;
    }
    if v["activity"] == "writing" {
        let text = v["content_text"].as_str().ok_or_else(invalid)?;
        c.execute("INSERT INTO writing_drafts(attempt_id,content_text,prompt_snapshot,word_count,updated_at)
            VALUES(?1,?2,?3,?4,?5) ON CONFLICT(attempt_id) DO UPDATE SET content_text=excluded.content_text,
            prompt_snapshot=excluded.prompt_snapshot,word_count=excluded.word_count,updated_at=excluded.updated_at,idempotency_key=NULL",
            params![id,text,v["prompt_snapshot"].as_str(),text.split_whitespace().count() as i64,v["updated_at"].as_str()])?;
    }
    if v["activity"] == "listening" && !v["position"].is_null() {
        let pos: crate::listening::attempt::ListeningDraftPosition =
            serde_json::from_value(v["position"].clone()).map_err(|_| invalid())?;
        if !(1..=4).contains(&pos.part) || pos.audio_position_ms > 86_400_000 {
            return Err(invalid());
        }
        crate::settings::upsert_setting(c, "listening_draft", id, &v["position"])?;
    }
    Ok(())
}
pub(super) fn project(
    c: &Connection,
    spec: &Spec,
    id: &str,
    v: &Value,
    replace: bool,
) -> DbResult<()> {
    if spec.0 == "draft" {
        if !matches!(v["status"].as_str(), Some("active" | "draft")) || !v["suite_id"].is_null() {
            return Err(invalid());
        }
        store_attempt(c, spec, id, v, replace)?;
    } else {
        spec.write(c, id, v, replace)?;
    }
    if spec.0 == "suite" {
        let parts = v["parts"]
            .as_array()
            .filter(|a| a.len() == 3)
            .ok_or_else(invalid)?;
        for part in parts {
            let a = part["asset"].as_str().ok_or_else(invalid)?;
            if asset(c, a)? != part["hash"] {
                return Err(unavailable());
            }
            let child = &part["attempt"];
            if let Some(attempt) = child["id"].as_str() {
                if child["suite_id"] != id
                    || child["asset_id"] != a
                    || child["mode"] != "suite"
                    || child["activity"] != "reading"
                {
                    return Err(invalid());
                }
                store_attempt(c, &passage(), attempt, child, replace)?;
            }
            c.execute("INSERT INTO reading_suite_items(suite_id,item_index,asset_id,attempt_id,status,fingerprint)
                VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(suite_id,item_index) DO UPDATE SET
                attempt_id=excluded.attempt_id,status=excluded.status,fingerprint=excluded.fingerprint WHERE asset_id=excluded.asset_id",
                params![id,part["index"].as_i64(),a,child["id"].as_str(),part["status"].as_str(),part["fingerprint"].as_str()])?;
        }
    }
    if !v["timer"].is_null() {
        let t: TimerState = serde_json::from_value(v["timer"].clone()).map_err(|_| invalid())?;
        if t.running
            || t.anchor_ms <= 0
            || t.paused_at_ms.is_none_or(|p| p < t.anchor_ms)
            || t.paused_offset_ms > i64::MAX as u64
        {
            return Err(invalid());
        }
        save_reading_timer_state(c, scope(spec.0), id, &t)?;
    }
    if spec.0 == "suite" {
        crate::modes::suite_session(c, id)?;
    }
    if spec.0 == "endless" {
        crate::modes::endless_session(c, id)?;
    }
    Ok(())
}
