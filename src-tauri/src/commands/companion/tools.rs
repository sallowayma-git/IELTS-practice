use std::sync::Mutex;

use async_trait::async_trait;
use ielts_application::{
    AgentToolCall, AgentToolDefinition, AgentToolExecution, AgentToolExecutor, AgentToolStatus,
};
use ielts_db::coach::companion::{self as store, MemoryCard, Reference, ToolStep};
use ielts_db::{DbError, DbResult};
use ielts_domain::Activity;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

use super::Event;
use crate::{agent::LearningReadTools, app::state::AppDb};

pub(super) struct CompanionTools<'a> {
    db: &'a AppDb,
    read: LearningReadTools<'a>,
    user_text: &'a str,
    assistant_id: &'a str,
    emit: &'a (dyn Fn(Event<'_>) + Sync),
    trace: Mutex<Trace>,
}

#[derive(Default)]
pub(super) struct Trace {
    pub trail: Vec<ToolStep>,
    pub citations: Vec<Reference>,
    pub preference: Option<String>,
}

impl<'a> CompanionTools<'a> {
    pub fn new(
        db: &'a AppDb,
        user_text: &'a str,
        assistant_id: &'a str,
        emit: &'a (dyn Fn(Event<'_>) + Sync),
    ) -> Self {
        Self {
            db,
            read: LearningReadTools::new(db),
            user_text,
            assistant_id,
            emit,
            trace: Mutex::default(),
        }
    }

    pub fn into_trace(self) -> Trace {
        self.trace
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

struct Tool {
    name: &'static str,
    label: &'static str,
    done: &'static str,
    description: &'static str,
}

const TOOLS: &[Tool] = &[
    Tool { name:"search_recall", label:"搜索学习记录", done:"搜索了学习记录", description:"检索对话、记忆、札记、周记、写作反馈和错题备注。query 为关键词，查某天札记可用 YYYY-MM-DD，sources 可选（thread/message/memory/journal/weekly/writing/mistake）。" },
    Tool { name:"get_conversation", label:"查看历史对话", done:"查看了历史对话", description:"按 threadId 读会话，可用 aroundSequence 查看某条消息附近。" },
    Tool { name:"list_recent_practice", label:"翻看最近的练习", done:"翻看了最近的练习", description:"发现近期完成的练习与分数。activity 可选 reading/listening/writing/vocabulary。" },
    Tool { name:"list_recent_mistakes", label:"查找最近的错题", done:"查找了最近的错题", description:"查找真实错题及学生答案。可按 reading 或 listening 和题型筛选，例如 tfng（TRUE/FALSE/NOT GIVEN）或 ynng。先从这里定位练习和题号。" },
    Tool { name:"get_reading_question", label:"核对题目和原文", done:"核对了题目和原文", description:"按已完成的阅读 attemptId 和 questionId 核对学生答案、判分、官方答案、解析和原文。可传原文关键词 query 选取相关段落。" },
    Tool { name:"get_writing_feedback", label:"查看写作反馈", done:"查看了写作反馈", description:"按写作 attemptId 查看四项评分、官方保存的反馈与笔记。" },
    Tool { name:"get_weekly_digest", label:"翻看最近的周记", done:"翻看了最近的周记", description:"查看最近一份已完成周整理的真实建议。" },
    Tool { name:"get_study_plan", label:"查看学习计划", done:"查看了学习计划", description:"查看最近的学习计划与待完成项目。" },
    Tool { name:"get_learner_profile", label:"查看学习者档案", done:"查看了学习者档案", description:"查看当前称呼、语气、目标和考试日期。" },
    Tool { name:"remember_preference", label:"准备记忆卡片", done:"准备了记忆卡片", description:"只有学生要求记住或明确表达长期偏好时可用。text 必须是本轮学生原话。需要确认，不直接写记忆。" },
];

impl Tool {
    fn definition(&self) -> AgentToolDefinition {
        let string = |length| json!({"type":"string","maxLength":length});
        let (mut properties, required) = match self.name {
            "search_recall" => (
                json!({"query":string(240),"sources":{"type":"array","maxItems":7,"items":{"type":"string"}}}),
                vec!["query"],
            ),
            "get_conversation" => (
                json!({"threadId":string(160),"aroundSequence":{"type":"integer","minimum":1}}),
                vec!["threadId"],
            ),
            "list_recent_practice" => (
                json!({"activity":{"type":"string","enum":["reading","listening","writing","vocabulary"]}}),
                vec![],
            ),
            "list_recent_mistakes" => (
                json!({"activity":{"type":"string","enum":["reading","listening"]},"questionKind":string(50)}),
                vec![],
            ),
            "get_reading_question" => (
                json!({"attemptId":string(160),"questionId":string(160),"query":string(100)}),
                vec!["attemptId", "questionId"],
            ),
            "get_writing_feedback" => (json!({"attemptId":string(160)}), vec!["attemptId"]),
            "remember_preference" => (json!({"text":string(120)}), vec!["text"]),
            _ => (json!({}), vec![]),
        };
        if matches!(
            self.name,
            "search_recall" | "get_conversation" | "list_recent_practice" | "list_recent_mistakes"
        ) {
            properties["limit"] = json!({"type":"integer","minimum":1,"maximum":12});
        }
        AgentToolDefinition {
            name: self.name.into(),
            description: self.description.into(),
            parameters: json!({"type":"object","properties":properties,"required":required,"additionalProperties":false}),
        }
    }
}

fn learning_labels(tool: &str) -> (&'static str, &'static str) {
    match tool {
        "get_attempt_detail" => ("查看练习详情", "查看了练习详情"),
        "compare_attempts_for_asset" => ("比较历次练习", "比较了历次练习"),
        "get_question_history" => ("查看题目历史", "查看了题目历史"),
        "search_learning_events" => ("搜索学习行为", "搜索了学习行为"),
        "get_learner_skill_state" => ("查看技能状态", "查看了技能状态"),
        "search_active_memories" | "get_memory_evidence" => ("查找学习记忆", "查找了学习记忆"),
        "search_practice_library" => ("查阅练习库", "查阅了练习库"),
        "get_vocabulary_state" => ("查看词汇状态", "查看了词汇状态"),
        _ => ("查阅学习资料", "查阅了学习资料"),
    }
}

#[async_trait]
impl AgentToolExecutor for CompanionTools<'_> {
    fn definitions(&self) -> Vec<AgentToolDefinition> {
        let mut tools = self.read.definitions();
        tools.extend(TOOLS.iter().map(Tool::definition));
        tools
    }

    fn audit_arguments(&self, call: &AgentToolCall) -> Value {
        if TOOLS.iter().any(|tool| tool.name == call.name) {
            json!({"argumentsHash":ielts_domain::rendered_hash(&call.arguments_json)})
        } else {
            self.read.audit_arguments(call)
        }
    }

    async fn execute(&self, call: &AgentToolCall) -> AgentToolExecution {
        let tool = TOOLS.iter().find(|tool| tool.name == call.name);
        let (label, done) = tool.map_or_else(
            || learning_labels(&call.name),
            |tool| (tool.label, tool.done),
        );
        let (label, done) = if call.name == "list_recent_practice" {
            let args: Value = serde_json::from_str(&call.arguments_json).unwrap_or_default();
            match args["activity"].as_str() {
                Some("reading") => ("翻看最近的阅读练习", "翻看了最近的阅读练习"),
                Some("listening") => ("翻看最近的听力练习", "翻看了最近的听力练习"),
                Some("writing") => ("翻看最近的写作练习", "翻看了最近的写作练习"),
                Some("vocabulary") => ("翻看最近的词汇练习", "翻看了最近的词汇练习"),
                _ => (label, done),
            }
        } else {
            (label, done)
        };
        (self.emit)(Event::ToolStart {
            call_id: &call.id,
            tool: &call.name,
            label,
        });
        let (execution, refs, count, preference) = match tool {
            Some(tool) => self.execute_companion(tool, &call.arguments_json),
            None => {
                let execution = self.read.execute(call).await;
                self.ground_learning_call(call, execution)
            }
        };
        let ok = execution.status == AgentToolStatus::Succeeded;
        let completed = if ok {
            done.to_owned()
        } else {
            format!("{label}失败")
        };
        let summary = if ok && count > 0 {
            let unit = if call.name == "list_recent_mistakes" {
                "道错题"
            } else {
                "条记录"
            };
            format!("{done} · 找到 {count} {unit}")
        } else {
            completed.clone()
        };
        (self.emit)(Event::ToolEnd {
            call_id: &call.id,
            ok,
            summary: &summary,
        });
        let mut trace = self
            .trace
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        trace.trail.push(ToolStep {
            call_id: call.id.clone(),
            tool: call.name.clone(),
            label: completed,
            summary: Some(summary),
            ok,
        });
        for item in refs {
            if !trace
                .citations
                .iter()
                .any(|r| r.kind == item.kind && r.id == item.id)
            {
                trace.citations.push(item);
            }
        }
        if let Some(text) = preference {
            let card = MemoryCard {
                id: format!("{}:0", self.assistant_id),
                text: text.clone(),
                state: "pending".into(),
            };
            trace.preference = Some(text);
            (self.emit)(Event::MemoryProposal { card: &card });
        }
        execution
    }
}

