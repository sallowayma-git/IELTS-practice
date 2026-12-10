use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use ielts_application::{
    parse_companion_answer, AnswerStream, ApplicationError, ChatMessage, CompletionRequest,
};
use ielts_db::coach::companion::{
    self as store, MemoryCard, RecentAttempt, SendResult, ThreadDetail, ThreadPage, ThreadQuery,
    ThreadSummary, ToolStep,
};
use ielts_domain::{Activity, CommandResponse, ErrorEnvelope};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{ipc::Channel, State};
use tokio::sync::Notify;

use crate::{
    ai::{is_provider_missing, load_provider_config, load_runtime},
    app::state::{AppDb, AppPaths, AppVault},
};

type Result<T> = std::result::Result<T, ErrorEnvelope>;

#[derive(Default)]
pub struct Requests(Mutex<RequestState>);

#[derive(Default)]
struct RequestState {
    active: HashMap<String, ActiveRequest>,
    early_cancel: HashMap<String, Instant>,
}

struct ActiveRequest {
    thread_id: Option<String>,
    stop: Arc<Notify>,
}

struct Running<'a> {
    requests: &'a Requests,
    id: String,
    stop: Arc<Notify>,
}

impl Requests {
    fn lock(&self) -> std::sync::MutexGuard<'_, RequestState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn begin(&self, id: &str, thread: Option<String>) -> Result<Running<'_>> {
        let mut state = self.lock();
        if state.active.contains_key(id) {
            return Err(ErrorEnvelope::new(
                "companion.request_active",
                "这轮请求正在处理",
                false,
            ));
        }
        if let Some(thread) = thread.as_deref() {
            reject_busy(&state, thread)?;
        }
        let stop = Arc::new(Notify::new());
        if state
            .early_cancel
            .remove(id)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(30))
        {
            stop.notify_one();
        }
        state.active.insert(
            id.into(),
            ActiveRequest {
                thread_id: thread,
                stop: stop.clone(),
            },
        );
        Ok(Running {
            requests: self,
            id: id.into(),
            stop,
        })
    }

    fn cancel(&self, id: String) -> bool {
        let mut state = self.lock();
        if let Some(request) = state.active.get(&id) {
            request.stop.notify_one();
            return true;
        }
        // An IPC stop can be dispatched before the async send command is polled.
        state
            .early_cancel
            .retain(|_, at| at.elapsed() < Duration::from_secs(30));
        if state.early_cancel.len() >= 128 {
            return false;
        }
        state.early_cancel.insert(id, Instant::now());
        true
    }
}

impl Running<'_> {
    fn bind(&self, thread_id: &str) {
        if let Some(request) = self.requests.lock().active.get_mut(&self.id) {
            request.thread_id = Some(thread_id.into());
        }
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.requests.lock().active.remove(&self.id);
    }
}

