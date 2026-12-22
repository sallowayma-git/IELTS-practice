//! What is sent to the model, and how a reply that does not fit is split.

use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

use ielts_domain::authored::AuthoredActivity;
use serde_json::Value;

use super::map::has_body;
use super::pages::{answer_pages, asked_ranges, is_scan};
use super::{failure, nothing_found, ImportInput, ImportPage, JPEG_PREFIX};
use crate::{
    prompt_cache_key, strip_fence, ApplicationError, ChatImage, ChatMessage, CompletionRequest,
    LanguageModel, ModelError,
};

const READING_SYSTEM: &str = include_str!("prompts/reading.md");
const LISTENING_SYSTEM: &str = include_str!("prompts/listening.md");
const READING_EXAMPLES: [(&str, &str); 3] = [
    (
        "matching_headings + matching_features + summary_completion",
        include_str!("prompts/reading-headings-features-summary.json"),
    ),
    ("true_false_not_given + single_choice", include_str!("prompts/reading-tfng-single-choice.json")),
    ("table_completion + flowchart_completion", include_str!("prompts/reading-table-flowchart.json")),
];
const LISTENING_EXAMPLE: &str = include_str!("prompts/listening-example.json");

const TIMEOUT: Duration = Duration::from_secs(600);
const MAX_CALLS: u32 = 30;
const MAX_RANGES: usize = 14;
const JSON_NOTE: &str = "\nYour previous reply was not a single valid JSON object. Return ONLY the JSON object described in the system prompt: no Markdown, no code fences, no commentary, starting with { and ending with }.";
const MANIFEST_NOTE: &str = "outputMode=document_manifest. The complete output exceeded the response limit. Return ONLY a short manifest: {documents:[{sourcePages:[original 1-based question/article pages],answerPages:[matching original answer pages],title:string}],warnings:[]}. One entry per complete Reading passage, including every test. Do not transcribe document bodies in this response. Source pages may overlap when two passages share a page.";
const PASSAGE_NOTE: &str = "\nThe output is split because of the response limit. Return the meta and the complete passage ONLY, with taskGroups [], answerSlots {} and answerKey {}.";
const PAGES_NOTE: &str = "\nThe output is split because of the response limit, so the paper is converted in page parts. Convert ONLY the questions whose numbers are printed on these pages; include the passage text only as far as it is printed on these pages.";

pub(super) enum Scope {
    /// One reply; each of its documents is a paper.
    Whole(Value),
    /// Replies that together make one paper.
    Parts {
        replies: Vec<Value>,
        /// Original source and answer pages, even if a later reply omits them.
        manifest: Option<Value>,
        /// The parts may hold more than one passage.
        several: bool,
    },
}

enum AskError {
    /// The answer was cut off.
    Truncated,
    /// The input did not fit.
    TooLarge,
    /// MAX_CALLS requests did not finish the paper.
    Limit,
    Failed(ApplicationError),
}

impl From<AskError> for ApplicationError {
    fn from(error: AskError) -> Self {
        match error {
            AskError::Failed(error) => error,
            AskError::Truncated => failure(
                "import.answer_too_short",
                "The AI model's answer length is too short for this paper, even in small parts.",
            ),
            AskError::TooLarge => failure(
                "import.too_large",
                "The PDF is too large for the AI model, even in single pages.",
            ),
            AskError::Limit => failure(
                "import.too_many_calls",
                "This PDF needs more AI requests than one import allows.",
            ),
        }
    }
}

pub(super) struct Session<'a> {
    model: &'a dyn LanguageModel,
    input: &'a ImportInput,
    progress: &'a mut (dyn FnMut(u32, u32) + Send),
    /// Pages that ask for nothing, except above an answer title of their own.
    answers: BTreeSet<u32>,
    /// Pages with answers on them, which every part of a split paper needs.
    keys: BTreeSet<u32>,
    /// The model refused pictures, so readable pages go as text alone.
    text_only: bool,
    calls: u32,
    done: u32,
    total: u32,
}