type ToolResult = (AgentToolExecution, Vec<Reference>, usize, Option<String>);

impl CompanionTools<'_> {
    fn execute_companion(&self, tool: &Tool, raw: &str) -> ToolResult {
        let args = serde_json::from_str::<Value>(raw)
            .ok()
            .filter(Value::is_object);
        let Some(args) = args.filter(|_| raw.len() < 8192) else {
            return rejected("工具参数无效");
        };
        if tool.name == "remember_preference" {
            return self.remember(&args);
        }
        match self.db.with_conn(|conn| load_tool(conn, tool.name, &args)) {
            Ok(rows) => tool_rows(rows),
            Err(error) => rejected(&error.to_string()),
        }
    }

    fn remember(&self, args: &Value) -> ToolResult {
        let text = args["text"].as_str().unwrap_or_default().trim();
        if text.is_empty()
            || text.chars().count() > 120
            || !self.user_text.contains(text)
            || !ielts_domain::is_safe_for_prompt(text)
        {
            return rejected("请引用学生本轮明确表达的长期偏好原话");
        }
        if self
            .trace
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .preference
            .is_some()
        {
            return rejected("本轮已有一张待确认记忆卡片");
        }
        (
            AgentToolExecution::succeeded(
                json!({"state":"pending","text":text}).to_string(),
                json!({"state":"pending"}),
            ),
            Vec::new(),
            0,
            Some(text.into()),
        )
    }

    fn ground_learning_call(
        &self,
        call: &AgentToolCall,
        execution: AgentToolExecution,
    ) -> ToolResult {
        if execution.status != AgentToolStatus::Succeeded {
            return (execution, Vec::new(), 0, None);
        }
        let data: Value = serde_json::from_str(&execution.model_content).unwrap_or(Value::Null);
        let refs = self
            .db
            .with_conn(|conn| {
                let mut refs = Vec::new();
                if call.name == "get_attempt_detail" {
                    if let Some(id) = data["attempt"]["attemptId"].as_str() {
                        refs.extend(store::attempt_ref(conn, id)?);
                    }
                }
                if call.name == "search_active_memories" {
                    for id in data["entries"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|entry| entry["memoryId"].as_str())
                    {
                        refs.push(reference("memory", id, "学习记忆"));
                    }
                }
                Ok(refs)
            })
            .unwrap_or_default();
        let body = json!({"result":data,"refs":refs}).to_string();
        if body.len() > 8192 {
            return (
                AgentToolExecution::succeeded(
                    json!({"truncated":true,"hint":"限定范围后重新查阅"}).to_string(),
                    execution.audit_result,
                ),
                Vec::new(),
                0,
                None,
            );
        }
        (
            AgentToolExecution {
                model_content: body,
                ..execution
            },
            refs,
            1,
            None,
        )
    }
}

