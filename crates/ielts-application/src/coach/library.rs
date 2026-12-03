//! Read-only exercise hints for a completed attempt's free-form chat.

use std::collections::BTreeMap;
use std::sync::Mutex;

use ielts_db::ResolvedCoachContext;
use ielts_domain::{
    estimate_tokens, rendered_hash, Activity, SearchPracticeLibraryQuery,
    PRACTICE_LIBRARY_MAX_QUERY_CHARS,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{AgentToolDefinition, AgentToolExecution, CoachStore, PracticeLibrarySearch};

pub(super) const NAME: &str = "search_practice_library";
pub(super) const POLICY: &str = "\nFor an explicit request for a similar exercise or example from a different material, use search_practice_library with short English keywords or a known title. Its results are partial local-library previews. Use the current attempt's evidence tools for its questions, answers, and quotations. Do not use a library preview to judge an answer or claim an unsearched source. An empty or failed search does not establish what is in the whole library or the learner's ability. Offer general practice when useful. When recommending returned materials, include a top-level librarySourceIds array containing only their returned sourceId values. Keep references and search status out of the answer text. The host adds verified practice sources and reports empty or failed searches.";
const MAX_HITS: u32 = 2;
const MAX_ARGUMENT_BYTES: usize = 4096;

pub(super) struct Library<'a> {
    store: &'a dyn PracticeLibrarySearch,
    activity: Activity,
    asset_id: &'a str,
    receipt: Mutex<Receipt>,
}

#[derive(Default)]
struct Receipt {
    sources: BTreeMap<String, Value>,
    last_search: Option<SearchOutcome>,
}

#[derive(Clone, Copy)]
enum SearchOutcome {
    Found,
    Empty,
    Unavailable,
}

impl SearchOutcome {
    fn code(self) -> &'static str {
        match self {
            Self::Found => "found",
            Self::Empty => "empty",
            Self::Unavailable => "unavailable",
        }
    }

    fn note(self, english: bool) -> Option<&'static str> {
        match (self, english) {
            (Self::Found, _) => None,
            (Self::Empty, true) => Some("This search returned no relevant local exercise preview."),
            (Self::Empty, false) => Some("这次查询没有返回相关的本地练习预览。"),
            (Self::Unavailable, true) => Some("Local practice library search was unavailable."),
            (Self::Unavailable, false) => Some("这次未能查询本地练习库。"),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    query: String,
}

impl<'a> Library<'a> {
    pub(super) fn for_context(
        store: &'a impl CoachStore,
        context: &'a ResolvedCoachContext,
    ) -> Option<Self> {
        let metadata = &context.message_metadata;
        let freeform = metadata["promptKind"].is_null() || metadata["promptKind"] == "freeform";
        let evidence = &context.evidence;
        if metadata["action"] != "chat" || !freeform || evidence["result"]["status"] != "completed"
        {
            return None;
        }
        Some(Self {
            store: store.practice_library()?,
            activity: context.activity,
            asset_id: evidence["identity"]["assetId"].as_str()?,
            receipt: Mutex::default(),
        })
    }

    pub(super) fn definition() -> AgentToolDefinition {
        AgentToolDefinition {
            name: NAME.into(),
            description: "Find brief previews from other local materials in this activity when the learner explicitly asks for a different exercise or example. Returns source IDs and coverage.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "query": {"type":"string","minLength":1,"maxLength":PRACTICE_LIBRARY_MAX_QUERY_CHARS}
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        }
    }