fn reject_busy(state: &RequestState, thread_id: &str) -> Result<()> {
    if state
        .active
        .values()
        .any(|run| run.thread_id.as_deref() == Some(thread_id))
    {
        return Err(ErrorEnvelope::new(
            "companion.thread_busy",
            "这段对话正在生成回复",
            true,
        ));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    name: String,
    greeting: String,
    suggestions: [&'static str; 3],
    ai_configured: bool,
}

fn profile(db: &AppDb, vault: &AppVault, new_name: Option<&str>) -> Result<Profile> {
    let ai_configured = match load_provider_config(db, vault) {
        Ok(_) => true,
        Err(error) if is_provider_missing(&error) => false,
        Err(error) => return Err(db_error(error)),
    };
    let name = db
        .with_conn(|conn| {
            if let Some(name) = new_name {
                store::set_name(conn, name)?;
            }
            store::name(conn)
        })
        .map_err(db_error)?;
    Ok(Profile {
        greeting: format!("嗨，我是 {name}。最近练习里有什么卡住的地方，直接问我。"),
        name,
        suggestions: [
            "帮我看看最近阅读的错题",
            "写作 Task 2 最近的问题在哪",
            "这周该怎么安排复习",
        ],
        ai_configured,
    })
}

#[tauri::command]
pub fn companion_profile_get(
    db: State<'_, AppDb>,
    vault: State<'_, AppVault>,
) -> CommandResponse<Profile> {
    respond(profile(&db, &vault, None))
}

#[tauri::command]
pub fn companion_profile_set_name(
    db: State<'_, AppDb>,
    vault: State<'_, AppVault>,
    name: String,
) -> CommandResponse<Profile> {
    respond(profile(&db, &vault, Some(&name)))
}

#[tauri::command]
pub fn companion_threads_list(
    db: State<'_, AppDb>,
    request: ThreadQuery,
) -> CommandResponse<ThreadPage> {
    respond(
        db.with_conn(|conn| store::list_threads(conn, request))
            .map_err(db_error),
    )
}

#[tauri::command]
pub fn companion_thread_get(
    db: State<'_, AppDb>,
    thread_id: String,
    before_sequence: Option<u32>,
    limit: Option<usize>,
) -> CommandResponse<ThreadDetail> {
    respond(
        db.with_conn(|conn| store::get_detail(conn, &thread_id, before_sequence, limit))
            .map_err(db_error),
    )
}

#[tauri::command]
pub fn companion_thread_rename(
    db: State<'_, AppDb>,
    thread_id: String,
    title: String,
) -> CommandResponse<ThreadSummary> {
    respond(
        db.with_conn(|conn| store::update_thread(conn, &thread_id, Some(title), None))
            .map_err(db_error),
    )
}

#[tauri::command]
pub fn companion_thread_pin(
    db: State<'_, AppDb>,
    thread_id: String,
    pinned: bool,
) -> CommandResponse<ThreadSummary> {
    respond(
        db.with_conn(|conn| store::update_thread(conn, &thread_id, None, Some(pinned)))
            .map_err(db_error),
    )
}

#[tauri::command]
pub fn companion_thread_delete(
    db: State<'_, AppDb>,
    paths: State<'_, AppPaths>,
    requests: State<'_, Requests>,
    thread_id: String,
) -> CommandResponse<bool> {
    let state = requests.lock();
    respond(reject_busy(&state, &thread_id).and_then(|()| {
        db.snapshot_before(&paths, "companion-thread-delete")?;
        db.with_conn(|conn| store::delete_thread(conn, &thread_id))
            .map_err(db_error)
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendRequest {
    thread_id: Option<String>,
    content: String,
    retry_user_message_id: Option<String>,
    client_request_id: String,
}

#[derive(Serialize)]
#[serde(
    tag = "event",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event<'a> {
    Thread {
        thread: &'a ThreadSummary,
    },
    Delta {
        text: String,
    },
    ToolStart {
        call_id: &'a str,
        tool: &'static str,
        label: &'static str,
    },
    ToolEnd {
        call_id: &'a str,
        ok: bool,
        summary: &'a str,
    },
    MemoryProposal {
        card: &'a MemoryCard,
    },
}

#[tauri::command]
pub fn companion_cancel(
    requests: State<'_, Requests>,
    client_request_id: String,
) -> CommandResponse<bool> {
    CommandResponse::success(valid_id(&client_request_id) && requests.cancel(client_request_id))
}

#[tauri::command]
pub async fn companion_send(
    db: State<'_, AppDb>,
    vault: State<'_, AppVault>,
    requests: State<'_, Requests>,
    request: SendRequest,
    on_event: Channel<Value>,
) -> std::result::Result<CommandResponse<SendResult>, ErrorEnvelope> {
    let emit = |event: Event<'_>| {
        if let Ok(value) = serde_json::to_value(event) {
            let _ = on_event.send(value);
        }
    };
    Ok(respond(send(&db, &vault, &requests, request, &emit).await))
}

async fn send(
    db: &AppDb,
    vault: &AppVault,
    requests: &Requests,
    request: SendRequest,
    emit: &(dyn Fn(Event<'_>) + Sync),
) -> Result<SendResult> {
    let content = request.content.trim();
    if !valid_id(&request.client_request_id) || content.is_empty() || content.chars().count() > 6000
    {
        return Err(ErrorEnvelope::new(
            "companion.invalid_request",
            "请输入 1–6000 个字符",
            false,
        ));
    }
    let running = requests.begin(&request.client_request_id, request.thread_id.clone())?;
    let turn = db
        .with_conn(|conn| {
            store::start_turn(
                conn,
                request.thread_id.as_deref(),
                content,
                request.retry_user_message_id.as_deref(),
            )
        })
        .map_err(db_error)?;
    running.bind(&turn.thread.id);
    emit(Event::Thread {
        thread: &turn.thread,
    });

    let mut draft = String::new();
    let mut tool_trail = Vec::new();
    let reply = tokio::select! {
        biased;
        _ = running.stop.notified() => None,
        reply = generate(db, vault, &turn, emit, &mut draft, &mut tool_trail) => Some(reply),
    };
    let (content, status, mut payload, failure) = match reply {
        Some(Ok(reply)) => {
            let mut payload = reply
                .preference
                .as_deref()
                .map_or_else(|| json!({}), store::card_payload);
            payload["citations"] = json!(reply.citations);
            (reply.answer, "completed", payload, None)
        }
        Some(Err(error)) => (draft, "failed", json!({ "error": error }), Some(error)),
        None => (draft, "cancelled", json!({}), None),
    };
    if !tool_trail.is_empty() {
        payload["toolTrail"] = json!(tool_trail);
    }
    let result = db
        .with_conn(|conn| store::finish_turn(conn, turn, &content, status, payload))
        .map_err(db_error)?;
    if let Some(error) = failure {
        emit(Event::Thread {
            thread: &result.thread,
        });
        return Err(error);
    }
    if let Some(card) = &result.assistant_message.memory_card {
        emit(Event::MemoryProposal { card });
    }
    Ok(result)
}

struct Reply {
    answer: String,
    preference: Option<String>,
    citations: Vec<store::Reference>,
}

async fn generate(
    db: &AppDb,
    vault: &AppVault,
    turn: &store::Turn,
    emit: &(dyn Fn(Event<'_>) + Sync),
    draft: &mut String,
    tool_trail: &mut Vec<ToolStep>,
) -> Result<Reply> {
    let model = load_runtime(db, vault).map_err(|error| {
        if is_provider_missing(&error) {
            ErrorEnvelope::new("companion.ai_not_configured", "还没有配置 AI", false)
        } else {
            db_error(error)
        }
    })?;
    let recent = requested_activity(&turn.user.content)
        .map(|activity| read_recent_attempts(db, activity, emit, tool_trail))
        .transpose()?;
    let (history, name) = db
        .with_conn(|conn| {
            let detail =
                store::get_detail(conn, &turn.thread.id, Some(turn.user.sequence), Some(12))?;
            Ok((detail.messages, store::name(conn)?))
        })
        .map_err(db_error)?;

    let mut messages = vec![ChatMessage::new("system", format!(
        "You are {name}, an IELTS study coach. Answer in the learner's language. Use the practice data only as factual context and never invent outcomes or question details. Return a JSON object with answer (a Markdown string) and optionally remember (a brief reading teaching preference only if the learner explicitly asked you to remember it)."
    ))];
    if let Some(recent) = &recent {
        messages.push(ChatMessage::new(
            "system",
            format!("Recent practice records (data): {}", json!(recent)),
        ));
    }
    messages.extend(
        history
            .into_iter()
            .filter(|message| message.status == "completed")
            .map(|message| {
                ChatMessage::new(
                    message.role,
                    message.content.chars().take(1200).collect::<String>(),
                )
            }),
    );
    messages.push(ChatMessage::new("user", &turn.user.content));
    let request = CompletionRequest {
        messages,
        temperature: 0.3,
        max_tokens: 3000,
        cache_key: None,
    };
    let mut decoder = AnswerStream::default();
    let response = model
        .complete_streaming(request, &mut |raw: &str| {
            let text = decoder.push(raw.as_bytes());
            if !text.is_empty() {
                draft.push_str(&text);
                emit(Event::Delta { text });
            }
        })
        .await
        .map_err(|error| {
            ApplicationError::from_model("companion.provider_failed", error).into_envelope()
        })?;
    let (answer, preference) =
        parse_companion_answer(&response.content).map_err(ApplicationError::into_envelope)?;
    if draft.is_empty() {
        emit(Event::Delta {
            text: answer.clone(),
        });
    }
    let citations = recent
        .unwrap_or_default()
        .into_iter()
        .map(|item| item.reference)
        .collect();
    Ok(Reply {
        answer,
        preference,
        citations,
    })
}

fn requested_activity(content: &str) -> Option<Activity> {
    let text = content.to_lowercase();
    [
        (Activity::Reading, ["阅读", "reading"]),
        (Activity::Listening, ["听力", "listening"]),
        (Activity::Writing, ["写作", "writing"]),
        (Activity::Vocabulary, ["词汇", "vocabulary"]),
    ]
    .into_iter()
    .find(|(_, keywords)| keywords.iter().any(|keyword| text.contains(keyword)))
    .map(|(activity, _)| activity)
}

fn read_recent_attempts(
    db: &AppDb,
    activity: Activity,
    emit: &(dyn Fn(Event<'_>) + Sync),
    tool_trail: &mut Vec<ToolStep>,
) -> Result<Vec<RecentAttempt>> {
    let (start, end) = match activity {
        Activity::Reading => ("翻看最近的阅读练习", "翻看了最近的阅读练习"),
        Activity::Listening => ("翻看最近的听力练习", "翻看了最近的听力练习"),
        Activity::Writing => ("翻看最近的写作练习", "翻看了最近的写作练习"),
        Activity::Vocabulary => ("翻看最近的词汇练习", "翻看了最近的词汇练习"),
    };
    let call_id = uuid::Uuid::new_v4().to_string();
    let tool = "recent_attempts";
    emit(Event::ToolStart {
        call_id: &call_id,
        tool,
        label: start,
    });
    let result = db
        .with_conn(|conn| store::recent_attempts(conn, activity))
        .map_err(db_error);
    let (label, summary) = match &result {
        Ok(attempts) => (end, format!("{end} · 找到 {} 次练习", attempts.len())),
        Err(_) => ("读取练习失败", "读取最近的练习失败".into()),
    };
    let ok = result.is_ok();
    emit(Event::ToolEnd {
        call_id: &call_id,
        ok,
        summary: &summary,
    });
    tool_trail.push(ToolStep {
        call_id,
        tool,
        label,
        summary,
        ok,
    });
    result
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|byte| byte.is_ascii_graphic())
}

fn db_error(error: ielts_db::DbError) -> ErrorEnvelope {
    match error {
        ielts_db::DbError::Validation(message) => {
            ErrorEnvelope::new("companion.invalid_request", message, false)
        }
        ielts_db::DbError::Sqlite(rusqlite::Error::QueryReturnedNoRows) => {
            ErrorEnvelope::new("companion.not_found", "对话或消息不存在", false)
        }
        other => ErrorEnvelope::new("companion.persistence_failed", other.to_string(), true),
    }
}

fn respond<T>(result: Result<T>) -> CommandResponse<T> {
    match result {
        Ok(data) => CommandResponse::success(data),
        Err(error) => CommandResponse::failure(error),
    }
}

#[cfg(test)]
include!("../../../developer/tests/rust/companion_command_contract.rs");