fn rejected(message: &str) -> ToolResult {
    (
        AgentToolExecution::rejected(
            "companion.tool_failed",
            message.chars().take(300).collect::<String>(),
            json!({"ok":false}),
        ),
        Vec::new(),
        0,
        None,
    )
}

type RowData = (Value, Option<Reference>);

fn tool_rows(rows: Vec<RowData>) -> ToolResult {
    let available = rows.len();
    let mut bounded = Vec::new();
    let mut refs = Vec::new();
    for (data, reference) in rows {
        bounded.push(json!({"data":data,"ref":reference}));
        if json!({"items":bounded,"truncated":true}).to_string().len() > 8192 {
            bounded.pop();
            break;
        }
        refs.extend(reference);
    }
    let count = bounded.len();
    let body = json!({"items":bounded,"truncated":count<available}).to_string();
    (
        AgentToolExecution::succeeded(
            body,
            json!({"returned":count,"available":available,"refs":refs}),
        ),
        refs,
        count,
        None,
    )
}

fn keyed(args: &Value, key: &str) -> DbResult<String> {
    args[key]
        .as_str()
        .filter(|text| !text.trim().is_empty() && text.chars().count() <= 240)
        .map(str::to_owned)
        .ok_or_else(|| DbError::Validation(format!("缺少 {key}")))
}