    pub(super) async fn execute(&self, raw: &str, token_budget: u32) -> AgentToolExecution {
        if raw.len() > MAX_ARGUMENT_BYTES {
            return Self::invalid_query();
        }
        let Ok(args) = serde_json::from_str::<Query>(raw) else {
            return Self::invalid_query();
        };
        let query = args.query.trim();
        if !query.chars().any(char::is_alphanumeric)
            || query.chars().count() > PRACTICE_LIBRARY_MAX_QUERY_CHARS
        {
            return Self::invalid_query();
        }
        let result = self
            .store
            .search_practice_library(SearchPracticeLibraryQuery {
                query: Some(query.to_owned()),
                activity: Some(self.activity),
                exclude_asset_id: Some(self.asset_id.to_owned()),
                limit: Some(MAX_HITS),
                ..Default::default()
            })
            .await;
        let Ok(result) = result else {
            self.receipt
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .last_search = Some(SearchOutcome::Unavailable);
            return AgentToolExecution::failed(
                "coach.library_unavailable",
                "Local practice library search is unavailable. Use the supplied attempt evidence or offer a general practice suggestion.",
                false,
                json!({"available":false}),
            );
        };
        let mut response = json!({
            "scope": "other_local_materials",
            "hits": [],
            "coverage": result.coverage,
            "truncated": result.truncated
        });
        let mut sources = Vec::new();
        for hit in result.hits {
            let mut source = json!({
                "activity": hit.activity,
                "assetId": hit.asset_id,
                "title": hit.title,
                "kind": hit.kind,
                "locator": hit.locator,
                "questionId": hit.question_id,
                "revision": hit.revision
            });
            let source_id = format!("library-{}", &rendered_hash(&source.to_string())[..16]);
            source["sourceId"] = json!(source_id);
            let mut preview = source.clone();
            preview["excerpt"] = json!(hit.excerpt);
            response["hits"].as_array_mut().unwrap().push(preview);
            if estimate_tokens(&response.to_string()) > token_budget {
                response["hits"].as_array_mut().unwrap().pop();
                response["truncated"] = json!(true);
                break;
            }
            sources.push((source_id, source));
        }
        let mut receipt = self.receipt.lock().unwrap_or_else(|p| p.into_inner());
        receipt.last_search = Some(if sources.is_empty() {
            SearchOutcome::Empty
        } else {
            SearchOutcome::Found
        });
        receipt.sources.extend(sources.iter().cloned());
        let references: Vec<_> = sources.into_iter().map(|(_, source)| source).collect();
        AgentToolExecution::succeeded(
            response.to_string(),
            json!({
                "sources":references,
                "coverage":response["coverage"],
                "truncated":response["truncated"]
            }),
        )
    }

    fn invalid_query() -> AgentToolExecution {
        AgentToolExecution::rejected(
            "coach.library_query_invalid",
            format!("Provide a query of 1-{PRACTICE_LIBRARY_MAX_QUERY_CHARS} characters."),
            json!({"valid":false}),
        )
    }

    fn cited_sources(&self, cited: Option<Value>) -> (Vec<Value>, Option<SearchOutcome>) {
        let receipt = self.receipt.lock().unwrap_or_else(|p| p.into_inner());
        let mut references = Vec::new();
        for id in cited
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(source) = id.as_str().and_then(|id| receipt.sources.get(id)) {
                if !references.contains(source) {
                    references.push(source.clone());
                }
            }
        }
        (references, receipt.last_search)
    }
}

const SOURCES_EN: &str = "Practice sources";
const SOURCES_ZH: &str = "练习出处";

fn untrusted_footer_start(answer: &str) -> Option<usize> {
    let mut offset = 0;
    for line in answer.split_inclusive('\n') {
        let left = line.split([':', '：']).next().unwrap_or(line);
        let heading = left.trim_matches(|ch: char| {
            ch.is_whitespace() || matches!(ch, '#' | '*' | '_' | '`' | '-' | '>' | ':' | '：')
        });
        if heading.eq_ignore_ascii_case(SOURCES_EN) || heading == SOURCES_ZH {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}

fn single_line(source: &Value, key: &str) -> String {
    source[key]
        .as_str()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn attach_citations(
    library: Option<&Library<'_>>,
    locale: Option<&str>,
    answer: &mut String,
    payload: &mut Value,
) {
    let Some(payload) = payload.as_object_mut() else {
        return;
    };
    let cited = payload.remove("librarySourceIds");
    payload.remove("librarySources");
    payload.remove("librarySearchStatus");
    if let Some(library) = library {
        let english = locale.is_some_and(|locale| locale.starts_with("en"));
        if let Some(offset) = untrusted_footer_start(answer) {
            *answer = answer[..offset].trim_end().to_owned();
        }
        let (sources, last_search) = library.cited_sources(cited);
        if let Some(search) = last_search {
            payload.insert("librarySearchStatus".into(), json!(search.code()));
            if let Some(note) = search.note(english) {
                if !answer.is_empty() {
                    answer.push_str("\n\n");
                }
                answer.push_str(note);
            }
        }
        if !sources.is_empty() {
            let label = if english { SOURCES_EN } else { SOURCES_ZH };
            if !answer.is_empty() {
                answer.push_str("\n\n");
            }
            answer.push_str(label);
            answer.push('\n');
            for source in &sources {
                let title = single_line(source, "title");
                let locator = single_line(source, "locator");
                let asset = single_line(source, "assetId");
                let revision: String = single_line(source, "revision").chars().take(12).collect();
                answer.push_str(&format!("\n- {title} · {locator} ({asset} · {revision})"));
            }
            payload.insert("librarySources".into(), json!(sources));
        }
        if answer.is_empty() {
            answer.push_str(if english {
                "There is no verified practice source for this reply."
            } else {
                "这次回复没有可核验的练习出处。"
            });
        }
    }
    payload.insert("answer".into(), json!(answer));
}
