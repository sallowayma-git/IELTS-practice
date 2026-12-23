use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::LazyLock;

use dom_query::{Document, NodeRef};
use ielts_domain::{
    Activity, PracticeLibraryCoverage, PracticeLibraryEvidenceKind as Kind, PracticeLibraryHit,
    PracticeLibrarySearchResult, SearchPracticeLibraryQuery, PRACTICE_LIBRARY_MAX_HITS,
    PRACTICE_LIBRARY_MAX_QUERY_CHARS,
};
use regex::Regex;
use rusqlite::{params, Connection};
use serde_json::Value;

use crate::reading::assets::activity_name;
use crate::reading::scoring::normalize_question_id;
use crate::sqlite::{DbError, DbResult};

const DEFAULT_LIMIT: u32 = 6;
const MAX_EXCERPT_CHARS: usize = 320;
const MAX_TITLE_CHARS: usize = 256;
const ACTIVITIES: [Activity; 3] = [Activity::Reading, Activity::Listening, Activity::Writing];

struct Material {
    id: String,
    title: String,
    revision: String,
    activity: Activity,
    content_ref: Option<String>,
    pdf_only: bool,
    writing_title: Option<String>,
}

pub struct PracticeLibrarySegment {
    pub kind: Kind,
    pub locator: String,
    pub text: String,
    pub question_ids: Vec<String>,
}

type Evidence = PracticeLibrarySegment;

impl PracticeLibrarySegment {
    fn new(kind: Kind, locator: String, text: String) -> Self {
        Self {
            kind,
            locator,
            text,
            question_ids: Vec::new(),
        }
    }
}

/// Read the currently installed exercise sources. Use the same payload
/// verification as practice, so an OTA update, restored DB or missing file
/// takes effect here without maintaining a second durable index.
pub fn search_practice_library(
    conn: &Connection,
    query: &SearchPracticeLibraryQuery,
) -> DbResult<PracticeLibrarySearchResult> {
    let words = optional_text(query.query.as_deref(), "query")?;
    let asset = optional_text(query.asset_id.as_deref(), "assetId")?;
    let excluded = optional_text(query.exclude_asset_id.as_deref(), "excludeAssetId")?;
    let question =
        optional_text(query.question_id.as_deref(), "questionId")?.map(normalize_question_id);
    if words.is_none() && asset.is_none() {
        return Err(DbError::Validation("query or assetId required".into()));
    }
    if asset.is_none() && question.is_some() || asset.is_some() && excluded.is_some() {
        return Err(DbError::Validation(
            "questionId requires assetId, which cannot be combined with excludeAssetId".into(),
        ));
    }
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=PRACTICE_LIBRARY_MAX_HITS).contains(&limit) {
        return Err(DbError::Validation(format!(
            "limit must be 1..={PRACTICE_LIBRARY_MAX_HITS}"
        )));
    }
    if query.activity == Some(Activity::Vocabulary) {
        return Err(DbError::Validation(
            "unsupported practice library activity".into(),
        ));
    }
    let text_query = words.map(TextQuery::new).transpose()?;
    let materials = materials(conn, query.activity, asset, excluded)?;
    let mut coverage: Vec<_> = ACTIVITIES
        .iter()
        .copied()
        .filter(|activity| query.activity.is_none_or(|filter| *activity == filter))
        .map(|activity| PracticeLibraryCoverage {
            activity,
            materials: 0,
            searchable_materials: 0,
        })
        .collect();
    let mut matches = Vec::new();
    for material in materials {
        let counter = coverage
            .iter_mut()
            .find(|counter| counter.activity == material.activity)
            .expect("material came from the requested activity scope");
        counter.materials += 1;
        let mut evidence = material.exercise_text(conn);
        counter.searchable_materials += usize::from(!evidence.is_empty());
        evidence.push(Evidence::new(
            Kind::Title,
            "title".into(),
            clean(&material.title),
        ));
        let mut material_hits = material.hits(evidence, text_query.as_ref(), question.as_deref());
        if asset.is_none() {
            // Give cross-material questions at most one source fragment per asset.
            material_hits.truncate(1);
        }
        matches.extend(material_hits);
    }
    matches.sort_by(|(left_rank, _), (right_rank, _)| right_rank.cmp(left_rank));
    let truncated = matches.len() > limit as usize;
    let hits = matches
        .into_iter()
        .take(limit as usize)
        .map(|(_, hit)| hit)
        .collect();
    Ok(PracticeLibrarySearchResult {
        hits,
        coverage,
        truncated,
    })
}

