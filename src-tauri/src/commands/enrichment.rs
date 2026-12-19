//! Annotations, dictionary, vocab, coach Tauri commands (Phase 8).

use ielts_application::{ApplicationError, CoachService};
use ielts_domain::dto::{
    CommandResponse, RecordVocabAnswerCommand, RecordVocabDictationAnswerCommand,
    RecordVocabDictationAnswerResult, VocabAnswerRecord, VocabDictationMistake, VocabDictationMistakeFacets, VocabDictationStats,
};
use ielts_domain::ErrorEnvelope;
use serde::Serialize;
use tauri::ipc::{Channel, CommandArg, CommandItem, InvokeBody, InvokeError};
use tauri::{Runtime, State};

use crate::ai::load_runtime;
use crate::app::application_store::ApplicationStore;
use crate::app::state::{AppDb, AppVault};
use ielts_db::vocab::expression_study;
use ielts_db::{
    delete_annotation, delete_vocab, ensure_coach_thread, forget_coach_preference,
    list_annotations,
    list_coach_messages, list_vocab, list_vocab_answers, list_vocab_dictation_known_ids,
    list_vocab_dictation_mistakes, set_vocab_dictation_known,
    dismiss_vocab_dictation_mistakes, load_vocab_dictation_mistake_facets, load_vocab_dictation_stats,
    lookup_term_with_bundled, record_vocab_answer, record_vocab_dictation_answer,
    revalidate_annotations, DictationWrite, RecordVocabAnswerResult,
    upsert_annotation, upsert_vocab, AnnotationRecord, BundledDictionary,
    CoachMessage, CoachRunResult, CoachThread, DictionaryEntry, EnsureCoachThreadCommand,
    RunCoachCommand, UpsertAnnotationCommand,
    UpsertVocabCommand, VocabularyItem, PLACEHOLDER_DEFINITION,
};

/// Bundled ECDICT subset shipped as a Tauri resource. Parsed at most once, on first use
/// (or by the background warm-up spawned in setup); a missing/corrupt file degrades to
/// SQLite-only lookup instead of failing the command.
pub struct BundledDictionaryState {
    path: std::path::PathBuf,
    cell: std::sync::OnceLock<Option<BundledDictionary>>,
}

impl BundledDictionaryState {
    pub fn new(path: std::path::PathBuf) -> Self {
        Self {
            path,
            cell: std::sync::OnceLock::new(),
        }
    }

    pub fn get(&self) -> Option<&BundledDictionary> {
        self.cell
            .get_or_init(|| match BundledDictionary::load(&self.path) {
                Ok(dict) => {
                    tracing::info!(entries = dict.len(), "loaded bundled ECDICT dictionary");
                    Some(dict)
                }
                Err(error) => {
                    tracing::warn!(%error, path = %self.path.display(), "bundled ECDICT unavailable");
                    None
                }
            })
            .as_ref()
    }
}

fn map_err(err: ielts_db::DbError) -> ErrorEnvelope {
    ErrorEnvelope {
        code: "enrichment.error".into(),
        message: err.to_string(),
        retryable: false,
        context: None,
        cause_id: None,
    }
}

fn map_application_error(error: ApplicationError) -> ErrorEnvelope {
    error.into_envelope()
}