impl<'a> Session<'a> {
    pub(super) fn new(
        model: &'a dyn LanguageModel,
        input: &'a ImportInput,
        progress: &'a mut (dyn FnMut(u32, u32) + Send),
    ) -> Self {
        let answers = answer_pages(&input.pages);
        let keys = answers.clone();
        Self { model, input, progress, answers, keys, text_only: false, calls: 0, done: 0, total: 1 }
    }

    pub(super) async fn convert(mut self) -> Result<Vec<Scope>, ApplicationError> {
        let input = self.input;
        let all: Vec<&ImportPage> = input.pages.iter().collect();
        let cause = match self.ask(&all, "").await {
            Ok(reply) => return Ok(vec![Scope::Whole(reply)]),
            Err(cause @ (AskError::Truncated | AskError::TooLarge)) => cause,
            Err(error) => return Err(error.into()),
        };
        // A manifest reads the same input, so it cannot help when that is too big.
        let too_large = matches!(cause, AskError::TooLarge);
        let mut articles = match input.activity {
            AuthoredActivity::Reading if !too_large => self.manifest(&all).await?,
            _ => Vec::new(),
        };
        for article in &articles {
            // A page that is also a source page still asks for its questions.
            let sources = page_numbers(&article["sourcePages"]);
            let answers = page_numbers(&article["answerPages"]);
            self.answers.extend(answers.iter().filter(|page| !sources.contains(page)));
            self.keys.extend(answers);
        }
        if articles.len() < 2 {
            let replies = self.split(&all, "", cause).await?;
            return Ok(vec![Scope::Parts { replies, manifest: articles.pop(), several: too_large }]);
        }
        self.total = articles.len() as u32;
        let mut scopes = Vec::new();
        for entry in articles {
            scopes.push(self.article(entry, &all).await?);
            self.done += 1;
        }
        Ok(scopes)
    }

    async fn article(
        &mut self,
        entry: Value,
        all: &[&ImportPage],
    ) -> Result<Scope, ApplicationError> {
        let pages = article_pages(&entry, all);
        let note = format!("Convert exactly ONE complete article from this manifest entry: {entry}. Only the supplied original source pages are in scope. Return documents with exactly one entry, including the whole article, its own questions and its own answers. A shared answer page may contain other tests: ignore their answers.");
        let replies = match self.ask(&pages, &note).await {
            Ok(reply) => vec![first_document(reply)],
            Err(cause @ (AskError::Truncated | AskError::TooLarge)) => {
                self.split(&pages, &note, cause).await?
            }
            Err(error) => return Err(error.into()),
        };
        // The import cannot succeed without this article: ask for no more.
        if !replies.iter().any(has_body) {
            return Err(nothing_found());
        }
        Ok(Scope::Parts { replies, manifest: Some(entry), several: false })
    }

    async fn manifest(&mut self, pages: &[&ImportPage]) -> Result<Vec<Value>, ApplicationError> {
        let reply = self.ask(pages, MANIFEST_NOTE).await?;
        Ok(reply["documents"].as_array().cloned().unwrap_or_default())
    }

    /// A cut-off answer: one request per printed question block. Input that is
    /// too big, or no readable headings: smaller sets of pages.
    async fn split(
        &mut self,
        pages: &[&ImportPage],
        note: &str,
        cause: AskError,
    ) -> Result<Vec<Value>, ApplicationError> {
        let ranges = question_ranges(pages, &self.answers);
        if matches!(cause, AskError::TooLarge) || ranges.len() < 2 {
            return self.by_pages(pages, note, cause).await;
        }
        let requests = range_requests(pages, note, &ranges, self.input.activity);
        self.total += (requests.len() as u32).saturating_sub(1);
        let mut replies = Vec::new();
        for (pages, note) in requests {
            replies.push(self.ask(&pages, &note).await?);
            self.done += 1;
        }
        self.done = self.done.saturating_sub(1);
        Ok(replies)
    }