fn optional_text<'a>(value: Option<&'a str>, field: &str) -> DbResult<Option<&'a str>> {
    let Some(text) = value.map(str::trim) else {
        return Ok(None);
    };
    if text.is_empty() || text.chars().count() > PRACTICE_LIBRARY_MAX_QUERY_CHARS {
        return Err(DbError::Validation(format!(
            "{field} must be 1..={PRACTICE_LIBRARY_MAX_QUERY_CHARS} characters"
        )));
    }
    Ok(Some(text))
}

fn materials(
    conn: &Connection,
    activity: Option<Activity>,
    asset: Option<&str>,
    excluded: Option<&str>,
) -> DbResult<Vec<Material>> {
    // The Jiufen native index has session-backed material. The product library
    // likewise omits it from unrestricted listing. Historical stubs are not
    // installed materials. Prompt profiles are evaluation policy.
    let mut statement = conn.prepare(
        "SELECT pa.id, pa.title, pa.fingerprint, pa.activity, pa.content_ref, pa.pdf_only, wt.title_json
         FROM practice_assets pa LEFT JOIN writing_topics wt ON wt.asset_id = pa.id
         WHERE ((pa.activity IN ('reading', 'listening') AND (pa.content_ref IS NOT NULL OR pa.pdf_only = 1))
             OR (pa.activity = 'writing' AND wt.asset_id IS NOT NULL))
           AND pa.id NOT LIKE 'jiufen-native-%'
           AND CASE WHEN json_valid(pa.metadata_json)
               THEN json_extract(pa.metadata_json, '$.remoteProvider') IS NULL ELSE 1 END
           AND (?1 IS NULL OR pa.activity = ?1)
           AND (?2 IS NULL OR pa.id = ?2)
           AND (?3 IS NULL OR pa.id != ?3)
           AND (?2 IS NOT NULL OR pa.activity = 'writing' OR pa.id NOT LIKE 'user-%')
         ORDER BY pa.id",
    )?;
    let rows = statement.query_map(
        params![activity.map(activity_name), asset, excluded],
        |row| {
            let activity = match row.get::<_, String>(3)?.as_str() {
                "reading" => Activity::Reading,
                "listening" => Activity::Listening,
                "writing" => Activity::Writing,
                _ => unreachable!("the query selects only supported practice activities"),
            };
            Ok(Material {
                id: row.get(0)?,
                title: row.get(1)?,
                revision: row.get(2)?,
                activity,
                content_ref: row.get(4)?,
                pdf_only: row.get(5)?,
                writing_title: row.get(6)?,
            })
        },
    )?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// Resolve only local materials, using the same exclusions as library search.
pub fn reference_segments(conn: &Connection, activity: Activity, id: &str) -> DbResult<Vec<PracticeLibrarySegment>> {
    let material = materials(conn, Some(activity), Some(id), None)?.pop()
        .ok_or_else(|| DbError::Validation("未找到本地题目".into()))?;
    Ok(material.exercise_text(conn))
}

impl Material {
    fn exercise_text(&self, conn: &Connection) -> Vec<Evidence> {
        if let Some(raw) = &self.writing_title {
            let text = serde_json::from_str(raw)
                .map(|value| writing_text(&value))
                .unwrap_or_else(|_| raw.clone());
            let text = clean(&text);
            return (!text.is_empty())
                .then(|| Evidence::new(Kind::WritingPrompt, "writing/prompt".into(), text))
                .into_iter()
                .collect();
        }
        if self.pdf_only || self.content_ref.is_none() {
            return Vec::new();
        }
        let payload = match self.activity {
            Activity::Reading => crate::reading::load_practice_asset_payload(conn, &self.id),
            Activity::Listening => crate::listening::assets::load_listening_payload(conn, &self.id),
            _ => return Vec::new(),
        };
        let Ok(payload) = payload else {
            return Vec::new();
        };
        // A concurrent pack activation may have replaced this indexed row
        // while a search was reading another material.
        if payload.asset.fingerprint != self.revision {
            return Vec::new();
        }
        extract_practice_library_segments(&payload.payload, self.activity)
    }

    fn hits(
        &self,
        evidence: Vec<Evidence>,
        words: Option<&TextQuery>,
        question: Option<&str>,
    ) -> Vec<(Rank, PracticeLibraryHit)> {
        let mut hits = Vec::new();
        for entry in evidence {
            if question.is_some_and(|id| !entry.question_ids.iter().any(|value| value == id)) {
                continue;
            }
            let Some((rank, offset)) = rank(words, &entry) else {
                continue;
            };
            let question_id = question
                .map(str::to_owned)
                .or_else(|| (entry.question_ids.len() == 1).then(|| entry.question_ids[0].clone()));
            let hit = PracticeLibraryHit {
                activity: self.activity,
                asset_id: self.id.clone(),
                title: excerpt(&self.title, 0, MAX_TITLE_CHARS),
                kind: entry.kind,
                locator: entry.locator,
                excerpt: excerpt(&entry.text, offset, MAX_EXCERPT_CHARS),
                question_id,
                revision: self.revision.clone(),
            };
            hits.push((rank, hit));
        }
        hits.sort_by(|(left_rank, _), (right_rank, _)| right_rank.cmp(left_rank));
        hits
    }
}

fn writing_text(value: &Value) -> String {
    // ProseMirror stores paragraph boundaries between text nodes. Preserve them
    // when flattening; inline marks split one sentence across adjacent nodes.
    if value["type"] == "doc" {
        return array(&value["content"])
            .iter()
            .map(crate::writing::topics::extract_text_from_json)
            .collect::<Vec<_>>()
            .join(" ");
    }
    crate::writing::topics::extract_text_from_json(value)
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}

/// Extract visible exercise text and stable locators. Pass verified payloads
/// when exposing these segments as evidence.
pub fn extract_practice_library_segments(
    payload: &Value,
    activity: Activity,
) -> Vec<PracticeLibrarySegment> {
    let mut result = Vec::new();
    if activity == Activity::Reading {
        for (i, block) in array(&payload["passage"]["blocks"]).iter().enumerate() {
            let id = identity(block, "blockId", i);
            let html = block["html"]
                .as_str()
                .or_else(|| block["bodyHtml"].as_str());
            if let Some(html) = html {
                result.extend(segments(html, &format!("passage/{id}"), Kind::Passage, &[]));
            }
        }
    }
    for (i, group) in array(&payload["questionGroups"]).iter().enumerate() {
        let id = identity(group, "groupId", i);
        let locator = format!("questionGroups/{id}");
        let question_ids = array(&group["questionIds"])
            .iter()
            .filter_map(Value::as_str)
            .map(normalize_question_id)
            .collect::<Vec<_>>();
        for field in ["leadHtml", "bodyHtml"] {
            let Some(html) = group[field].as_str() else {
                continue;
            };
            let pieces = segments(
                html,
                &format!("{locator}/{field}"),
                Kind::QuestionGroup,
                &question_ids,
            );
            // A shared heading pool, diagram, or instruction can have no
            // per-question markup. Group IDs and the declared membership let
            // exact lookup cite that shared context without inventing a stem.
            for mut piece in pieces {
                if piece.question_ids.is_empty() {
                    piece.question_ids.clone_from(&question_ids);
                    if let Some(id) = displayed_question(payload, &piece.text, &question_ids) {
                        piece.question_ids = vec![id];
                        piece.kind = Kind::Question;
                    }
                }
                result.push(piece);
            }
        }
    }
    result
}

fn displayed_question(payload: &Value, text: &str, known: &[String]) -> Option<String> {
    let text = text.strip_prefix("Question ").unwrap_or(text);
    let digit_count = text.bytes().take_while(u8::is_ascii_digit).count();
    if digit_count == 0 || !text[digit_count..].starts_with([' ', '.', ':', ')']) {
        return None;
    }
    let number = &text[..digit_count];
    known
        .iter()
        .find(|id| {
            let display = &payload["questionDisplayMap"][id];
            display.as_str().map_or_else(
                || id.strip_prefix('q') == Some(number),
                |display| display.trim() == number,
            )
        })
        .cloned()
}

fn identity(value: &Value, field: &str, index: usize) -> String {
    value[field]
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= 128)
        .map(str::to_owned)
        .unwrap_or_else(|| (index + 1).to_string())
}

