//! The whole-suite view of `EvidenceTools`: one single-attempt tool set per part.
//! The tools keep their shape and budgets; every call adds the `part` (1-3) that
//! selects which passage and which answers it reads. Question IDs are part-local
//! (`q3` exists in every part), so a part is never inferred.
use super::*;
use crate::coach::suite_review::{self, PartAnswers, SUITE_CONTRACT};

const PART_NOTE: &str = " Suite review: name the part (1-3). Question IDs may be part-local IDs or whole-suite labels such as Q27 and must all belong to that part; block IDs belong to one part.";

/// Adds the required `part` argument to every tool definition.
pub(super) fn require_part(definitions: &mut [AgentToolDefinition], parts: usize) {
    for definition in definitions {
        definition.parameters["properties"]["part"] =
            json!({"type": "integer", "minimum": 1, "maximum": parts, "description": "Suite part (passage) number"});
        if let Some(required) = definition.parameters["required"].as_array_mut() {
            required.push(json!("part"));
        }
        definition.description.push_str(PART_NOTE);
    }
}

/// Digits (and a range dash) of a label such as "Q27", "第27题" or "27-28",
/// in the same spelling the display map uses.
fn label_digits(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit() || matches!(c, '-' | '–')).collect();
    let digits = digits.replace('-', "–");
    (!digits.is_empty()).then_some(digits)
}