fn reference(kind: &str, id: &str, label: &str) -> Reference {
    Reference {
        kind: kind.into(),
        id: id.into(),
        label: Some(label.into()),
        activity: None,
        asset_id: None,
    }
}

fn limited(args: &Value) -> usize {
    args["limit"].as_u64().unwrap_or(6).clamp(1, 12) as usize
}

fn load_tool(conn: &Connection, name: &str, args: &Value) -> DbResult<Vec<RowData>> {
    match name {
        "search_recall" => search(conn, args),
        "get_conversation" => conversation(conn, args),
        "list_recent_practice" => {
            let activity = serde_json::from_value::<Activity>(args["activity"].clone()).ok();
            Ok(store::list_recent_practice(conn, activity, limited(args))?
                .into_iter()
                .map(|row| (json!(row), Some(row.reference)))
                .collect())
        }
        "list_recent_mistakes" => mistakes(conn, args),
        "get_reading_question" => reading_question(conn, args),
        "get_writing_feedback" => writing_feedback(conn, args),
        "get_weekly_digest" => weekly_digest(conn),
        "get_study_plan" => Ok(vec![(
            json!(ielts_db::agent_thread::load_latest_study_plan(
                conn, "local"
            )?),
            None,
        )]),
        "get_learner_profile" => Ok(vec![(
            json!(ielts_db::soul::soul_profile(conn, "local")?),
            None,
        )]),
        _ => Err(DbError::Validation("未知工具".into())),
    }
}