fn segments(html: &str, locator: &str, kind: Kind, known: &[String]) -> Vec<Evidence> {
    let document = Document::from(html);
    let Some(body) = document.body() else {
        return Vec::new();
    };
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut piece_questions = Vec::new();
    let mut question_stack: Vec<Vec<String>> = Vec::new();
    let mut pending = vec![(body, false)];
    while let Some((node, closing)) = pending.pop() {
        if node.is_text() {
            text.push_str(&node.text());
            add_question_ids(
                &mut piece_questions,
                question_stack.last().into_iter().flatten(),
            );
            continue;
        }
        let Some(tag) = node.node_name() else {
            continue;
        };
        let tag = tag.as_ref();
        if matches!(
            tag,
            "script" | "style" | "template" | "iframe" | "object" | "svg" | "textarea"
        ) || node.has_attr("hidden")
            || node
                .attr("style")
                .is_some_and(|style| hidden_inline_style(&style))
        {
            continue;
        }
        let block = matches!(
            tag,
            "address"
                | "article"
                | "blockquote"
                | "dd"
                | "div"
                | "dt"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "li"
                | "p"
                | "pre"
                | "section"
                | "tr"
        );
        if block || tag == "br" {
            finish_segment(&mut pieces, &mut text, &mut piece_questions, locator, kind);
        }
        if closing {
            question_stack.pop();
            continue;
        }
        let mut questions = question_ids_in_node(&node, known);
        if questions.is_empty() {
            add_question_ids(&mut questions, question_stack.last().into_iter().flatten());
        }
        add_question_ids(&mut piece_questions, &questions);
        question_stack.push(questions);
        pending.push((node, true));
        pending.extend(node.children_it(true).map(|child| (child, false)));
        if matches!(tag, "td" | "th" | "option") {
            text.push(' ');
        }
    }
    finish_segment(&mut pieces, &mut text, &mut piece_questions, locator, kind);
    pieces
}

