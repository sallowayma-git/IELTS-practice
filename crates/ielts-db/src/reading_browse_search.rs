//! Search the reading browser's visible exercise text, without involving a model.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path};
use std::sync::LazyLock;

use ielts_domain::{Activity, PracticeLibraryEvidenceKind as Kind};
use regex::Regex;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::library_search::{extract_practice_library_segments, PracticeLibrarySegment};
use crate::reading::assets::{
    fingerprint_payload, load_practice_asset_payload, ReadingResourceManifest,
};
use crate::sqlite::{DbError, DbResult};

pub const MAX_READING_BROWSE_QUERY: usize = 160;
const MAX_EXCERPT: usize = 250;
static WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+").unwrap());

#[derive(Serialize, Deserialize)]
pub struct ReadingBrowseIndex {
    documents: Vec<IndexedReading>,
    postings: BTreeMap<String, Vec<usize>>,
}

#[derive(Serialize, Deserialize)]
struct IndexedReading {
    id: String,
    revision: String,
    title: String,
    segments: Vec<IndexedSegment>,
}

#[derive(Serialize, Deserialize)]
struct IndexedSegment {
    kind: Kind,
    locator: String,
    text: String,
    question_id: Option<String>,
}

impl From<PracticeLibrarySegment> for IndexedSegment {
    fn from(segment: PracticeLibrarySegment) -> Self {
        Self {
            kind: segment.kind,
            locator: segment.locator,
            text: segment.text,
            question_id: (segment.question_ids.len() == 1).then(|| segment.question_ids[0].clone()),
        }
    }
}

