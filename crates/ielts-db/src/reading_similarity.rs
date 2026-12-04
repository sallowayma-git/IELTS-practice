use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use ielts_domain::{
    Activity, PracticeLibraryEvidenceKind, ReadingSimilarPractice, ReadingSimilarPracticeResult,
    ReadingSimilarityStatus as Status,
};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::library_search::{extract_practice_library_segments, PracticeLibrarySegment};
use crate::reading::{get_practice_asset, load_practice_asset_payload, seed_builtin_reading_pack};
use crate::{DbError, DbResult};

const INDEX_VERSION: u32 = 1;
const LOOKUP_LIMIT: usize = 3;
const PRECOMPUTED_LIMIT: usize = 8;
const CANDIDATE_LIMIT: usize = 16;
const MIN_DOCUMENT_SIMILARITY: f64 = 0.09;
const MIN_PASSAGE_SIMILARITY: f64 = 0.12;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingSimilarityIndex {
    version: u32,
    entries: BTreeMap<String, Neighbors>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Neighbors {
    revision: String,
    candidates: Vec<Neighbor>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Neighbor {
    asset_id: String,
    revision: String,
    locator: String,
    excerpt: String,
    source_locator: String,
    source_excerpt: String,
    shared_terms: Vec<String>,
}

pub fn reading_similar_practice(
    conn: &Connection,
    asset_id: &str,
    expected_revision: Option<&str>,
    index: &ReadingSimilarityIndex,
) -> DbResult<ReadingSimilarPracticeResult> {
    let mut result = ReadingSimilarPracticeResult {
        asset_id: asset_id.to_owned(),
        status: Status::Unavailable,
        recommendations: Vec::new(),
    };
    if index.version != INDEX_VERSION {
        return Ok(result);
    }
    let Some(neighbors) = index.entries.get(asset_id) else {
        return Ok(result);
    };
    if expected_revision.is_some_and(|revision| revision != neighbors.revision)
        || verified_asset(conn, asset_id, &neighbors.revision).is_none()
    {
        result.status = Status::Stale;
        return Ok(result);
    }
    let mut seen = HashSet::from([asset_id]);
    for candidate in &neighbors.candidates {
        if !seen.insert(candidate.asset_id.as_str()) {
            continue;
        }
        let Some(asset) = verified_asset(conn, &candidate.asset_id, &candidate.revision) else {
            continue;
        };
        result.recommendations.push(ReadingSimilarPractice {
            asset_id: asset.id,
            title: asset.title,
            revision: asset.fingerprint,
            locator: candidate.locator.clone(),
            excerpt: candidate.excerpt.clone(),
            source_locator: candidate.source_locator.clone(),
            source_excerpt: candidate.source_excerpt.clone(),
            shared_terms: candidate.shared_terms.clone(),
        });
        if result.recommendations.len() == LOOKUP_LIMIT {
            break;
        }
    }
    result.status = if result.recommendations.is_empty() {
        Status::NoMatch
    } else {
        Status::Ready
    };
    Ok(result)
}

pub fn reading_similar_practice_for_attempt(
    conn: &Connection,
    attempt_id: &str,
    index: &ReadingSimilarityIndex,
) -> DbResult<ReadingSimilarPracticeResult> {
    let attempt: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT asset_id, submitted_asset_fingerprint
         FROM attempts WHERE id = ?1 AND activity = 'reading' AND status = 'completed'
           AND asset_id IS NOT NULL",
            [attempt_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    match attempt {
        Some((asset, Some(revision))) => {
            reading_similar_practice(conn, &asset, Some(&revision), index)
        }
        Some((asset_id, None)) => Ok(ReadingSimilarPracticeResult {
            asset_id,
            status: Status::Unavailable,
            recommendations: Vec::new(),
        }),
        None => Err(DbError::Validation(
            "completed reading attempt not found".into(),
        )),
    }
}

fn verified_asset(
    conn: &Connection,
    id: &str,
    revision: &str,
) -> Option<ielts_domain::dto::PracticeAssetV2> {
    let asset = get_practice_asset(conn, id).ok()?;
    if asset.fingerprint != revision
        || asset.pdf_only
        || asset.source_kind != ielts_domain::AssetSourceKind::Builtin
    {
        return None;
    }
    // Verify the live payload as well as the catalog row. An edited or missing
    // file must not appear next to an excerpt from a different revision.
    let loaded = load_practice_asset_payload(conn, id).ok()?;
    (loaded.asset.fingerprint == revision).then_some(loaded.asset)
}

type Counts = BTreeMap<String, usize>;
type Vector = Vec<(String, f64)>;

struct Passage {
    segment: PracticeLibrarySegment,
    vector: Vector,
}

struct Material {
    id: String,
    revision: String,
    vector: Vector,
    passages: Vec<Passage>,
}

struct RawMaterial {
    id: String,
    revision: String,
    terms: Counts,
    passages: Vec<(PracticeLibrarySegment, Counts)>,
}

/// Run once when packaging, using exactly the payloads the production seeder
/// accepts. The installed app only reads the small precomputed neighbor index.
pub fn build_reading_similarity_index(pack_dir: &Path) -> DbResult<ReadingSimilarityIndex> {
    let mut conn = Connection::open_in_memory()?;
    crate::migrate(&mut conn)?;
    seed_builtin_reading_pack(&conn, pack_dir)?;
    let mut assets = crate::list_assets(&conn, Some(Activity::Reading))?;
    assets.sort_by(|left, right| left.id.cmp(&right.id));
    let raw = assets
        .into_iter()
        .map(|entry| {
            let loaded = load_practice_asset_payload(&conn, &entry.id)?;
            let mut terms = Counts::new();
            let mut passages = Vec::new();
            for segment in extract_practice_library_segments(&loaded.payload, Activity::Reading) {
                if segment.kind != PracticeLibraryEvidenceKind::Passage
                    || segment.text.starts_with("You should spend")
                {
                    continue;
                }
                let counts = terms_in(&segment.text);
                if counts.len() < 12 {
                    continue;
                }
                for (term, count) in &counts {
                    *terms.entry(term.clone()).or_default() += count;
                }
                passages.push((segment, counts));
            }
            Ok(RawMaterial {
                id: entry.id,
                revision: entry.fingerprint,
                terms,
                passages,
            })
        })
        .collect::<DbResult<Vec<_>>>()?;

    let mut document_frequencies = Counts::new();
    for material in &raw {
        for term in material.terms.keys() {
            *document_frequencies.entry(term.clone()).or_default() += 1;
        }
    }
    let material_count = raw.len();
    let idf = |term: &str| {
        let docs = document_frequencies.get(term).copied().unwrap_or(0);
        ((material_count + 1) as f64 / (docs + 1) as f64).ln() + 1.0
    };
    let corpus = raw
        .into_iter()
        .map(|raw| Material {
            id: raw.id,
            revision: raw.revision,
            vector: vector(raw.terms, &idf),
            passages: raw
                .passages
                .into_iter()
                .map(|(segment, counts)| Passage {
                    segment,
                    vector: vector(counts, &idf),
                })
                .collect(),
        })
        .collect::<Vec<_>>();
    let entries = corpus
        .iter()
        .map(|source| {
            let candidates = neighbors_for(source, &corpus, &idf);
            (
                source.id.clone(),
                Neighbors {
                    revision: source.revision.clone(),
                    candidates,
                },
            )
        })
        .collect();
    Ok(ReadingSimilarityIndex {
        version: INDEX_VERSION,
        entries,
    })
}

fn neighbors_for(
    source: &Material,
    corpus: &[Material],
    idf: &impl Fn(&str) -> f64,
) -> Vec<Neighbor> {
    let mut candidates = corpus
        .iter()
        .filter_map(|target| {
            if source.id == target.id || source.revision == target.revision {
                return None;
            }
            let similarity = dot(&source.vector, &target.vector);
            if similarity < MIN_DOCUMENT_SIMILARITY || is_duplicate(source, target, similarity) {
                return None;
            }
            Some((similarity, target))
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|(left, _), (right, _)| score_order(*left, *right));

    let mut supported = Vec::new();
    for (material_score, target) in candidates.into_iter().take(CANDIDATE_LIMIT) {
        if let Some((passage_score, left, right, terms)) = supporting_passages(source, target, idf)
        {
            supported.push((
                material_score * 0.85 + passage_score * 0.15,
                target,
                left,
                right,
                terms,
            ));
        }
    }
    supported.sort_by(|(left, ..), (right, ..)| score_order(*left, *right));
    let mut selected = Vec::<&Material>::new();
    let mut result = Vec::new();
    for (_, target, left, right, terms) in supported {
        if selected
            .iter()
            .any(|other| is_duplicate(other, target, dot(&other.vector, &target.vector)))
        {
            continue;
        }
        selected.push(target);
        result.push(Neighbor {
            asset_id: target.id.clone(),
            revision: target.revision.clone(),
            locator: right.segment.locator.clone(),
            excerpt: preview(&right.segment.text, &terms),
            source_locator: left.segment.locator.clone(),
            source_excerpt: preview(&left.segment.text, &terms),
            shared_terms: terms,
        });
        if result.len() == PRECOMPUTED_LIMIT {
            break;
        }
    }
    result
}

fn is_duplicate(left: &Material, right: &Material, cosine: f64) -> bool {
    if left.revision == right.revision || cosine > 0.98 {
        return true;
    }
    if cosine < 0.85 {
        return false;
    }
    let shared = overlap(&left.vector, &right.vector).count();
    let union = left.vector.len() + right.vector.len() - shared;
    shared * 10 >= union * 7
}

fn supporting_passages<'a>(
    source: &'a Material,
    target: &'a Material,
    idf: &impl Fn(&str) -> f64,
) -> Option<(f64, &'a Passage, &'a Passage, Vec<String>)> {
    let mut best: Option<(f64, &Passage, &Passage, Vec<String>)> = None;
    for left in &source.passages {
        for right in &target.passages {
            let score = dot(&left.vector, &right.vector);
            if score < MIN_PASSAGE_SIMILARITY
                || best.as_ref().is_some_and(|(best, ..)| score <= *best)
            {
                continue;
            }
            let mut terms = overlap(&left.vector, &right.vector)
                .filter(|(term, ..)| idf(term) >= 2.5)
                .map(|(term, x, y)| (x * y, term.to_owned()))
                .collect::<Vec<_>>();
            if terms.len() < 3 {
                continue;
            }
            terms.sort_by(|(left, _), (right, _)| score_order(*left, *right));
            let terms = terms.into_iter().take(5).map(|(_, term)| term).collect();
            best = Some((score, left, right, terms));
        }
    }
    best
}

fn score_order(left: f64, right: f64) -> Ordering {
    // Round at the comparison boundary so floating-point noise does not
    // reorder effectively equal candidates between release platforms.
    (right * 1e8).round().total_cmp(&(left * 1e8).round())
}

fn vector(counts: Counts, idf: &impl Fn(&str) -> f64) -> Vector {
    let mut result = counts
        .into_iter()
        .map(|(term, count)| {
            let weight = (1.0 + (count as f64).ln()) * idf(&term);
            (term, weight)
        })
        .collect::<Vector>();
    let norm = result
        .iter()
        .map(|(_, weight)| weight * weight)
        .sum::<f64>()
        .sqrt();
    for (_, weight) in &mut result {
        *weight /= norm;
    }
    result
}

fn dot(left: &Vector, right: &Vector) -> f64 {
    overlap(left, right).map(|(_, a, b)| a * b).sum()
}

fn overlap<'a>(left: &'a Vector, right: &'a Vector) -> impl Iterator<Item = (&'a str, f64, f64)> {
    let (mut i, mut j) = (0, 0);
    std::iter::from_fn(move || {
        while let (Some((a, x)), Some((b, y))) = (left.get(i), right.get(j)) {
            match a.cmp(b) {
                Ordering::Less => i += 1,
                Ordering::Greater => j += 1,
                Ordering::Equal => {
                    i += 1;
                    j += 1;
                    return Some((a.as_str(), *x, *y));
                }
            }
        }
        None
    })
}

static WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new("[A-Za-z]{3,}").unwrap());
static STOP_WORDS: LazyLock<BTreeSet<&'static str>> = LazyLock::new(|| {
    "about above across after again against almost also although always among another around because before being below between both came cannot come comes could does doing down during each either enough even every few first found from further gave gets give given gives going gone good had has have having her here herself him himself his however into its itself just keep kind know last later least less like made make many may might more most much must myself near need never next none nor not now often once only other others ought our ourselves out over own rather really same said says second see seem seems seen she should since some something still such take than that the their them themselves then there these they thing things this those though through thus time too took toward under until upon used uses very want was way well were what when where whether which while who whom whose why will with within without would years you your yourself"
        .split_whitespace().collect()
});