fn hidden_inline_style(style: &str) -> bool {
    static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").unwrap());
    static HIDDEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:^|;)\s*(?:display\s*:\s*none|visibility\s*:\s*(?:hidden|collapse)|content-visibility\s*:\s*hidden)\s*(?:!\s*important)?\s*(?:;|$)",
        ).unwrap()
    });
    HIDDEN.is_match(&COMMENT.replace_all(style, ""))
}

fn add_question_ids<'a>(target: &mut Vec<String>, ids: impl IntoIterator<Item = &'a String>) {
    for id in ids {
        if !target.contains(id) {
            target.push(id.clone());
        }
    }
}

fn question_ids_in_node(node: &NodeRef<'_>, known: &[String]) -> Vec<String> {
    if known.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for attribute in ["data-question", "data-question-id", "id", "name"] {
        let Some(value) = node.attr(attribute) else {
            continue;
        };
        let token = [
            "-anchor", "-target", "-section", "-item", "-input", "_input", "[]",
        ]
        .iter()
        .find_map(|suffix| value.strip_suffix(suffix))
        .unwrap_or(&value);
        let id = normalize_question_id(token);
        if known.contains(&id) && !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

fn finish_segment(
    pieces: &mut Vec<Evidence>,
    text: &mut String,
    question_ids: &mut Vec<String>,
    locator: &str,
    kind: Kind,
) {
    let cleaned = clean(text);
    text.clear();
    let question_ids = std::mem::take(question_ids);
    if cleaned.is_empty() {
        return;
    }
    let kind = if question_ids.len() == 1 && kind == Kind::QuestionGroup {
        Kind::Question
    } else {
        kind
    };
    pieces.push(Evidence {
        kind,
        locator: format!("{locator}/{}", pieces.len() + 1),
        text: cleaned,
        question_ids,
    });
}

fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn excerpt(text: &str, match_start: usize, max_chars: usize) -> String {
    let start = text[..match_start]
        .char_indices()
        .rev()
        .nth(max_chars / 3 - 1)
        .map(|(start, _)| start)
        .unwrap_or(0);
    let end = text[start..]
        .char_indices()
        .nth(max_chars - 2)
        .map(|(end, _)| start + end)
        .unwrap_or(text.len());
    let prefix = if start == 0 { "" } else { "…" };
    let suffix = if end == text.len() { "" } else { "…" };
    format!("{prefix}{}{suffix}", text[start..end].trim())
}

static WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+").unwrap());
static HAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{Han}+").unwrap());

fn stem(word: &str) -> Cow<'_, str> {
    let ascii = word.is_ascii();
    let lower = if ascii && !word.bytes().any(|byte| byte.is_ascii_uppercase()) {
        Cow::Borrowed(word)
    } else {
        Cow::Owned(word.to_lowercase())
    };
    if ascii && lower.len() > 4 && lower.ends_with('s') && !lower.ends_with("ss") {
        return match lower {
            Cow::Borrowed(lower) => Cow::Borrowed(&lower[..lower.len() - 1]),
            Cow::Owned(mut lower) => {
                lower.pop();
                Cow::Owned(lower)
            }
        };
    }
    lower
}

struct TextQuery {
    phrase: Regex,
    words: HashSet<String>,
    han: Vec<String>,
}

impl TextQuery {
    fn new(text: &str) -> DbResult<Self> {
        let plain = clean(text);
        let han = HAN
            .find_iter(&plain)
            .map(|word| word.as_str().to_owned())
            .collect::<Vec<_>>();
        let non_han = HAN.replace_all(&plain, " ");
        let mut words = WORDS
            .find_iter(&non_han)
            .map(|word| stem(word.as_str()).into_owned())
            .filter(|word| {
                !matches!(
                    word.as_str(),
                    "a" | "an"
                        | "and"
                        | "are"
                        | "as"
                        | "at"
                        | "be"
                        | "by"
                        | "for"
                        | "from"
                        | "in"
                        | "is"
                        | "it"
                        | "of"
                        | "on"
                        | "or"
                        | "that"
                        | "the"
                        | "this"
                        | "to"
                        | "was"
                        | "were"
                        | "with"
                )
            })
            .collect::<HashSet<_>>();
        if words.is_empty() && han.is_empty() {
            words.extend(
                WORDS
                    .find_iter(&non_han)
                    .map(|word| stem(word.as_str()).into_owned()),
            );
        }
        if words.is_empty() && han.is_empty() {
            return Err(DbError::Validation(
                "query must contain letters or numbers".into(),
            ));
        }
        let start = if plain.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            r"\b"
        } else {
            ""
        };
        let end = if plain.ends_with(|c: char| c.is_ascii_alphanumeric()) {
            r"\b"
        } else {
            ""
        };
        let phrase = Regex::new(&format!("(?i){start}{}{end}", regex::escape(&plain)))
            .map_err(|_| DbError::Validation("query cannot be matched".into()))?;
        Ok(Self { phrase, words, han })
    }
}

