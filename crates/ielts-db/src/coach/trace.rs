//! Host-owned Coach invocations retain local requests or remote-material digests.
//! Terminal run status disambiguates an interrupted invocation; never invent a response.
use super::{
    append_coach_message_in_transaction, AppendCoachMessageCommand, CoachMessage,
};
use crate::{begin_agent_run, BeginAgentRunCommand, DbError, DbResult};
use ielts_domain::{estimate_tokens, rendered_hash, AgentRunKind, CoachFollowupType, CoachStrategyId};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

/// Strategy recorded when the model names none, or one outside the catalog.
const FALLBACK_COACH_STRATEGY: CoachStrategyId = CoachStrategyId::EvidenceFirstV1;

/// The strategy the model reported in `"strategy"`, validated against the six
/// catalog ids. Anything else is the fallback: the answer is still recorded.
fn reported_strategy(payload: &Value) -> CoachStrategyId {
    payload["strategy"]
        .as_str()
        .and_then(|id| CoachStrategyId::parse(id.trim()))
        .unwrap_or(FALLBACK_COACH_STRATEGY)
}

/// The follow-up intent that goes with a strategy.
fn followup_for(strategy: CoachStrategyId) -> CoachFollowupType {
    match strategy {
        CoachStrategyId::EvidenceFirstV1 => CoachFollowupType::Explain,
        CoachStrategyId::ExampleFirstV1 => CoachFollowupType::Example,
        CoachStrategyId::StepByStepV1 => CoachFollowupType::StepByStep,
        CoachStrategyId::ContrastiveV1 => CoachFollowupType::Contrast,
        CoachStrategyId::SocraticPromptV1 => CoachFollowupType::SocraticPrompt,
        CoachStrategyId::ConciseDirectV1 => CoachFollowupType::ConciseDirect,
    }
}

const TASK_INSTRUCTIONS_OPEN: &str = "Task instructions (this turn only):\n";
const TASK_INSTRUCTIONS_CLOSE: &str = "\n\nQuestion:\n";

/// A copy of the request with every task-instructions block reduced to its
/// length. The hidden template is per-call: the stored trace must not keep it.
pub(crate) fn redact_task_instructions(request: &Value) -> Value {
    match request {
        Value::String(text) => Value::String(redact_text(text)),
        Value::Array(items) => Value::Array(items.iter().map(redact_task_instructions).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(key, value)| (key.clone(), redact_task_instructions(value))).collect()),
        other => other.clone(),
    }
}

fn redact_text(text: &str) -> String {
    let Some(start) = text.find(TASK_INSTRUCTIONS_OPEN) else { return text.to_owned() };
    let body = start + TASK_INSTRUCTIONS_OPEN.len();
    let end = text[body..].rfind(TASK_INSTRUCTIONS_CLOSE).map_or(text.len(), |at| body + at);
    format!("{}[task instructions: {} chars]{}", &text[..start], text[body..end].chars().count(), &text[end..])
}