    /// Halves the question pages until every part fits. Every request is smaller
    /// than the one that failed; answer pages go with each part.
    async fn by_pages(
        &mut self,
        pages: &[&ImportPage],
        note: &str,
        cause: AskError,
    ) -> Result<Vec<Value>, ApplicationError> {
        let (keys, questions): (Vec<&ImportPage>, Vec<&ImportPage>) =
            pages.iter().copied().partition(|page| self.keys.contains(&page.number));
        if questions.len() < 2 {
            return Err(cause.into());
        }
        let note = format!("{note}{PAGES_NOTE}");
        let mut queue = VecDeque::from(halves(&questions));
        let mut requested = BTreeSet::new();
        self.total += 1;
        let mut replies = Vec::new();
        while let Some(part) = queue.pop_front() {
            // Overlapping scans can split down to the same single page twice.
            if !requested.insert(part.iter().map(|page| page.number).collect::<Vec<_>>()) {
                self.total -= 1;
                continue;
            }
            let request: Vec<&ImportPage> = part.iter().chain(&keys).copied().collect();
            match self.ask(&request, &note).await {
                Ok(reply) => {
                    replies.push(reply);
                    self.done += 1;
                }
                Err(AskError::Truncated | AskError::TooLarge) if part.len() > 1 => {
                    let [first, second] = halves(&part);
                    queue.push_front(second);
                    queue.push_front(first);
                    self.total += 1;
                }
                Err(error) => return Err(error.into()),
            }
        }
        self.done = self.done.saturating_sub(1);
        Ok(replies)
    }

    /// One JSON object, with one format retry.
    async fn ask(&mut self, pages: &[&ImportPage], note: &str) -> Result<Value, AskError> {
        let mut note = note.to_string();
        for _ in 0..2 {
            let content = self.complete(pages, &note).await?;
            if let Some(reply) = parse_reply(&content) {
                return Ok(reply);
            }
            note.push_str(JSON_NOTE);
        }
        Err(AskError::Failed(nothing_found()))
    }

    /// Asks once more after a broken stream, and once more without pictures when
    /// the model refuses them and the text says the same.
    async fn complete(&mut self, pages: &[&ImportPage], note: &str) -> Result<String, AskError> {
        let scanned = pages.iter().any(|page| is_scan(page));
        let mut repeated = false;
        loop {
            // A scan has nothing but its picture.
            let pictures = (scanned || !self.text_only)
                && pages.iter().any(|page| page.image.is_some());
            let request = completion_request(self.input.activity, pages, note, pictures);
            let error = match self.call(request).await? {
                Ok(content) => return Ok(content),
                Err(error) => error,
            };
            // The runtime itself repeats only failed connections, 429 and 5xx.
            if !repeated && error.retryable && error.class == "stream_error" {
                repeated = true;
            } else if pictures && !scanned && refuses_pictures(&error) {
                self.text_only = true;
            } else {
                return Err(ask_error(error, pictures));
            }
        }
    }

    async fn call(
        &mut self,
        request: CompletionRequest,
    ) -> Result<Result<String, ModelError>, AskError> {
        if self.calls >= MAX_CALLS {
            return Err(AskError::Limit);
        }
        self.calls += 1;
        (self.progress)(self.done.min(self.total), self.total);
        let reply = self.model.complete_with_activity(request, TIMEOUT, &mut || {}).await;
        Ok(reply.map(|response| response.content))
    }
}

/// A provider refused the request itself, by status or subscription backend.
fn rejected(error: &ModelError) -> bool {
    matches!(error.status, Some(400 | 404 | 413 | 415 | 422))
        || error.recovery.as_ref().is_some_and(|r| r.code == "ai.subscription.backend_rejected")
}

fn mentions(error: &ModelError, words: &[&str]) -> bool {
    let message = error.message.to_ascii_lowercase();
    words.iter().any(|word| message.contains(word))
}