/// Build with the exact payload parser used by live and Agent retrieval.
pub fn build_reading_browse_index(pack: &Path, output: &Path) -> DbResult<()> {
    let manifest: ReadingResourceManifest = decode(&fs::read(pack.join("manifest.json"))?)?;
    if manifest.schema_version != 1 || manifest.asset_count != manifest.entries.len() {
        return Err(DbError::Validation(
            "invalid bundled reading manifest".into(),
        ));
    }
    let mut index = ReadingBrowseIndex {
        documents: Vec::new(),
        postings: BTreeMap::new(),
    };
    let mut ids = BTreeSet::new();
    for entry in manifest.entries {
        let file = Path::new(&entry.file);
        if entry.file.contains('\\')
            || !file
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(DbError::Validation(format!(
                "invalid bundled reading path: {}",
                entry.file
            )));
        }
        let raw = fs::read(pack.join(file))?;
        if hex::encode(Sha256::digest(&raw)) != entry.sha256 {
            return Err(DbError::Validation(format!(
                "invalid bundled reading checksum: {}",
                entry.exam_id
            )));
        }
        let payload: serde_json::Value = decode(&raw)?;
        if payload["examId"] != entry.exam_id || !ids.insert(entry.exam_id.clone()) {
            return Err(DbError::Validation(format!(
                "invalid bundled reading identity: {}",
                entry.exam_id
            )));
        }
        let segments: Vec<_> = extract_practice_library_segments(&payload, Activity::Reading)
            .into_iter()
            .map(IndexedSegment::from)
            .collect();
        let document = index.documents.len();
        let words: BTreeSet<_> = std::iter::once(entry.title.as_str())
            .chain(segments.iter().map(|item| item.text.as_str()))
            .flat_map(terms)
            .collect();
        for word in words {
            index.postings.entry(word).or_default().push(document);
        }
        index.documents.push(IndexedReading {
            id: entry.exam_id,
            revision: fingerprint_payload(&payload),
            title: entry.title,
            segments,
        });
    }
    let bytes = serde_json::to_vec(&index).map_err(|error| DbError::Message(error.to_string()))?;
    fs::write(output, bytes)?;
    Ok(())
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> DbResult<T> {
    serde_json::from_slice(bytes).map_err(|error| DbError::Message(error.to_string()))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingBrowseHit {
    asset_id: String,
    revision: String,
    kind: Kind,
    locator: String,
    excerpt: String,
    match_text: String,
    question_id: Option<String>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Rank(bool, u8);

struct Query {
    phrase: String,
    terms: BTreeSet<String>,
}

fn terms(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

impl Query {
    fn candidates(&self, index: &ReadingBrowseIndex) -> BTreeSet<usize> {
        let mut matches = self.terms.iter().map(|term| {
            index
                .postings
                .iter()
                .filter(|(word, _)| word.contains(term))
                .flat_map(|(_, rows)| rows.iter().copied())
                .collect::<BTreeSet<_>>()
        });
        let Some(mut intersection) = matches.next() else {
            return BTreeSet::new();
        };
        for posting in matches {
            intersection.retain(|row| posting.contains(row));
        }
        intersection
    }

    fn match_text(&self, text: &str) -> Option<(bool, usize, usize)> {
        let literal = text.to_lowercase();
        if let Some(start) = literal.find(&self.phrase) {
            let end = start + self.phrase.len();
            if literal.len() == text.len() {
                if text.get(start..end).is_some() {
                    return Some((true, start, end));
                }
            }
        }
        let mut missing = self.terms.iter().collect::<BTreeSet<_>>();
        let mut first = None;
        for word in WORDS.find_iter(text) {
            let lower = word.as_str().to_lowercase();
            let before = missing.len();
            missing.retain(|term| !lower.contains(term.as_str()));
            if missing.len() != before {
                first.get_or_insert(word);
            }
            if missing.is_empty() {
                break;
            }
        }
        first
            .filter(|_| missing.is_empty())
            .map(|word| (false, word.start(), word.end()))
    }

    fn best(
        &self,
        id: &str,
        revision: &str,
        title: &str,
        segments: &[IndexedSegment],
    ) -> Option<(Rank, ReadingBrowseHit)> {
        let title_segment = IndexedSegment {
            kind: Kind::Title,
            locator: "title".into(),
            text: title.to_owned(),
            question_id: None,
        };
        std::iter::once(&title_segment)
            .chain(segments)
            .enumerate()
            .filter_map(|(position, segment)| {
                let (phrase, start, end) = self.match_text(&segment.text)?;
                let weight = match segment.kind {
                    Kind::Title => 4,
                    Kind::Question => 3,
                    Kind::QuestionGroup => 2,
                    _ => 1,
                };
                Some((Rank(phrase, weight), Reverse(position), segment, start, end))
            })
            .max_by(|left, right| (&left.0, left.1).cmp(&(&right.0, right.1)))
            .map(|(rank, _, segment, start, end)| {
                (
                    rank,
                    ReadingBrowseHit {
                        asset_id: id.to_owned(),
                        revision: revision.to_owned(),
                        kind: segment.kind,
                        locator: segment.locator.clone(),
                        question_id: segment.question_id.clone(),
                        excerpt: excerpt(&segment.text, start),
                        match_text: segment.text[start..end].to_owned(),
                    },
                )
            })
    }
}

fn excerpt(text: &str, offset: usize) -> String {
    let start = text[..offset]
        .char_indices()
        .rev()
        .nth(68)
        .map_or(0, |(i, _)| i);
    let end = text[start..]
        .char_indices()
        .nth(MAX_EXCERPT)
        .map_or(text.len(), |(i, _)| start + i);
    format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        text[start..end].trim(),
        if end < text.len() { "…" } else { "" }
    )
}

/// Match the release index only against current rows. Imports and OTA revisions
/// use the same visible-text extractor on verified live payloads.
pub fn search_reading_browser(
    conn: &Connection,
    index: Option<&ReadingBrowseIndex>,
    query: &str,
) -> DbResult<Vec<ReadingBrowseHit>> {
    let phrase = query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if phrase.is_empty() || phrase.chars().count() > MAX_READING_BROWSE_QUERY {
        return Err(DbError::Validation(
            "reading search needs 1–160 characters".into(),
        ));
    }
    let query = Query {
        terms: terms(&phrase).collect(),
        phrase,
    };
    if query.terms.is_empty() {
        return Ok(Vec::new());
    }
    let indexed: BTreeMap<_, _> = index
        .into_iter()
        .flat_map(|index| index.documents.iter().enumerate())
        .map(|(number, document)| (document.id.as_str(), (number, document)))
        .collect();
    let candidates = index
        .map(|index| query.candidates(index))
        .unwrap_or_default();
    let mut stmt = conn.prepare("SELECT id, title, fingerprint, pdf_only FROM practice_assets
        WHERE activity='reading' AND (content_ref IS NOT NULL OR pdf_only = 1)
          AND id NOT LIKE 'jiufen-native-%' AND id NOT LIKE 'jiufen-reading-%' AND id NOT LIKE 'idictation-%' AND id NOT LIKE 'user-%'
          AND (CASE WHEN json_valid(metadata_json) THEN json_extract(metadata_json,'$.remoteProvider') END) IS NULL
        ORDER BY id")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, bool>(3)?,
        ))
    })?;
    let mut hits = Vec::new();
    for row in rows {
        let (id, title, revision, pdf_only) = row?;
        let indexed = indexed
            .get(id.as_str())
            .filter(|(_, document)| !pdf_only && document.revision == revision);
        let title_hit = query.best(&id, &revision, &title, &[]);
        let hit = match indexed {
            Some((number, document))
                if title_hit.is_none()
                    && document.title == title
                    && !candidates.contains(number) =>
            {
                None
            }
            _ if pdf_only || matches!(title_hit.as_ref(), Some((Rank(true, _), _))) => title_hit,
            Some((_, document)) => query
                .best(&id, &revision, &title, &document.segments)
                .filter(|(_, hit)| {
                    hit.kind == Kind::Title || load_practice_asset_payload(conn, &id).is_ok()
                })
                .or(title_hit),
            None => load_practice_asset_payload(conn, &id)
                .ok()
                .and_then(|payload| {
                    let segments: Vec<_> =
                        extract_practice_library_segments(&payload.payload, Activity::Reading)
                            .into_iter()
                            .map(IndexedSegment::from)
                            .collect();
                    query.best(&id, &revision, &title, &segments)
                })
                .or(title_hit),
        };
        if let Some(hit) = hit {
            hits.push(hit);
        }
    }
    hits.sort_by(|(left, _), (right, _)| right.cmp(left));
    Ok(hits.into_iter().map(|(_, hit)| hit).collect())
}