// The matched source terms are actual text matches. The rank is useful for
// ordering, and intentionally stays internal rather than implying confidence.
type Rank = (bool, usize, u8);

fn rank(query: Option<&TextQuery>, entry: &Evidence) -> Option<(Rank, usize)> {
    let priority = match entry.kind {
        Kind::Question => 5,
        Kind::WritingPrompt | Kind::Passage => 4,
        Kind::QuestionGroup => 3,
        Kind::Title => 2,
    };
    let Some(query) = query else {
        return Some(((false, 0, priority), 0));
    };
    let mut matched = HashSet::new();
    let mut start = None;
    if !query.words.is_empty() {
        for word in WORDS.find_iter(&entry.text) {
            let word_stem = stem(word.as_str());
            if let Some(term) = query.words.get(word_stem.as_ref()) {
                matched.insert(term);
                start.get_or_insert(word.start());
            }
        }
    }
    let mut count = matched.len();
    for term in &query.han {
        if let Some(index) = entry.text.find(term) {
            count += 1;
            start = Some(start.map_or(index, |old| index.min(old)));
        }
    }
    let total = query.words.len() + query.han.len();
    let required = total.div_ceil(2).max(total.min(2));
    if count < required {
        return None;
    }
    let phrase = query.phrase.find(&entry.text);
    Some((
        (phrase.is_some(), count, priority),
        phrase.map(|hit| hit.start()).or(start).unwrap_or(0),
    ))
}