/// Only asked about requests that carry pictures. Subscription messages are in
/// Chinese; a text-only gateway may just want the message content to be a string.
fn about_images(error: &ModelError) -> bool {
    let wants_text = matches!(error.status, Some(400 | 422))
        && mentions(error, &["content"])
        && mentions(error, &["must be a string", "expected a string", "be a valid string"]);
    wants_text || mentions(error, &["image", "vision", "multimodal", "multi-modal", "图片"])
}

/// Too many bytes, which fewer pages can cure.
fn too_large(error: &ModelError, has_images: bool) -> bool {
    let sized = mentions(error, &["too large", "too big", "exceed", "too many"]);
    error.status == Some(413) || (has_images && rejected(error) && about_images(error) && sized)
}

/// The model takes no pictures at all, rather than too many or too large ones.
fn refuses_pictures(error: &ModelError) -> bool {
    rejected(error) && about_images(error) && !error.context_exceeded && !too_large(error, true)
}

fn ask_error(error: ModelError, has_images: bool) -> AskError {
    if error.context_exceeded || too_large(&error, has_images) {
        return AskError::TooLarge;
    }
    if error.truncated {
        return AskError::Truncated;
    }
    AskError::Failed(if has_images && refuses_pictures(&error) {
        failure("import.no_images_support", "The AI model does not accept pictures.")
    } else {
        ApplicationError::from_model("import.ai_failed", error)
    })
}

fn completion_request(
    activity: AuthoredActivity,
    pages: &[&ImportPage],
    note: &str,
    pictures: bool,
) -> CompletionRequest {
    let system = system_prompt(activity);
    let cache_key = Some(prompt_cache_key("exam-import", &system));
    let mut text = String::new();
    let mut images = Vec::new();
    for page in pages {
        push_text(page, &mut text);
        if pictures {
            push_picture(page, &mut text, &mut images);
        }
    }
    if !note.is_empty() {
        text.push_str("\n=== REQUEST ===\n");
        text.push_str(note);
    }
    // Some JSON modes require the word in the user input, not only the system prompt.
    text.push_str("\nReply with one JSON object.");
    CompletionRequest {
        messages: vec![
            ChatMessage::new("system", system),
            ChatMessage::new("user", text).with_images(images),
        ],
        temperature: 0.0,
        cache_key,
    }
}

fn push_text(page: &ImportPage, text: &mut String) {
    let layer = page.text.trim();
    if !layer.is_empty() {
        text.push_str(&format!("=== PAGE {} (text layer) ===\n{layer}\n", page.number));
    }
}

fn push_picture(page: &ImportPage, text: &mut String, images: &mut Vec<ChatImage>) {
    let number = page.number;
    let Some(data) = page.image.as_deref().and_then(|url| url.strip_prefix(JPEG_PREFIX)) else {
        return;
    };
    text.push_str(&format!("=== PAGE {number} (image) ===\n"));
    images.push(ChatImage {
        label: format!("Page {number} (full PDF page; sourceVisual coordinates use this frame)"),
        media_type: "image/jpeg".into(),
        data: data.into(),
    });
}

fn system_prompt(activity: AuthoredActivity) -> String {
    match activity {
        AuthoredActivity::Reading => {
            let mut prompt = format!("{READING_SYSTEM}\nExamples of one documents[].document body. Follow their structure, never copy their content.\n");
            for (name, example) in READING_EXAMPLES {
                prompt.push_str(&format!("\n{name}:\n{}\n", compact(example)));
            }
            prompt
        }
        AuthoredActivity::Listening => format!(
            "{LISTENING_SYSTEM}\nExample output. Follow its structure, never copy its content.\n{}\n",
            compact(LISTENING_EXAMPLE)
        ),
    }
}

fn compact(json: &str) -> String {
    serde_json::from_str::<Value>(json).map(|value| value.to_string()).unwrap_or_default()
}