fn search(conn: &Connection, args: &Value) -> DbResult<Vec<RowData>> {
    let input = keyed(args, "query")?;
    let sources = args["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(7)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    ielts_db::recall::search_recall(conn, &input, &sources, limited(args))?
        .into_iter()
        .map(|hit| {
            let reference = match hit.source.as_str() {
                "message" => hit
                    .thread_id
                    .as_deref()
                    .map(|id| reference("thread", id, "相关对话")),
                "thread" | "memory" | "journal" => {
                    Some(reference(&hit.source, &hit.ref_id, &hit.title))
                }
                "weekly" => Some(reference("journal", &hit.ref_id, "周记")),
                "writing" => conn
                    .query_row(
                        "SELECT attempt_id FROM writing_feedback_entries WHERE id=?1",
                        [&hit.ref_id],
                        |row| row.get::<_, String>(0),
                    )
                    .optional()?
                    .map(|id| reference("writing", &id, "写作反馈")),
                "mistake" => serde_json::from_str::<(String, String)>(&hit.ref_id)
                    .ok()
                    .map(|(id, _)| store::attempt_ref(conn, &id))
                    .transpose()?
                    .flatten(),
                _ => None,
            };
            Ok((json!(hit), reference))
        })
        .collect()
}

fn conversation(conn: &Connection, args: &Value) -> DbResult<Vec<RowData>> {
    let id = keyed(args, "threadId")?;
    let around = args["aroundSequence"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok());
    let detail = store::conversation_for_tool(conn, &id, around, limited(args))?;
    let reference = reference("thread", &id, &detail.thread.title);
    Ok(detail
        .messages
        .into_iter()
        .map(|message| {
            (
                json!({"role":message.role,"sequence":message.sequence,
            "text":message.content.chars().take(450).collect::<String>()}),
                Some(reference.clone()),
            )
        })
        .collect())
}

fn mistakes(conn: &Connection, args: &Value) -> DbResult<Vec<RowData>> {
    ielts_db::mistake_book::recent_for_companion(
        conn,
        args["activity"].as_str(),
        args["questionKind"].as_str(),
        limited(args),
    )?
    .into_iter()
    .map(|row| {
        let reference = store::attempt_ref(conn, &row.attempt_id)?;
        let mut mistake = json!(row);
        mistake["isCorrect"] = json!(false);
        Ok((mistake, reference))
    })
    .collect()
}

fn reading_question(conn: &Connection, args: &Value) -> DbResult<Vec<RowData>> {
    let id = keyed(args, "attemptId")?;
    let question = keyed(args, "questionId")?;
    let record = ielts_db::get_history_detail(conn, &id)?;
    let reference = store::attempt_ref(conn, &id)?
        .filter(|reference| reference.activity == Some(Activity::Reading))
        .ok_or_else(|| DbError::Validation("需要已完成的阅读练习".into()))?;
    let asset_id = reference.asset_id.as_deref().unwrap_or_default();
    let source = ielts_db::reading::load_verified_reading_payload(conn, asset_id)?;
    if record.submitted_asset_fingerprint.as_deref() != Some(source.asset.fingerprint.as_str()) {
        return Err(DbError::Validation("练习原文版本未核实".into()));
    }
    let data = source.payload;
    let answer = data["answerKey"]
        .get(&question)
        .ok_or_else(|| DbError::Validation("题目不存在".into()))?;
    let submission = record
        .attempt
        .answers
        .iter()
        .find(|response| response.question_id == question);
    let evidence = ielts_db::search_practice_library(conn, &ielts_domain::SearchPracticeLibraryQuery {
        query: None, activity: Some(Activity::Reading), asset_id: Some(asset_id.into()),
        question_id: Some(question.clone()), exclude_asset_id: None, limit: Some(3),
    })?;
    let mut rows = vec![(
        json!({"questionId":question,"answer":answer,
            "studentAnswer":submission.map(|response| &response.answer),
            "isCorrect":submission.and_then(|response| response.is_correct),
            "questionEvidence":evidence.hits,"explanation":store::official_explanation(&data,&question)}),
        Some(reference.clone()),
    )];
    let query = args["query"].as_str().unwrap_or("").to_lowercase();
    let mut blocks = data["passage"]["blocks"]
        .as_array()
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    blocks.sort_by_key(|block| !block.to_string().to_lowercase().contains(&query));
    rows.extend(blocks.into_iter().take(5).map(|block| {
        (
            json!({"passage":clip_json_text(block,900)}),
            Some(reference.clone()),
        )
    }));
    Ok(rows)
}

fn clip_json_text(value: &Value, limit: usize) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string())
        .chars()
        .take(limit)
        .collect()
}

fn writing_feedback(conn: &Connection, args: &Value) -> DbResult<Vec<RowData>> {
    let id = keyed(args, "attemptId")?;
    let data = ielts_db::get_history_detail(conn, &id)?;
    if data.summary.activity != Activity::Writing {
        return Err(DbError::Validation("需要写作练习".into()));
    }
    let link = reference("writing", &id, &data.summary.title);
    let mut rows = Vec::new();
    if let Some(evaluation) = data.evaluation {
        rows.push((json!({"score":evaluation.score,"feedback":clip_json_text(&json!(evaluation.feedback),1800),
            "diagnosis":clip_json_text(&json!(evaluation.diagnosis),850)}),Some(link.clone())));
    }
    let mut stmt = conn.prepare("SELECT substr(body,1,450) FROM writing_feedback_entries WHERE attempt_id=?1 ORDER BY updated_at DESC LIMIT 5")?;
    let notes = stmt.query_map([id], |row| row.get::<_, String>(0))?;
    for note in notes {
        rows.push((json!({"note":note?}), Some(link.clone())));
    }
    Ok(rows)
}

fn weekly_digest(conn: &Connection) -> DbResult<Vec<RowData>> {
    let last = conn.query_row("SELECT d.run_id,d.digest_json FROM weekly_digests d JOIN dream_runs r ON r.id=d.run_id
        WHERE r.user_id='local' AND r.status='completed' ORDER BY d.updated_at DESC,d.run_id DESC LIMIT 1",[],
        |row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?))).optional()?;
    Ok(last
        .into_iter()
        .map(|(id, digest)| {
            (
                json!({"digest":digest.chars().take(1800).collect::<String>()}),
                Some(reference("journal", &id, "周记")),
            )
        })
        .collect())
}