pub fn begin_coach_trace(
    conn: &Connection,
    thread_id: &str,
    user_message_id: &str,
    request: &Value,
    provider: &str,
    model: &str,
    budget: u32,
) -> DbResult<String> {
    let tx = conn.unchecked_transaction()?;
    crate::ensure_coach_memories_current(&tx, &crate::coach_request_memory_ids(request))?;
    let known: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM coach_messages WHERE id=?1 AND thread_id=?2 AND role='user' AND status='completed')",
        params![user_message_id, thread_id], |row| row.get(0))?;
    if !known {
        return Err(DbError::Validation(
            "coach trace requires its persisted user message".into(),
        ));
    }
    // The thread's frozen learner profile is part of the request; its memory
    // ids are the host-owned record of which memories this run used.
    let memory_ids = super::frozen_profile_memory_ids(&tx, thread_id)?;
    // Budget and `used` measure what is actually sent (the raw request); the
    // stored text and its hash are of the redacted copy.
    let raw = request.to_string();
    let rendered = redact_task_instructions(request).to_string();
    let transient: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM coach_threads t LEFT JOIN attempts p ON p.id=t.attempt_id JOIN practice_assets a ON a.id=COALESCE(t.asset_id,p.asset_id) WHERE t.id=?1 AND json_extract(a.metadata_json,'$.remoteProvider')='jiufen')",
        [thread_id], |row|row.get(0))?;
    let used = estimate_tokens(&raw);
    if used > budget {
        return Err(DbError::Validation(
            "serialized coach snapshot exceeds budget".into(),
        ));
    }
    let id = format!("coach-run-{}", uuid::Uuid::new_v4());
    let snapshot = format!("context-{id}");
    let invocation = format!("invoke-{id}");
    // NOTE: this hash is of the redacted request, not of the bytes sent to the provider.
    let hash = rendered_hash(&rendered);
    let stored_rendered = if transient {
        json!({"storage":"remote_evidence_digest","requestHash":hash,"usedTokens":used,
            "threadId":thread_id,"userMessageId":user_message_id}).to_string()
    } else { rendered.clone() };
    // Only a transient request is replaced by a digest; otherwise the stored
    // text is the rendered text and its hash is `hash`.
    let stored_hash = if transient { rendered_hash(&stored_rendered) } else { hash.clone() };
    let now = chrono::Utc::now().to_rfc3339();
    begin_agent_run(
        &tx,
        &BeginAgentRunCommand {
            id: id.clone(),
            provider_id: provider.into(),
            model: model.into(),
            run_kind: AgentRunKind::Coach,
        },
    )?;
    // The strategy is the model's choice inside the answer: it is recorded on
    // completion, not planned here.
    let plan = json!({"kind":"canonical_coach", "threadId":thread_id, "userMessageId":user_message_id, "invocationId":invocation});
    tx.execute("INSERT INTO agent_context_snapshots (id,run_id,planner_version,scope,query_plan_json,token_budget,used_tokens,rendered_context,content_hash,created_at)
        VALUES (?1,?2,'canonical-coach-v1',?3,?4,?5,?6,?7,?8,?9)",
        params![snapshot,id,format!("coach:{thread_id}"),plan.to_string(),budget,used,stored_rendered,stored_hash,now])?;
    tx.execute("INSERT INTO llm_invocations (id,run_id,kind,provider,model,request_hash,created_at) VALUES (?1,?2,'completion',?3,?4,?5,?6)",
        params![invocation,id,provider,model,hash,now])?;
    tx.execute("UPDATE agent_runs SET result_json=?1 WHERE id=?2",
        params![json!({"runKind":"coach","threadId":thread_id,"userMessageId":user_message_id,"snapshotId":snapshot,"invocationId":invocation,"memoryIdsUsed":memory_ids,"promptLayout":prompt_layout(request)}).to_string(),id])?;
    tx.commit()?;
    Ok(id)
}

/// Most messages whose hashes the receipt lists. A thread's history is capped
/// well below this; the bound only protects the row from a malformed request.
const MAX_LAYOUT_MESSAGES: usize = 256;

/// The shape of the prompt that was sent, for judging prompt-cache behaviour
/// after the fact: the routing key and a short hash per message. Two runs of one
/// thread share their cacheable prefix exactly as far as their hash lists agree
/// from the front; the first index that differs is where a provider's prefix
/// cache stopped matching. Hashes of text the snapshot already holds in full.
fn prompt_layout(request: &Value) -> Value {
    let messages = request.get("messages").and_then(Value::as_array);
    let hashes: Vec<String> = messages
        .into_iter()
        .flatten()
        .take(MAX_LAYOUT_MESSAGES)
        .map(|message| rendered_hash(&message.to_string())[..8].to_owned())
        .collect();
    json!({
        "messages": messages.map_or(0, Vec::len),
        "cacheKey": request.get("cacheKey").cloned().unwrap_or(Value::Null),
        "messageHashes": hashes,
    })
}