impl EvidenceTools<'_> {
    /// One child per part. A part whose resource could not be verified keeps its
    /// answers and display labels but has no passage text.
    pub(super) fn for_suite(context: &ResolvedCoachContext) -> Self {
        let evidence = &context.evidence;
        let parts = evidence["passages"].as_array().into_iter().flatten().enumerate().map(|(i, passage)| {
            let source = match &evidence["toolSources"][i] {
                Value::Null => json!({"questionDisplayMap": passage["displayMap"]}),
                source => source.clone(),
            };
            let identity = json!({"suiteId": evidence["identity"]["suiteId"], "part": i + 1,
                "attemptId": passage["result"]["attemptId"]});
            let answers = passage["result"]["answers"].as_array().cloned().unwrap_or_default();
            Self::from_source(identity, source, answers)
        });
        let mut suite = Self::from_source(evidence["identity"].clone(), Value::Null, Vec::new());
        suite.parts = parts.collect();
        suite
    }

    /// The part-local ID of `raw`: an exact ID of this part, else a unique
    /// whole-suite display label ("Q27", "27", "第27题").
    fn resolve_question(&self, raw: &str) -> Option<String> {
        let raw = raw.trim();
        if self.answers.iter().any(|a| a["questionId"] == raw) {
            return Some(raw.to_owned());
        }
        let label = label_digits(raw)?;
        let display = &self.source["questionDisplayMap"];
        let mut hits = self
            .answers
            .iter()
            .filter_map(|a| a["questionId"].as_str())
            .filter(|id| display[*id].as_str().is_some_and(|shown| shown.split('–').any(|n| n == label) || shown == label));
        let first = hits.next()?;
        hits.next().is_none().then(|| first.to_owned())
    }

    /// "q1 (Q3), q2 (Q4)": this part's IDs with the suite labels the learner sees.
    fn question_labels(&self) -> String {
        let display = &self.source["questionDisplayMap"];
        let labels = self.answers.iter().filter_map(|a| a["questionId"].as_str()).map(|id| match display[id].as_str() {
            Some(shown) => format!("{id} (Q{shown})"),
            None => id.to_owned(),
        });
        labels.collect::<Vec<_>>().join(", ")
    }

    /// Strips `part` from the arguments, resolves labels inside that part and
    /// returns the part's index with the call as a single-attempt tool sees it.
    /// The error says what to send instead; the model sees it as the tool result.
    fn route(&self, call: &AgentToolCall) -> Result<(usize, AgentToolCall), String> {
        let count = self.parts.len();
        if call.arguments_json.len() > 2048 {
            return Err("Arguments are over 2048 bytes; send shorter arguments.".into());
        }
        let mut arguments: Value = serde_json::from_str(&call.arguments_json)
            .map_err(|error| format!("Invalid arguments for {}: {error}. Pass a JSON object with part (1-{count}).", call.name))?;
        let object = arguments.as_object_mut().ok_or_else(|| format!("Arguments must be a JSON object with part (1-{count})."))?;
        let part = object.remove("part").ok_or_else(|| format!("Missing part: pass an integer from 1 to {count} naming the suite part."))?;
        let number = part.as_u64().ok_or_else(|| format!("part must be an integer from 1 to {count}; got {part}."))?;
        let index = usize::try_from(number).ok().and_then(|n| n.checked_sub(1)).filter(|i| *i < count);
        let index = index.ok_or_else(|| format!("part {number} does not exist: this suite has parts 1 to {count}."))?;
        let part = &self.parts[index];
        for id in object.get_mut("questionIds").and_then(Value::as_array_mut).into_iter().flatten() {
            let raw = id.as_str().ok_or("questionIds must be strings.")?;
            let resolved = part.resolve_question(raw).ok_or_else(|| {
                format!("Question {raw:?} is not in part {}. Questions in this part: {}. Block IDs also belong to one part.", index + 1, part.question_labels())
            })?;
            *id = json!(resolved);
        }
        let routed = AgentToolCall { id: call.id.clone(), name: call.name.clone(), arguments_json: arguments.to_string() };
        Ok((index, routed))
    }

    /// The round gate was already taken by the suite; the part's own gate is
    /// reset with it, so the part's tool runs exactly the call it was routed.
    pub(super) async fn execute_suite(&self, call: &AgentToolCall) -> AgentToolExecution {
        match self.route(call) {
            Ok((index, routed)) => self.parts[index].execute(&routed).await,
            Err(message) => AgentToolExecution::rejected("coach.evidence_selector", message, json!({"invalid": true})),
        }
    }

    /// The prompt-visible suite: per-part results and blocks, the host's facts,
    /// and the best passage chunk of each representative wrong question. The
    /// heavy per-part sources stay with the tools.
    pub(super) fn project_suite(
        &self,
        context: &ResolvedCoachContext,
        query: &str,
    ) -> Result<ResolvedCoachContext, ApplicationError> {
        let is_review = context.message_metadata["action"] == "review_set";
        let review = is_review.then(|| {
            let parts: Vec<PartAnswers> = self
                .parts
                .iter()
                .map(|p| PartAnswers { answers: &p.answers, display: &p.source["questionDisplayMap"] })
                .collect();
            suite_review::analyse(&parts, answered)
        });
        let parts: Vec<Value> = self.parts.iter().enumerate().map(|(i, part)| {
            let mut result = context.evidence["passages"][i]["result"].clone();
            if let Some(object) = result.as_object_mut() {
                object.remove("answers");
            }
            json!({"part": i + 1, "identity": context.evidence["passages"][i]["identity"], "result": result,
                "blocks": part.blocks(), "questionIndexColumns": ["id", "label", "answered", "correct"],
                "questionIndex": part.answers.iter().map(|a| json!([a["questionId"],
                    part.source["questionDisplayMap"][a["questionId"].as_str().unwrap_or("")],
                    answered(&a["answer"]), a["isCorrect"]])).collect::<Vec<_>>()})
        }).collect();
        let mut next = context.clone();
        next.evidence = json!({"identity": context.evidence["identity"], "result": context.evidence["result"],
            "parts": parts, "comparison": context.evidence["comparison"],
            "suiteSignals": review.as_ref().map(|r| r.signals.clone()),
            "source": {"initialEvidence": review.as_ref().map(|r| self.suite_seed(query, r)).unwrap_or_default()},
            "retrievalPolicy": "Only supplied chunks are evidence. Blank answers do not diagnose a skill weakness. Use tools (always with the part number) to read question statements and passage text; never infer absence from a search miss."});
        if is_review {
            next.request["reviewContract"] = json!(SUITE_CONTRACT);
        }
        Ok(next)
    }

    /// Each focus question brings its own best chunk, grouped by part.
    fn suite_seed(&self, query: &str, review: &suite_review::SuiteReview) -> Vec<Value> {
        let mut by_part: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for focus in &review.focus {
            by_part.entry(focus.part).or_default().push(focus.id.clone());
        }
        by_part
            .into_iter()
            .map(|(index, ids)| {
                let part = &self.parts[index];
                let seed = part.review_seed(query, &ids, &part.blocks());
                json!({"part": index + 1, "chunks": part.passages(seed, Value::Null)["chunks"]})
            })
            .collect()
    }
}