fn words(text: &str) -> impl Iterator<Item = (usize, String)> + '_ {
    WORDS.find_iter(text).filter_map(|word| {
        let raw = word.as_str().to_ascii_lowercase();
        if STOP_WORDS.contains(raw.as_str()) {
            return None;
        }
        let term = normalize_word(raw);
        Some((word.start(), term))
    })
}

fn normalize_word(mut word: String) -> String {
    if word.len() > 4 && word.ends_with("ies") {
        word.truncate(word.len() - 3);
        word.push('y');
    } else if word.len() > 4
        && word.ends_with('s')
        && !["ss", "us", "is"]
            .iter()
            .any(|suffix| word.ends_with(suffix))
    {
        word.pop();
    }
    word
}

fn terms_in(text: &str) -> Counts {
    let mut result = Counts::new();
    for (_, term) in words(text) {
        *result.entry(term).or_default() += 1;
    }
    result
}

fn preview(text: &str, terms: &[String]) -> String {
    // Center the preview at the earliest strong shared term and retain exact
    // visible text, with omitted context marked at either edge.
    let focus = words(text)
        .find(|(_, word)| terms.contains(word))
        .map(|(start, _)| start)
        .unwrap_or(0);
    let start = text[..focus]
        .char_indices()
        .rev()
        .nth(83)
        .map(|(start, _)| start)
        .unwrap_or(0);
    let end = text[start..]
        .char_indices()
        .nth(236)
        .map(|(end, _)| start + end)
        .unwrap_or(text.len());
    let prefix = if start == 0 { "" } else { "…" };
    let suffix = if end == text.len() { "" } else { "…" };
    format!("{prefix}{}{suffix}", text[start..end].trim())
}