/// One internal Agent request DTO per round (not the provider HTTP envelope).
/// Reasoning echoes are omitted. Usage is counted once in the
/// parent invocation; these snapshots retain per-call metadata without duplicate
/// llm_invocations. Scope/run links preserve the history-deletion redaction path.
pub fn begin_coach_evidence_round(conn:&Connection,run:&str,round:u32,request:&Value,budget:u32)->DbResult<()> {
    let tx=conn.unchecked_transaction()?;
    crate::ensure_coach_memories_current(&tx, &crate::coach_request_memory_ids(request))?;
    let (thread,transient):(String,bool)=tx.query_row("SELECT json_extract(r.result_json,'$.threadId'), EXISTS(SELECT 1 FROM agent_context_snapshots s WHERE s.id='context-'||r.id AND json_extract(CASE WHEN json_valid(s.rendered_context) THEN s.rendered_context ELSE '{}' END,'$.storage')='remote_evidence_digest') FROM agent_runs r WHERE r.id=?1 AND r.status='running'",[run],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let rendered=redact_task_instructions(request).to_string();let used=estimate_tokens(&request.to_string());
    if round==0||round>4||used>budget {return Err(DbError::Validation("invalid evidence round budget".into()));}
    // The stored hash is of the redacted request, not the raw one sent.
    let hash=rendered_hash(&rendered);
    let stored=if transient {json!({"storage":"remote_evidence_digest","requestHash":hash,"usedTokens":used}).to_string()} else {rendered};
    let stored_hash=if transient {rendered_hash(&stored)} else {hash.clone()};
    let id=format!("context-{run}-round-{round}");
    tx.execute("INSERT INTO agent_context_snapshots(id,run_id,planner_version,scope,query_plan_json,token_budget,used_tokens,rendered_context,content_hash,created_at) VALUES(?1,?2,'coach-evidence-v1',?3,?4,?5,?6,?7,?8,?9)",params![id,run,format!("coach:{thread}"),json!({"round":round,"status":"running","requestHash":hash,"requestFormat":"internal-agent-request-v1","reasoningEchoStored":false}).to_string(),budget,used,stored,stored_hash,chrono::Utc::now().to_rfc3339()])?;
    tx.execute("UPDATE agent_runs SET rounds=?2 WHERE id=?1",params![run,round])?;
    if round==1 {
        tx.execute("UPDATE agent_runs SET result_json=json_set(result_json,'$.evidenceAgent',json('true'),'$.invocationAccounting','aggregate','$.requestSnapshotKind','seed') WHERE id=?1",[run])?;
        tx.execute("UPDATE agent_context_snapshots SET planner_version='coach-evidence-seed-v1' WHERE id=?1",[format!("context-{run}")])?;
    }
    tx.commit()?;Ok(())
}

pub fn finish_coach_evidence_round(conn:&Connection,run:&str,round:u32,response:&Value,error:Option<&Value>)->DbResult<()> {
    let receipt=json!({"status":if error.is_some(){"failed"}else{"completed"},"responseHash":rendered_hash(&response.to_string()),
        "actualModel":response["model"],"usage":response["usage"],"latencyMs":response["latencyMs"],"retryCount":response["retryCount"],"providerRequestId":response["providerRequestId"],
        "toolCallCount":response["toolCalls"].as_array().map_or(0,Vec::len),"error":error});
    let n=conn.execute("UPDATE agent_context_snapshots SET query_plan_json=json_patch(query_plan_json,?2) WHERE id=?1 AND json_extract(query_plan_json,'$.status')='running' AND run_id IN(SELECT id FROM agent_runs WHERE status='running')",params![format!("context-{run}-round-{round}"),receipt.to_string()])?;
    if n!=1{return Err(DbError::Validation("evidence round is not active".into()));} Ok(())
}

/// Success message + invocation + run terminal receipt commit together.
pub fn complete_traced_coach(
    conn: &Connection,
    run_id: &str,
    thread_id: &str,
    answer: &str,
    mut payload: Value,
    response: &Value,
) -> DbResult<CoachMessage> {
    let tx = conn.unchecked_transaction()?;
    verify_trace_thread(&tx, run_id, thread_id)?;
    let user_message_id = trace_user_message_id(&tx, run_id)?;
    let assignment_id = format!("csa-{}", uuid::Uuid::new_v4());
    let strategy = reported_strategy(&payload);
    payload["runId"] = json!(run_id);
    payload["userMessageId"] = json!(user_message_id);
    payload["snapshotId"] = json!(format!("context-{run_id}"));
    payload["invocationId"] = json!(format!("invoke-{run_id}"));
    payload["strategyId"] = json!(strategy.as_str());
    payload["strategyAssignmentId"] = json!(assignment_id);
    if let Some(object) = payload.as_object_mut() {
        // `strategy` is the model's raw claim, now replaced by the validated `strategyId`;
        // the card fields are the host's to write.
        for untrusted in ["skillsAddressed", "memoryIdsUsed", "contextSnapshotId", "strategy", "memoryCard", "memoryCardState", "rememberedKey", "memoryCardSeenAt", "memoryCardAutoSaved"] {
            object.remove(untrusted);
        }
    }
    let activity = super::coach_thread_activity(&tx, thread_id)?;
    if let Some(card) = super::cards::evaluate_coach_memory_card_for_activity(&tx, &payload, None, chrono::Utc::now(), &activity)? {
        payload["memoryCard"] = json!(card);
    }
    let message = append_coach_message_in_transaction(
        &tx,
        &AppendCoachMessageCommand {
            thread_id: thread_id.into(),
            role: "assistant".into(),
            content: answer.into(),
            structured_payload: Some(payload),
            status: "completed".into(),
        },
    )?;
    tx.execute(
        "INSERT INTO coach_strategy_assignments_v0
         (id,user_id,coach_message_id,strategy_id,skills_addressed_json,memory_ids_used_json,context_snapshot_id,followup_type,created_at)
         VALUES (?1,'local',?2,?3,'[]',
                 COALESCE((SELECT json_extract(result_json,'$.memoryIdsUsed') FROM agent_runs WHERE id=?6),'[]'),
                 ?4,?7,?5)",
        params![assignment_id, message.id, strategy.as_str(),
            format!("context-{run_id}"), chrono::Utc::now().to_rfc3339(), run_id, followup_for(strategy).as_str()],
    )?;
    tx.execute(
        "UPDATE agent_runs SET result_json=json_set(result_json,'$.strategyId',?1) WHERE id=?2",
        params![strategy.as_str(), run_id],
    )?;
    tx.execute(
        "UPDATE coach_threads SET status='active',last_error_json=NULL WHERE id=?1",
        [thread_id],
    )?;
    close_trace(&tx, run_id, Some(response), None, Some(&message.id))?;
    tx.commit()?;
    Ok(message)
}

pub fn fail_coach_trace(
    conn: &Connection,
    run_id: &str,
    error: &Value,
    response: Option<&Value>,
) -> DbResult<()> {
    let tx = conn.unchecked_transaction()?;
    let (thread, user_message_id): (String, String) = tx.query_row(
        "SELECT json_extract(result_json,'$.threadId'),json_extract(result_json,'$.userMessageId') FROM agent_runs WHERE id=?1 AND status='running'",
        [run_id], |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut payload = error.clone();
    payload["runId"] = json!(run_id);
    payload["userMessageId"] = json!(user_message_id);
    payload["snapshotId"] = json!(format!("context-{run_id}"));
    payload["invocationId"] = json!(format!("invoke-{run_id}"));
    let message = append_coach_message_in_transaction(
        &tx,
        &AppendCoachMessageCommand {
            thread_id: thread.clone(),
            role: "system".into(),
            content: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Coach execution failed")
                .into(),
            structured_payload: Some(payload),
            status: "failed".into(),
        },
    )?;
    tx.execute(
        "UPDATE coach_threads SET status='degraded',last_error_json=?1 WHERE id=?2",
        params![error.to_string(), thread],
    )?;
    close_trace(&tx, run_id, response, Some(error), None)?;
    tx.execute("UPDATE agent_runs SET result_json=json_set(result_json,'$.failureMessageId',?1) WHERE id=?2",params![message.id,run_id])?;
    tx.commit()?;
    Ok(())
}

/// Counts a turn's question-type memories as recalled and appends them to the
/// run's `memoryIdsUsed`. Only `mem-` ids count; a memory the run already lists
/// is not counted twice, and a missing run writes nothing, so a missing trace
/// never fails the turn.
pub fn record_turn_memories(conn: &Connection, run_id: &str, memory_ids: &[String]) -> DbResult<()> {
    let tx = conn.unchecked_transaction()?;
    let stored: Option<Option<String>> = tx
        .query_row("SELECT result_json FROM agent_runs WHERE id=?1 AND status='running'", [run_id], |row| row.get(0))
        .optional()?;
    let Some(result_json) = stored else {
        return Ok(());
    };
    let mut used = used_memory_ids(result_json.as_deref());
    let mut fresh = new_turn_memories(&used, memory_ids);
    let deleted = crate::memory::redaction::deleted_references(&tx, &fresh.iter().cloned().collect())?;
    fresh.retain(|id| !deleted.contains(id));
    if fresh.is_empty() {
        return Ok(());
    }
    let now = chrono::Utc::now().to_rfc3339();
    for memory_id in &fresh {
        tx.execute(
            "UPDATE memory_items SET recall_count=recall_count+1,last_recalled_at=?1 WHERE id=?2",
            params![now, memory_id],
        )?;
    }
    used.extend(fresh);
    tx.execute(
        "UPDATE agent_runs SET result_json=json_set(result_json,'$.memoryIdsUsed',json(?2))
         WHERE id=?1 AND status='running'",
        params![run_id, json!(used).to_string()],
    )?;
    tx.commit()?;
    Ok(())
}

fn used_memory_ids(result_json: Option<&str>) -> Vec<String> {
    result_json
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .and_then(|value| value.get("memoryIdsUsed").cloned())
        .and_then(|ids| serde_json::from_value(ids).ok())
        .unwrap_or_default()
}

/// The `mem-` ids not yet used by the run, each once.
fn new_turn_memories(used: &[String], memory_ids: &[String]) -> Vec<String> {
    let mut fresh: Vec<String> = Vec::new();
    for id in memory_ids.iter().filter(|id| id.starts_with("mem-")) {
        if !used.contains(id) && !fresh.contains(id) {
            fresh.push(id.clone());
        }
    }
    fresh
}

fn verify_trace_thread(conn: &Connection, run_id: &str, thread_id: &str) -> DbResult<()> {
    let valid: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM agent_runs WHERE id=?1 AND status='running' AND json_extract(result_json,'$.threadId')=?2)",
        params![run_id,thread_id], |row| row.get(0))?;
    if !valid {
        return Err(DbError::Validation(
            "coach trace is not active for this thread".into(),
        ));
    }
    Ok(())
}