#[tauri::command]
pub fn annotation_upsert(
    db: State<'_, AppDb>,
    cmd: UpsertAnnotationCommand,
) -> CommandResponse<AnnotationRecord> {
    match db.with_conn(|conn| upsert_annotation(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn annotation_list(
    db: State<'_, AppDb>,
    asset_id: String,
    attempt_id: Option<String>,
) -> CommandResponse<Vec<AnnotationRecord>> {
    match db.with_conn(|conn| list_annotations(conn, &asset_id, attempt_id.as_deref())) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn annotation_delete(
    db: State<'_, AppDb>,
    id: String,
    asset_id: String,
    attempt_id: Option<String>,
) -> CommandResponse<bool> {
    match db.with_conn(|conn| delete_annotation(conn, &id, &asset_id, attempt_id.as_deref())) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn annotation_revalidate(
    db: State<'_, AppDb>,
    asset_id: String,
    attempt_id: Option<String>,
    scope: String,
    document: String,
) -> CommandResponse<Vec<AnnotationRecord>> {
    match db.with_conn(|conn| {
        revalidate_annotations(conn, &asset_id, attempt_id.as_deref(), &scope, &document)
    }) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn dictionary_lookup(
    db: State<'_, AppDb>,
    bundled: State<'_, BundledDictionaryState>,
    term: String,
) -> CommandResponse<DictionaryEntry> {
    let bundled = bundled.get();
    match db.with_conn(|conn| lookup_term_with_bundled(conn, &term, bundled)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn vocab_upsert(
    db: State<'_, AppDb>,
    bundled: State<'_, BundledDictionaryState>,
    mut cmd: UpsertVocabCommand,
) -> CommandResponse<VocabularyItem> {
    // A save after a missed lookup arrives without a real definition; fill it from the
    // bundled dictionary instead of persisting the UI placeholder.
    let missing = cmd.definition.as_deref().map_or(true, |d| {
        d.trim().is_empty() || d.trim() == PLACEHOLDER_DEFINITION
    });
    if missing {
        if let Some(hit) = bundled.get().and_then(|b| b.get(&cmd.term)) {
            cmd.definition = Some(hit.definition);
            cmd.phonetic = cmd.phonetic.or(hit.phonetic);
        }
    }
    match db.with_conn(|conn| upsert_vocab(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn vocab_expressions(
    db: State<'_, AppDb>,
    term: Option<String>,
    words: bool,
) -> CommandResponse<Vec<ielts_db::vocab::expressions::Expression>> {
    match db.with_conn(|conn| ielts_db::vocab::expressions::expressions(conn, term.as_deref(), words)) {
        Ok(rows) => CommandResponse::success(rows),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn vocab_expression_progress(
    db: State<'_, AppDb>,
) -> CommandResponse<std::collections::HashMap<String, serde_json::Value>> {
    match db.with_conn(expression_study::progress) {
        Ok(rows) => CommandResponse::success(rows),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[derive(Default)]
pub struct ExpressionReports(std::sync::Mutex<expression_study::RoundIndex>);

#[tauri::command]
pub fn vocab_expression_history(
    db: State<'_, AppDb>,
    reports: State<'_, ExpressionReports>,
    limit: u32,
    offset: u32,
) -> CommandResponse<expression_study::HistoryPage> {
    match db.with_conn(|conn| {
        let mut index = reports.inner().0.lock()
            .map_err(|_| ielts_db::DbError::Message("expression report lock poisoned".into()))?;
        index.page(conn, limit, offset)
    }) {
        Ok(page) => CommandResponse::success(page),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn vocab_expression_results(
    db: State<'_, AppDb>,
    round_key: String,
) -> CommandResponse<serde_json::Value> {
    match db.with_conn(|conn| expression_study::results(conn, &round_key)) {
        Ok(rows) => CommandResponse::success(rows),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn vocab_list(
    db: State<'_, AppDb>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> CommandResponse<Vec<VocabularyItem>> {
    match db.with_conn(|conn| list_vocab(conn, limit.unwrap_or(100), offset.unwrap_or(0))) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn vocab_record_answer(
    db: State<'_, AppDb>,
    cmd: RecordVocabAnswerCommand,
    recognition_only: Option<bool>,
) -> CommandResponse<RecordVocabAnswerResult> {
    let record = if recognition_only == Some(true) {
        ielts_db::vocab::record_recognition_answer
    } else {
        record_vocab_answer
    };
    match db.with_conn(|conn| record(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn vocab_wordbook_answer_summary(
    db: State<'_, AppDb>,
    list_id: Option<String>,
) -> Result<Vec<ielts_db::vocab::WordbookAnswerSummary>, String> {
    db.with_conn(|conn| ielts_db::vocab::wordbook_answer_summary(conn, list_id.as_deref()))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn vocab_record_dictation_answer(
    db: State<'_, AppDb>,
    cmd: RecordVocabDictationAnswerCommand,
) -> CommandResponse<RecordVocabDictationAnswerResult> {
    match db.with_conn(|conn| record_vocab_dictation_answer(conn, &cmd)) {
        Ok(DictationWrite::Recorded(value)) => CommandResponse::success(value),
        Ok(DictationWrite::MissingItem) => CommandResponse::failure(ErrorEnvelope {
            code: "vocab.dictation_item_missing".into(),
            message: "这个词已从词库移除".into(),
            retryable: false,
            context: None,
            cause_id: None,
        }),
        Ok(DictationWrite::InvalidSpelling) => CommandResponse::failure(ErrorEnvelope {
            code: "vocab.dictation_invalid_spelling".into(),
            message: "拼写答案的 UTF-8 长度不能超过 512 字节".into(),
            retryable: false,
            context: None,
            cause_id: None,
        }),
        Err(error @ ielts_db::DbError::InvalidDictationAnswer(_)) => CommandResponse::failure(
            ErrorEnvelope::new("vocab.dictation_invalid_answer", error.to_string(), false),
        ),
        Err(error) => CommandResponse::failure(ErrorEnvelope::new("enrichment.error", error.to_string(), true)),
    }
}

#[tauri::command]
pub fn vocab_dictation_mistakes(
    db: State<'_, AppDb>,
) -> CommandResponse<Vec<VocabDictationMistake>> {
    match db.with_conn(list_vocab_dictation_mistakes) {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(map_err(error)),
    }
}

#[tauri::command]
pub fn vocab_dictation_set_known(
    db: State<'_, AppDb>,
    item_ids: Vec<String>,
    known: bool,
) -> CommandResponse<()> {
    match db.with_conn(|conn| set_vocab_dictation_known(conn, &item_ids, known)) {
        Ok(()) => CommandResponse::success(()),
        Err(error) => CommandResponse::failure(map_err(error)),
    }
}

#[tauri::command]
pub fn vocab_dictation_known_ids(db: State<'_, AppDb>) -> CommandResponse<Vec<String>> {
    match db.with_conn(list_vocab_dictation_known_ids) {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(map_err(error)),
    }
}

#[tauri::command]
pub fn vocab_dictation_dismiss_mistakes(
    db: State<'_, AppDb>,
    item_ids: Vec<String>,
    also_remove_from_review: Option<bool>,
) -> CommandResponse<()> {
    let remove = also_remove_from_review.unwrap_or(false);
    match db.with_conn(|conn| dismiss_vocab_dictation_mistakes(conn, &item_ids, remove)) {
        Ok(()) => CommandResponse::success(()),
        Err(error) => CommandResponse::failure(map_err(error)),
    }
}

#[tauri::command]
pub fn vocab_dictation_stats(
    db: State<'_, AppDb>,
    days: Option<u32>,
    utc_offset_minutes: Option<i32>,
) -> CommandResponse<VocabDictationStats> {
    match db.with_conn(|conn| load_vocab_dictation_stats(conn, days.unwrap_or(7), utc_offset_minutes)) {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(map_err(error)),
    }
}

#[tauri::command]
pub fn vocab_dictation_mistake_facets(
    db: State<'_, AppDb>,
    utc_offset_minutes: Option<i32>,
) -> CommandResponse<VocabDictationMistakeFacets> {
    match db.with_conn(|conn| load_vocab_dictation_mistake_facets(conn, utc_offset_minutes)) {
        Ok(value) => CommandResponse::success(value),
        Err(error) => CommandResponse::failure(map_err(error)),
    }
}

#[tauri::command]
pub async fn vocab_dictation_word_audio(term: String) -> CommandResponse<Option<String>> {
    let term = match crate::local_dictation_audio::validate_term(&term) {
        Ok(term) => term.to_owned(),
        Err(message) => return CommandResponse::failure(ErrorEnvelope {
            code: "vocab.dictation_invalid_term".into(),
            message: message.into(),
            retryable: false,
            context: None,
            cause_id: None,
        }),
    };
    let wav = tauri::async_runtime::spawn_blocking(move || {
        crate::local_dictation_audio::synthesize(&term)
    }).await.unwrap_or_else(|error| {
        tracing::debug!(%error, "dictation audio worker unavailable");
        None
    });
    CommandResponse::success(wav)
}

#[tauri::command]
pub fn vocab_answer_history(
    db: State<'_, AppDb>,
    item_id: String,
    limit: Option<u32>,
) -> CommandResponse<Vec<VocabAnswerRecord>> {
    match db.with_conn(|conn| list_vocab_answers(conn, &item_id, limit.unwrap_or(20))) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn vocab_delete(db: State<'_, AppDb>, id: String) -> CommandResponse<bool> {
    match db.with_conn(|conn| delete_vocab(conn, &id)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn coach_ensure_thread(
    db: State<'_, AppDb>,
    cmd: EnsureCoachThreadCommand,
) -> CommandResponse<CoachThread> {
    match db.with_conn(|conn| ensure_coach_thread(conn, &cmd)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

#[tauri::command]
pub fn coach_list_messages(
    db: State<'_, AppDb>,
    thread_id: String,
    after_sequence: Option<u32>,
    limit: Option<u32>,
) -> CommandResponse<Vec<CoachMessage>> {
    match db.with_conn(|conn| {
        list_coach_messages(conn, &thread_id, after_sequence, limit.unwrap_or(100))
    }) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}

/// A channel argument the webview may leave out. Tauri's own `Channel` argument
/// is required; this reads it only when the key is present and not null, so
/// callers that pass no channel keep working.
pub struct OptionalChannel<T>(pub Option<Channel<T>>);

impl<'de, R: Runtime, T> CommandArg<'de, R> for OptionalChannel<T> {
    fn from_command(command: CommandItem<'de, R>) -> Result<Self, InvokeError> {
        let present = match command.message.payload() {
            InvokeBody::Json(value) => value.get(command.key).is_some_and(|value| !value.is_null()),
            InvokeBody::Raw(_) => false,
        };
        if !present {
            return Ok(Self(None));
        }
        Channel::from_command(command).map(|channel| Self(Some(channel)))
    }
}

/// Progress on the optional coach channel. The command's return value stays the
/// final, validated result.
#[derive(Clone, Serialize)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
pub enum CoachStreamEvent {
    /// The next piece of the learner-visible answer, in order.
    Delta { text: String },
}

#[tauri::command]
pub async fn coach_run(
    account: State<'_, crate::jiufen::service::Account>,
    db: State<'_, AppDb>,
    vault: State<'_, AppVault>,
    cmd: RunCoachCommand,
    on_delta: OptionalChannel<CoachStreamEvent>,
) -> Result<CommandResponse<CoachRunResult>, ErrorEnvelope> {
    let context = match crate::jiufen::practice::prepare_coach_context(&account, &db, &cmd).await {
        Ok(context) => context,
        Err(error) => return Ok(CommandResponse::failure(ErrorEnvelope::new("coach.remote_unavailable", error, true))),
    };
    let store = ApplicationStore::with_coach_context(&db, context);
    let load_model = || {
        load_runtime(&db, &vault)
            .map(|runtime| runtime.with_coach_memory_guard(db.shared_connection()))
            .map_err(|error| ApplicationError::new("enrichment.error", error.to_string(), false))
    };
    let result = match on_delta.0 {
        None => CoachService::run(&store, cmd, load_model).await,
        Some(channel) => {
            let mut on_visible = |text: &str| {
                // A closed channel (the view went away) must not fail the run:
                // the reply is still persisted and returned.
                let _ = channel.send(CoachStreamEvent::Delta { text: text.to_owned() });
            };
            CoachService::run_streaming(&store, cmd, load_model, &mut on_visible).await
        }
    };
    match result {
        Ok(result) => Ok(CommandResponse::success(result)),
        Err(error) => Ok(CommandResponse::failure(map_application_error(error))),
    }
}

/// Suite diagnosis shares the provider boundary and durable coaching messages.
#[tauri::command]
pub async fn suite_run_ai_review(
    account: State<'_, crate::jiufen::service::Account>,
    db: State<'_, AppDb>,
    vault: State<'_, AppVault>,
    suite_id: String,
) -> Result<CommandResponse<serde_json::Value>, ErrorEnvelope> {
    let data=match db.with_conn(|conn|ielts_db::suite_ai_review(conn,&suite_id)) {
        Ok(v)=>v,Err(e)=>return Ok(CommandResponse::failure(map_err(e)))
    };
    if data["messages"].as_array().is_some_and(|m|m.iter().any(|m|m["role"]=="assistant"&&m["status"]=="completed")) {
        return Ok(CommandResponse::success(data));
    }
    let thread_id=data["thread"]["id"].as_str().unwrap_or_default().to_owned();
    // CoachService owns the per-thread turn gate and replays completed
    // review_set results after acquiring it, including concurrent page opens.
    let cmd=RunCoachCommand{thread_id,content:"请复盘这份完整阅读套题".into(),question_context:Some(serde_json::json!({"activity":"reading","sessionId":suite_id,"mode":"suite","surface":"suite_review","action":"review_set","isolated":true}))};
    let result=coach_run(account,db.clone(),vault,cmd,OptionalChannel(None)).await;
    match result {
        Ok(response) if response.ok => match db.with_conn(|conn|ielts_db::suite_ai_review(conn,&suite_id)) {Ok(v)=>Ok(CommandResponse::success(v)),Err(e)=>Ok(CommandResponse::failure(map_err(e)))},
        Ok(response)=>Ok(CommandResponse::failure(response.error.unwrap_or_else(||ErrorEnvelope::new("coach.error","整套复盘失败",true)))),
        Err(error)=>Err(error),
    }
}

#[cfg(test)]
mod coach_stream_tests {
    use super::CoachStreamEvent;

    #[test]
    fn delta_events_keep_the_frontend_wire_shape() {
        let event = serde_json::to_value(CoachStreamEvent::Delta { text: "你好".into() }).unwrap();
        assert_eq!(event, serde_json::json!({"event": "delta", "data": {"text": "你好"}}));
    }
}

#[tauri::command]
pub fn coach_forget_preference(
    db: State<'_, AppDb>,
    thread_id: String,
    preference_key: String,
) -> CommandResponse<bool> {
    match db.with_conn(|conn| forget_coach_preference(conn, &thread_id, &preference_key)) {
        Ok(v) => CommandResponse::success(v),
        Err(e) => CommandResponse::failure(map_err(e)),
    }
}
