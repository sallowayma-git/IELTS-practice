//! Read-only exercise hints for a completed attempt's free-form chat.

use std::collections::BTreeMap;
use std::sync::Mutex;

use ielts_db::ResolvedCoachContext;
use ielts_domain::{
    estimate_tokens, rendered_hash, Activity, PracticeLibraryEvidenceKind, PracticeLibraryHit,
    ReadingSimilarityStatus, SearchPracticeLibraryQuery, PRACTICE_LIBRARY_MAX_QUERY_CHARS,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{AgentToolDefinition, AgentToolExecution, CoachStore, PracticeLibrarySearch};

use super::practice_scope::{other_practice, OtherPractice};

pub(super) const NAME: &str = "search_practice_library";
pub(super) const SIMILAR: &str = "recommend_similar_practice";
const POLICY: &str = "\nUse the current attempt's evidence tools for its questions, answers, and quotations. For a mixed request, answer the current question from its own evidence before suggesting another exercise. Do not use a library preview to judge an answer or diagnose ability. An empty or failed search does not establish what is in the whole library or the learner's ability. Offer general practice when useful. When recommending returned materials, include a top-level librarySourceIds array containing only their returned sourceId values. Keep references and lookup status out of the answer text. The host adds verified practice sources and reports empty or failed lookups.";
const MAX_HITS: u32 = 2;
const MAX_ARGUMENT_BYTES: usize = 4096;

pub(super) struct Library<'a> {
    store: &'a dyn PracticeLibrarySearch,
    activity: Activity,
    asset_id: &'a str,
    revision: Option<&'a str>,
    intent: OtherPractice,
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

struct Candidate {
    hit: PracticeLibraryHit,
    rationale: Option<Value>,
}

impl<'a> Library<'a> {
    pub(super) fn for_context(
        store: &'a impl CoachStore,
        context: &'a ResolvedCoachContext,
        question: &str,
    ) -> Option<Self> {
        let metadata = &context.message_metadata;
        let freeform = metadata["promptKind"].is_null() || metadata["promptKind"] == "freeform";
        let evidence = &context.evidence;
        if metadata["action"] != "chat" || !freeform || evidence["result"]["status"] != "completed"
        {
            return None;
        }
        let intent = other_practice(question)?;
        Some(Self {
            store: store.practice_library()?,
            activity: context.activity,
            asset_id: evidence["identity"]["assetId"].as_str()?,
            revision: evidence["identity"]["assetFingerprint"].as_str(),
            intent,
            receipt: Mutex::default(),
        })
    }

    pub(super) fn name(&self) -> &'static str {
        match self.intent {
            OtherPractice::Similar => SIMILAR,
            OtherPractice::Topic => NAME,
        }
    }

    pub(super) fn policy(&self) -> String {
        let instructions = match self.intent {
            OtherPractice::Similar => "Use recommend_similar_practice with {} for the explicitly requested similar exercise. It returns previews linked to the current material revision, with shared terms and matched excerpts.",
            OtherPractice::Topic => "Use search_practice_library with short English keywords or a known title for the explicitly requested other exercise. The results are partial local-library previews.",
        };
        format!("{POLICY}\n{instructions}")
    }

    pub(super) fn definition(&self) -> AgentToolDefinition {
        let (description, properties, required) = match self.intent {
            OtherPractice::Similar => (
                "Read a bounded list of verified similar exercise previews for the current attempt's material.",
                json!({}),
                Vec::new(),
            ),
            OtherPractice::Topic => (
                "Find brief previews of the requested topic from other local materials in this activity.",
                json!({"query":{"type":"string","minLength":1,"maxLength":PRACTICE_LIBRARY_MAX_QUERY_CHARS}}),
                vec!["query"],
            ),
        };
        AgentToolDefinition {
            name: self.name().into(),
            description: description.into(),
            parameters: json!({
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false
            }),
        }
    }

    pub(super) async fn execute(&self, raw: &str, token_budget: u32) -> AgentToolExecution {
        if raw.len() > MAX_ARGUMENT_BYTES {
            return Self::invalid_query();
        }
        match self.intent {
            OtherPractice::Similar => self.recommend(raw, token_budget).await,
            OtherPractice::Topic => self.search(raw, token_budget).await,
        }
    }

    async fn search(&self, raw: &str, token_budget: u32) -> AgentToolExecution {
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
            return self.unavailable();
        };
        self.publish(
            json!({
                "scope":"other_local_materials",
                "hits":[],
                "coverage":result.coverage,
                "truncated":result.truncated
            }),
            result.hits.into_iter().map(|hit| Candidate {
                hit,
                rationale: None,
            }),
            token_budget,
        )
    }

    async fn recommend(&self, raw: &str, token_budget: u32) -> AgentToolExecution {
        let no_arguments = serde_json::from_str::<Value>(raw)
            .is_ok_and(|args| args.as_object().is_some_and(|args| args.is_empty()));
        if !no_arguments {
            return AgentToolExecution::rejected(
                "coach.library_query_invalid",
                "This recommendation is bound to the current attempt and takes an empty object.",
                json!({"valid":false}),
            );
        }
        let Some(revision) = self.revision else {
            return self.unavailable();
        };
        let result = self
            .store
            .reading_similar_practice(self.asset_id, revision)
            .await;
        let Ok(result) = result else {
            return self.unavailable();
        };
        if result.asset_id != self.asset_id
            || matches!(
                result.status,
                ReadingSimilarityStatus::Unavailable | ReadingSimilarityStatus::Stale
            )
        {
            return self.unavailable();
        }
        let truncated = result.recommendations.len() > MAX_HITS as usize;
        let candidates = result
            .recommendations
            .into_iter()
            .take(MAX_HITS as usize)
            .map(|row| Candidate {
                hit: PracticeLibraryHit {
                    activity: Activity::Reading,
                    asset_id: row.asset_id,
                    title: row.title,
                    kind: PracticeLibraryEvidenceKind::Passage,
                    locator: row.locator,
                    excerpt: row.excerpt,
                    question_id: None,
                    revision: row.revision,
                },
                rationale: Some(json!({
                    "sourceLocator":row.source_locator,
                    "sourceExcerpt":row.source_excerpt,
                    "sharedTerms":row.shared_terms
                })),
            });
        self.publish(
            json!({
                "scope": "similar_to_current_material",
                "hits": [],
                "truncated": truncated
            }),
            candidates,
            token_budget,
        )
    }

    fn unavailable(&self) -> AgentToolExecution {
        self.receipt
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .last_search = Some(SearchOutcome::Unavailable);
        AgentToolExecution::failed(
            "coach.library_unavailable",
            "Local practice lookup is unavailable. Use the supplied attempt evidence or offer a general practice suggestion.",
            false,
            json!({"available":false}),
        )
    }

    fn publish(
        &self,
        mut response: Value,
        candidates: impl Iterator<Item = Candidate>,
        token_budget: u32,
    ) -> AgentToolExecution {
        let mut sources = Vec::new();
        for Candidate { hit, rationale } in candidates {
            if hit.activity != self.activity || hit.asset_id == self.asset_id {
                continue;
            }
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
            if let Some(rationale) = rationale {
                preview["similarity"] = rationale;
            }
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
        let outcome = if references.is_empty() {
            receipt.last_search
        } else {
            Some(SearchOutcome::Found)
        };
        (references, outcome)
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
    reading_evidence: bool,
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
    let english = locale.is_some_and(|locale| locale.starts_with("en"));
    if reading_evidence {
        if let Some(offset) = untrusted_footer_start(answer) {
            *answer = answer[..offset].trim_end().to_owned();
        }
    }
    if let Some(library) = library {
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
    }
    if answer.is_empty() {
        answer.push_str(if english {
            "There is no verified practice source for this reply."
        } else {
            "这次回复没有可核验的练习出处。"
        });
    }
    payload.insert("answer".into(), json!(answer));
}