fn trace_user_message_id(conn: &Connection, run_id: &str) -> DbResult<String> {
    conn.query_row(
        "SELECT json_extract(result_json,'$.userMessageId') FROM agent_runs WHERE id=?1 AND status='running'",
        [run_id], |row| row.get(0),
    ).map_err(Into::into)
}

fn close_trace(
    conn: &Connection,
    run_id: &str,
    response: Option<&Value>,
    error: Option<&Value>,
    assistant: Option<&str>,
) -> DbResult<()> {
    let response_hash = response
        .and_then(|r| r.get("content"))
        .and_then(Value::as_str)
        .map(rendered_hash);
    let usage = response
        .and_then(|r| r.get("usage"))
        .filter(|v| !v.is_null())
        .map(Value::to_string);
    let model = response
        .and_then(|r| r.get("model"))
        .and_then(Value::as_str);
    let latency = response
        .and_then(|r| r.get("latencyMs"))
        .and_then(Value::as_u64);
    let request_id = response
        .and_then(|r| r.get("providerRequestId"))
        .and_then(Value::as_str);
    let retries = response
        .and_then(|r| r.get("retryCount"))
        .and_then(Value::as_u64);
    // Written only when the run reports a count: a null here would read as "no notes checked".
    let notes_patch = response
        .and_then(|r| r.get("teachingNotesRejected"))
        .and_then(Value::as_u64)
        .map(|rejected| json!({"teachingNotesRejected": rejected}).to_string());
    let error_json = error.map(Value::to_string);
    let changed = conn.execute("UPDATE llm_invocations SET response_hash=?1,usage_json=?2,model=COALESCE(?3,model),latency_ms=?4,provider_request_id=?5,error_json=?6
        WHERE id=?7 AND response_hash IS NULL AND error_json IS NULL AND run_id IN (SELECT id FROM agent_runs WHERE status='running')",
        params![response_hash,usage,model,latency,request_id,error_json,format!("invoke-{run_id}")])?;
    if changed != 1 {
        return Err(DbError::Validation("coach invocation is not active".into()));
    }
    let now = chrono::Utc::now().to_rfc3339();
    // A dropped model/tool future cannot leave a running child of a closed run.
    conn.execute("UPDATE agent_tool_calls SET status='interrupted',completed_at=?2 WHERE run_id=?1 AND status='running'",params![run_id,now])?;
    conn.execute("UPDATE agent_context_snapshots SET query_plan_json=json_set(query_plan_json,'$.status','interrupted') WHERE run_id=?1 AND planner_version='coach-evidence-v1' AND json_extract(query_plan_json,'$.status')='running'",[run_id])?;
    let changed = conn.execute("UPDATE agent_runs SET status=?1,rounds=MAX(rounds,1),tool_call_count=(SELECT COUNT(*) FROM agent_tool_calls WHERE run_id=?10),error_json=?2,updated_at=?3,completed_at=?3,
        result_json=json_patch(json_set(result_json,'$.assistantMessageId',?4,'$.actualModel',?5,'$.usage',json(?6),'$.latencyMs',?7,'$.providerRequestId',?8,'$.retryCount',?9),COALESCE(?11,'{}'))
        WHERE id=?10 AND status='running'",
        params![if error.is_some(){"failed"}else{"completed"},error_json,now,assistant,model,usage.unwrap_or_else(||"null".into()),latency,request_id,retries,run_id,notes_patch])?;
    if changed != 1 {
        return Err(DbError::Validation("coach run is not active".into()));
    }
    Ok(())
}