/// The first complete JSON object in the reply, fenced or wrapped in prose.
fn parse_reply(content: &str) -> Option<Value> {
    let text = strip_fence(content);
    let start = text.find('{')?;
    let first = serde_json::Deserializer::from_str(&text[start..]).into_iter::<Value>().next()?;
    first.ok().filter(Value::is_object)
}

fn first_document(mut reply: Value) -> Value {
    if let Some(documents) = reply.get_mut("documents").and_then(Value::as_array_mut) {
        documents.truncate(1);
    }
    reply
}

pub(super) fn page_numbers(list: &Value) -> Vec<u32> {
    let numbers = list.as_array().into_iter().flatten().filter_map(Value::as_u64);
    numbers.filter_map(|number| u32::try_from(number).ok()).collect()
}

fn article_pages<'p>(entry: &Value, all: &[&'p ImportPage]) -> Vec<&'p ImportPage> {
    let wanted: BTreeSet<u32> = ["sourcePages", "answerPages"]
        .iter()
        .flat_map(|key| page_numbers(&entry[*key]))
        .collect();
    let scoped: Vec<_> =
        all.iter().copied().filter(|page| wanted.contains(&page.number)).collect();
    if scoped.is_empty() {
        all.to_vec()
    } else {
        scoped
    }
}

/// The printed question blocks, without overlaps. Together they cover every
/// number any heading names, the overview's head and tail included. Headings on
/// an answer key may belong to other passages, so they do not count.
pub(super) fn question_ranges(
    pages: &[&ImportPage],
    answers: &BTreeSet<u32>,
) -> Vec<(u32, u32)> {
    let found: BTreeSet<(u32, u32)> =
        pages.iter().flat_map(|page| asked_ranges(page, answers)).collect();
    let first = found.iter().map(|range| range.0).min();
    let last = found.iter().map(|range| range.1).max();
    let (Some(mut next), Some(last)) = (first, last) else {
        return Vec::new();
    };
    // "You should spend 20 minutes on Questions 1-13" holds the real blocks.
    let holds_another = |range: &(u32, u32)| {
        found.iter().any(|other| other != range && range.0 <= other.0 && other.1 <= range.1)
    };
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for &(start, end) in found.iter().filter(|range| !holds_another(range)) {
        if end < next {
            continue;
        }
        if start > next {
            ranges.push((next, start - 1));
        }
        ranges.push((start.max(next), end));
        next = end + 1;
    }
    if next <= last {
        ranges.push((next, last));
    }
    // The last request takes whatever does not fit, so no question is dropped.
    if ranges.len() > MAX_RANGES {
        ranges.truncate(MAX_RANGES);
        ranges[MAX_RANGES - 1].1 = last;
    }
    ranges
}

fn range_requests<'p>(
    pages: &[&'p ImportPage],
    note: &str,
    ranges: &[(u32, u32)],
    activity: AuthoredActivity,
) -> Vec<(Vec<&'p ImportPage>, String)> {
    let reading = activity == AuthoredActivity::Reading;
    let passage = reading.then(|| (pages.to_vec(), format!("{note}{PASSAGE_NOTE}")));
    let questions = ranges.iter().map(|(start, end)| {
        let note = format!("{note}\nThe output is split because of the response limit. Convert ONLY questions {start}-{end} with their answers. Return meta, and leave the passage content [] (matching_headings hosts still use the usual passage paragraph ids).");
        (pages.to_vec(), note)
    });
    passage.into_iter().chain(questions).collect()
}

/// Two smaller sets of two or more pages. Scans name no question ranges, so
/// theirs share a page to keep a block that crosses the break whole.
fn halves<'p>(pages: &[&'p ImportPage]) -> [Vec<&'p ImportPage>; 2] {
    let middle = pages.len().div_ceil(2);
    let shared = usize::from(pages.len() > 2 && pages.iter().any(|page| is_scan(page)));
    [pages[..middle].to_vec(), pages[middle - shared..].to_vec()]
}
