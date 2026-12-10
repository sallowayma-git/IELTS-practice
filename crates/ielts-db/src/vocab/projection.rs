//! Bounded vocabulary projection for the AI coach.
//!
//! The coach never reads the vocabulary tables. This module folds review
//! state, the answer log and hit locations into small, size-limited aggregates
//! keyed by the static word dimensions of `assets/wordlists/word_dimensions.json`.
//! Pure reads: nothing here writes.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::normalize_term;
use crate::sqlite::{DbError, DbResult};

const WINDOW_DAYS: i64 = 30;
const WEAK_LAPSES: u32 = 3;
const WEAK_MIN_ANSWERS: u32 = 5;
const WEAK_ERROR_SHARE: f64 = 0.4;
const MASTERED_INTERVAL_DAYS: f64 = 21.0;
const MIN_BUCKET_LEARNED: u32 = 3;
const MAX_DIMENSIONS: usize = 20;
const MAX_WEAKEST: usize = 3;
const MAX_WEAK_WORDS: usize = 8;
const MAX_SOURCES: usize = 3;
const MAX_TERMS: usize = 20;
const MAX_PASSAGE_TERMS: usize = 10;
const MAX_PASSAGE_TOPICS: usize = 3;
const MIN_TOKEN_LEN: usize = 3;
const SPELLING_NAMESPACE: &str = "vocabulary-spelling";
const PREFERENCES_NAMESPACE: &str = "frontend-preferences";
const READING_OCCURRENCES_KEY: &str = "reading-vocabulary-occurrences";
const KNOWN_POS: [&str; 8] = ["n", "v", "adj", "adv", "prep", "conj", "pron", "other"];
const INFLECTIONS: [&str; 5] = ["es", "s", "ed", "ing", "ly"];

// ---- static word dimensions --------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WordDimensions {
    pub level: Option<u8>,
    pub long: bool,
    pub topics: Vec<u8>,
    pub pos: Option<String>,
    pub affixes: Vec<String>,
    pub exams: Vec<String>,
    pub rank: Option<u32>,
}

#[derive(Deserialize)]
struct RawWord {
    l: Option<u8>,
    r: Option<u32>,
    #[serde(default)]
    g: u8,
    p: Option<String>,
    #[serde(default)]
    x: Vec<String>,
    #[serde(default)]
    e: Vec<String>,
    #[serde(default)]
    t: Vec<u8>,
}

#[derive(Deserialize)]
struct RawTable {
    levels: BTreeMap<String, String>,
    topics: BTreeMap<String, String>,
    words: HashMap<String, RawWord>,
}

#[derive(Default)]
struct Table {
    levels: HashMap<u8, String>,
    topics: HashMap<u8, String>,
    words: HashMap<String, WordDimensions>,
}

fn numbered(names: BTreeMap<String, String>) -> HashMap<u8, String> {
    names.into_iter().filter_map(|(id, name)| Some((id.parse().ok()?, name))).collect()
}

impl From<RawWord> for WordDimensions {
    fn from(raw: RawWord) -> Self {
        WordDimensions {
            level: raw.l,
            long: raw.g == 1,
            topics: raw.t,
            pos: raw.p,
            affixes: raw.x,
            exams: raw.e,
            rank: raw.r,
        }
    }
}

impl From<RawTable> for Table {
    fn from(raw: RawTable) -> Self {
        Table {
            levels: numbered(raw.levels),
            topics: numbered(raw.topics),
            words: raw.words.into_iter().map(|(term, word)| (term, word.into())).collect(),
        }
    }
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let text = include_str!("../../../../assets/wordlists/word_dimensions.json");
        serde_json::from_str::<RawTable>(text).map(Table::from).unwrap_or_default()
    })
}

pub fn word_dimensions(term: &str) -> Option<&'static WordDimensions> {
    table().words.get(&normalize_term(term))
}

fn topic_name(id: u8) -> Option<&'static str> {
    table().topics.get(&id).map(String::as_str)
}

fn level_label(level: u8) -> String {
    match table().levels.get(&level) {
        Some(name) => format!("L{level} {name}"),
        None => format!("L{level}"),
    }
}

/// e.g. `["L3 雅思核心", "话题·环境生态", "长词"]`.
pub fn dimension_labels(dims: &WordDimensions) -> Vec<String> {
    let mut labels: Vec<String> = dims.level.map(level_label).into_iter().collect();
    let topics = dims.topics.iter().filter_map(|id| topic_name(*id));
    labels.extend(topics.map(|name| format!("话题·{name}")));
    if dims.long {
        labels.push("长词".into());
    }
    labels
}

/// The readable label of a bucket key, or `None` when the key is not a bucket.
fn bucket_label(key: &str) -> Option<String> {
    let Some((family, value)) = key.split_once(':') else {
        return (key == "long").then(|| "长词".to_owned());
    };
    match family {
        "topic" => topic_name(value.parse().ok()?).map(|name| format!("话题·{name}")),
        "level" => {
            let level = value.parse().ok()?;
            table().levels.contains_key(&level).then(|| level_label(level))
        }
        "pos" => KNOWN_POS.contains(&value).then(|| format!("词性·{value}")),
        "affix" => is_affix(value).then(|| format!("词缀·{value}")),
        "mode" => mode_label(value).map(str::to_owned),
        _ => None,
    }
}

fn is_affix(value: &str) -> bool {
    (2..=12).contains(&value.len()) && (value.starts_with('-') || value.ends_with('-'))
}

fn mode_label(mode: &str) -> Option<&'static str> {
    match mode {
        "recognition" => Some("认读"),
        "spelling" => Some("拼写"),
        "listening" => Some("听写"),
        _ => None,
    }
}

// ---- public shapes -------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabHit {
    /// "reading" | "listening" | "writing" | "practice"
    pub kind: String,
    pub asset_id: Option<String>,
    pub question_id: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastAnswer {
    pub answered_at: String,
    pub grade: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TermState {
    pub term: String,
    /// "unseen" | "new" | "learning" | "mastered" | "weak"
    pub status: String,
    pub labels: Vec<String>,
    pub lapses: u32,
    pub interval_days: f64,
    pub last_answer: Option<LastAnswer>,
    /// At most 3.
    pub sources: Vec<VocabHit>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DimensionStat {
    /// "topic:1" | "level:4" | "long" | "pos:v" | "affix:-tion" | "mode:recognition" | ...
    pub key: String,
    pub label: String,
    pub learned: u32,
    pub mastered: u32,
    pub weak: u32,
    /// Wrong / total answers in the last 30 days for words in the bucket.
    pub error_rate: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyProjection {
    pub learned: u32,
    pub mastered: u32,
    pub learning: u32,
    pub weak: u32,
    pub dimensions: Vec<DimensionStat>,
    pub weakest: Vec<String>,
    pub weak_words: Vec<TermState>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PassageVocabulary {
    /// Top passage topics as `(topic name, word count)`.
    pub topics: Vec<(String, u32)>,
    pub user_words: Vec<TermState>,
    /// Names from `topics` that are also among the learner's weakest dimensions.
    pub weak_topic_match: Vec<String>,
}

// ---- per-word judgement ---------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    New,
    Learning,
    Mastered,
    Weak,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::New => "new",
            Status::Learning => "learning",
            Status::Mastered => "mastered",
            Status::Weak => "weak",
        }
    }
}

/// Answer-log facts of one word in the recent window.
#[derive(Clone, Copy, Default)]
struct AnswerStats {
    total: u32,
    wrong: u32,
    recognition_miss: bool,
    spelling_miss: bool,
}

impl AnswerStats {
    fn error_rate(&self) -> f64 {
        if self.total == 0 { 0.0 } else { f64::from(self.wrong) / f64::from(self.total) }
    }

    fn is_weak(&self) -> bool {
        self.total >= WEAK_MIN_ANSWERS && self.error_rate() >= WEAK_ERROR_SHARE
    }
}

/// The collapsed review state of one item, whatever list it was reviewed in.
struct Word {
    id: String,
    term: String,
    normalized: String,
    source_asset_id: Option<String>,
    reviewed: bool,
    lapses: u32,
    interval_days: f64,
}

struct Entry {
    word: Word,
    status: Status,
    stats: AnswerStats,
    dims: Option<&'static WordDimensions>,
    listening: bool,
}

/// `(asset id, question id)` of the latest listening spelling miss of a word.
type ListeningHit = (Option<String>, Option<String>);

struct Evidence {
    answers: HashMap<String, AnswerStats>,
    listening: HashMap<String, ListeningHit>,
}

fn instant(now_ms: i64) -> DbResult<DateTime<Utc>> {
    DateTime::from_timestamp_millis(now_ms)
        .ok_or_else(|| DbError::Validation("invalid timestamp".into()))
}

fn judge(word: Word, evidence: &Evidence) -> Entry {
    let stats = evidence.answers.get(&word.id).copied().unwrap_or_default();
    let weak = word.lapses >= WEAK_LAPSES || stats.is_weak();
    let status = if !word.reviewed {
        Status::New
    } else if weak {
        Status::Weak
    } else if word.interval_days >= MASTERED_INTERVAL_DAYS {
        Status::Mastered
    } else {
        Status::Learning
    };
    let dims = table().words.get(&word.normalized);
    let listening = evidence.listening.contains_key(&word.id);
    Entry { word, status, stats, dims, listening }
}

/// Weak first, then the higher error rate, then more lapses, then by term.
fn weakness_order(a: &Entry, b: &Entry) -> Ordering {
    let weak = |entry: &Entry| entry.status == Status::Weak;
    weak(b)
        .cmp(&weak(a))
        .then_with(|| b.stats.error_rate().total_cmp(&a.stats.error_rate()))
        .then_with(|| b.word.lapses.cmp(&a.word.lapses))
        .then_with(|| a.word.normalized.cmp(&b.word.normalized))
}

// ---- storage reads -------------------------------------------------------------------

/// One row per item: the latest-reviewed row's interval, the max lapses of all rows.
fn word_sql(join: &str, filter: &str) -> String {
    format!(
        "WITH latest AS (
           SELECT item_id, interval_days, last_reviewed_at,
                  MAX(lapses) OVER (PARTITION BY item_id) AS lapses,
                  ROW_NUMBER() OVER (
                    PARTITION BY item_id ORDER BY julianday(last_reviewed_at) DESC, list_id DESC
                  ) AS rank
             FROM vocabulary_review_state WHERE last_reviewed_at IS NOT NULL
         )
         SELECT v.id, v.term, v.normalized_term, v.source_asset_id,
                latest.item_id IS NOT NULL, COALESCE(latest.lapses, 0), COALESCE(latest.interval_days, 0)
           FROM vocabulary_items v {join} latest ON latest.item_id = v.id AND latest.rank = 1 {filter}"
    )
}

fn map_word(row: &Row) -> rusqlite::Result<Word> {
    Ok(Word {
        id: row.get(0)?,
        term: row.get(1)?,
        normalized: row.get(2)?,
        source_asset_id: row.get(3)?,
        reviewed: row.get(4)?,
        lapses: row.get(5)?,
        interval_days: row.get(6)?,
    })
}

fn reviewed_entries(conn: &Connection, evidence: &Evidence) -> DbResult<Vec<Entry>> {
    let mut query = conn.prepare(&word_sql("JOIN", ""))?;
    let words = query.query_map([], map_word)?.collect::<Result<Vec<_>, _>>()?;
    Ok(words.into_iter().map(|word| judge(word, evidence)).collect())
}

fn entry_for_term(conn: &Connection, normalized: &str, evidence: &Evidence) -> DbResult<Option<Entry>> {
    let sql = word_sql("LEFT JOIN", "WHERE v.normalized_term = ?1 ORDER BY v.created_at, v.id LIMIT 1");
    let word = conn.query_row(&sql, [normalized], map_word).optional()?;
    Ok(word.map(|word| judge(word, evidence)))
}

fn answer_stats(conn: &Connection, now: DateTime<Utc>) -> DbResult<HashMap<String, AnswerStats>> {
    let from = (now - Duration::days(WINDOW_DAYS)).to_rfc3339();
    let mut query = conn.prepare(
        "SELECT item_id, COUNT(*), COALESCE(SUM(grade = 0), 0),
                MAX(recognition = 0), MAX(spelling_misses > 0 OR skipped = 1)
           FROM vocabulary_answer_log
          WHERE answer_mode = 'review' AND julianday(answered_at) >= julianday(?1)
          GROUP BY item_id",
    )?;
    let rows = query.query_map([from], |row| {
        let stats = AnswerStats {
            total: row.get(1)?,
            wrong: row.get(2)?,
            recognition_miss: row.get::<_, i64>(3)? != 0,
            spelling_miss: row.get::<_, i64>(4)? != 0,
        };
        Ok((row.get::<_, String>(0)?, stats))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn listening_evidence(conn: &Connection) -> DbResult<HashMap<String, ListeningHit>> {
    let mut query = conn.prepare(
        "SELECT key, json_extract(value_json, '$.assetId'), json_extract(value_json, '$.last.questionId')
           FROM settings
          WHERE namespace = ?1 AND COALESCE(json_extract(value_json, '$.count'), 0) > 0",
    )?;
    let rows = query.query_map([SPELLING_NAMESPACE], |row| {
        let asset: Option<String> = row.get(1)?;
        let question: Option<String> = row.get(2)?;
        Ok((row.get::<_, String>(0)?, (asset, question)))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn load_evidence(conn: &Connection, now: DateTime<Utc>) -> DbResult<Evidence> {
    Ok(Evidence { answers: answer_stats(conn, now)?, listening: listening_evidence(conn)? })
}

fn last_answer(conn: &Connection, item_id: &str) -> DbResult<Option<LastAnswer>> {
    Ok(conn
        .query_row(
            "SELECT answered_at, grade FROM vocabulary_answer_log
              WHERE item_id = ?1 AND answer_mode = 'review'
              ORDER BY answered_at DESC, id DESC LIMIT 1",
            [item_id],
            |row| Ok(LastAnswer { answered_at: row.get(0)?, grade: row.get(1)? }),
        )
        .optional()?)
}

// ---- hit sources ------------------------------------------------------------------------

fn activity_kind(activity: &str, default: &str) -> String {
    let known = ["reading", "listening", "writing"];
    known.iter().find(|kind| **kind == activity).copied().unwrap_or(default).to_owned()
}

/// A hit on a practice asset; kind and label come from `practice_assets` when it is there.
fn asset_hit(
    conn: &Connection,
    default_kind: &str,
    asset_id: &str,
    question_id: Option<String>,
    label: Option<String>,
) -> DbResult<VocabHit> {
    let asset: Option<(String, String)> = conn
        .query_row("SELECT activity, title FROM practice_assets WHERE id = ?1", [asset_id], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    let (kind, title) = match asset {
        Some((activity, title)) => (activity_kind(&activity, default_kind), Some(title)),
        None => (default_kind.to_owned(), None),
    };
    Ok(VocabHit {
        kind,
        asset_id: Some(asset_id.to_owned()),
        question_id,
        label: label.or(title),
    })
}

/// Item ids a reading source still holds: manual picks and occurrences, minus excluded.
fn source_item_ids(source: &Value) -> HashSet<String> {
    let strings = |value: &Value| -> Vec<String> {
        value.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
    };
    let occurrences = source["occurrences"].as_array().into_iter().flatten();
    let mut ids: HashSet<String> = strings(&source["manual"]).into_iter().collect();
    ids.extend(occurrences.filter_map(|row| row["itemId"].as_str()).map(str::to_owned));
    for excluded in strings(&source["excluded"]) {
        ids.remove(&excluded);
    }
    ids
}

fn source_hits(
    conn: &Connection,
    key: &str,
    source: &Value,
    wanted: &HashSet<&str>,
    out: &mut HashMap<String, Vec<VocabHit>>,
) -> DbResult<()> {
    let Ok((activity, asset_id)) = serde_json::from_str::<(String, String)>(key) else {
        return Ok(());
    };
    let label = source["sourceTitle"].as_str().map(str::to_owned);
    let kind = activity_kind(&activity, "reading");
    for id in source_item_ids(source).into_iter().filter(|id| wanted.contains(id.as_str())) {
        let hits = out.entry(id).or_default();
        if hits.len() < MAX_SOURCES {
            hits.push(asset_hit(conn, &kind, &asset_id, None, label.clone())?);
        }
    }
    Ok(())
}

/// Reading-highlight occurrences of the wanted items, by item id.
fn reading_hits(conn: &Connection, entries: &[Entry]) -> DbResult<HashMap<String, Vec<VocabHit>>> {
    let mut out = HashMap::new();
    let stored = crate::get_setting(conn, PREFERENCES_NAMESPACE, READING_OCCURRENCES_KEY)?;
    let Some(sources) = stored.as_ref().and_then(|entry| entry.value.as_object()) else {
        return Ok(out);
    };
    let wanted: HashSet<&str> = entries.iter().map(|entry| entry.word.id.as_str()).collect();
    for (key, source) in sources {
        source_hits(conn, key, source, &wanted, &mut out)?;
    }
    Ok(out)
}

fn push_unique(hits: &mut Vec<VocabHit>, hit: VocabHit) {
    let same = |other: &VocabHit| {
        (&other.kind, &other.asset_id, &other.question_id) == (&hit.kind, &hit.asset_id, &hit.question_id)
    };
    if !hits.iter().any(same) {
        hits.push(hit);
    }
}

/// Practice capture first, then listening evidence, then reading occurrences.
fn collect_hits(
    conn: &Connection,
    entry: &Entry,
    evidence: &Evidence,
    reading: Option<&Vec<VocabHit>>,
) -> DbResult<Vec<VocabHit>> {
    let mut hits = Vec::new();
    if let Some(asset) = &entry.word.source_asset_id {
        push_unique(&mut hits, asset_hit(conn, "practice", asset, None, None)?);
    }
    let listening = evidence.listening.get(&entry.word.id);
    if let Some((Some(asset), question)) = listening {
        push_unique(&mut hits, asset_hit(conn, "listening", asset, question.clone(), None)?);
    }
    for hit in reading.into_iter().flatten() {
        push_unique(&mut hits, hit.clone());
    }
    hits.truncate(MAX_SOURCES);
    Ok(hits)
}

// ---- TermState -----------------------------------------------------------------------------

fn term_states(conn: &Connection, entries: &[Entry], evidence: &Evidence) -> DbResult<Vec<TermState>> {
    let reading = reading_hits(conn, entries)?;
    let mut states = Vec::with_capacity(entries.len());
    for entry in entries {
        let sources = collect_hits(conn, entry, evidence, reading.get(&entry.word.id))?;
        states.push(TermState {
            term: entry.word.term.clone(),
            status: entry.status.as_str().to_owned(),
            labels: entry.dims.map(dimension_labels).unwrap_or_default(),
            lapses: entry.word.lapses,
            interval_days: entry.word.interval_days,
            last_answer: last_answer(conn, &entry.word.id)?,
            sources,
        });
    }
    Ok(states)
}

fn unseen_state(term: &str) -> TermState {
    TermState {
        term: term.to_owned(),
        status: "unseen".into(),
        labels: word_dimensions(term).map(dimension_labels).unwrap_or_default(),
        lapses: 0,
        interval_days: 0.0,
        last_answer: None,
        sources: Vec::new(),
    }
}

fn top_states(conn: &Connection, mut entries: Vec<Entry>, evidence: &Evidence, limit: usize) -> DbResult<Vec<TermState>> {
    entries.sort_by(weakness_order);
    entries.truncate(limit);
    term_states(conn, &entries, evidence)
}

// ---- dimension buckets -------------------------------------------------------------------------

fn dimension_keys(dims: &WordDimensions) -> Vec<String> {
    let mut keys: Vec<String> = dims.topics.iter().map(|id| format!("topic:{id}")).collect();
    keys.extend(dims.level.map(|level| format!("level:{level}")));
    if dims.long {
        keys.push("long".into());
    }
    keys.extend(dims.pos.iter().map(|pos| format!("pos:{pos}")));
    keys.extend(dims.affixes.iter().map(|affix| format!("affix:{affix}")));
    keys
}

fn mode_keys(entry: &Entry) -> Vec<String> {
    let modes = [
        (entry.stats.recognition_miss, "mode:recognition"),
        (entry.stats.spelling_miss, "mode:spelling"),
        (entry.listening, "mode:listening"),
    ];
    modes.iter().filter(|(hit, _)| *hit).map(|(_, key)| (*key).to_owned()).collect()
}

fn bucket_keys(entry: &Entry) -> Vec<String> {
    let mut keys = entry.dims.map(dimension_keys).unwrap_or_default();
    keys.extend(mode_keys(entry));
    keys
}

#[derive(Default)]
struct Tally {
    learned: u32,
    mastered: u32,
    weak: u32,
    answers: u32,
    wrong: u32,
}

fn tally_buckets(entries: &[Entry]) -> BTreeMap<String, Tally> {
    let mut buckets: BTreeMap<String, Tally> = BTreeMap::new();
    for entry in entries {
        for key in bucket_keys(entry) {
            let tally = buckets.entry(key).or_default();
            tally.learned += 1;
            tally.mastered += u32::from(entry.status == Status::Mastered);
            tally.weak += u32::from(entry.status == Status::Weak);
            tally.answers += entry.stats.total;
            tally.wrong += entry.stats.wrong;
        }
    }
    buckets
}

fn dimension_stat(key: String, tally: Tally) -> Option<DimensionStat> {
    let error_rate = if tally.answers == 0 { 0.0 } else { f64::from(tally.wrong) / f64::from(tally.answers) };
    Some(DimensionStat {
        label: bucket_label(&key)?,
        key,
        learned: tally.learned,
        mastered: tally.mastered,
        weak: tally.weak,
        error_rate,
    })
}

fn weak_share(stat: &DimensionStat) -> f64 {
    f64::from(stat.weak) / f64::from(stat.learned.max(1))
}

fn dimension_stats(entries: &[Entry]) -> Vec<DimensionStat> {
    let mut stats: Vec<DimensionStat> = tally_buckets(entries)
        .into_iter()
        .filter(|(_, tally)| tally.learned >= MIN_BUCKET_LEARNED)
        .filter_map(|(key, tally)| dimension_stat(key, tally))
        .collect();
    stats.sort_by(|a, b| {
        weak_share(b)
            .total_cmp(&weak_share(a))
            .then_with(|| b.error_rate.total_cmp(&a.error_rate))
            .then_with(|| a.key.cmp(&b.key))
    });
    stats.truncate(MAX_DIMENSIONS);
    stats
}

fn count_status(entries: &[Entry], status: Status) -> u32 {
    entries.iter().filter(|entry| entry.status == status).count() as u32
}

// ---- public queries ----------------------------------------------------------------------------------

pub fn vocabulary_projection(conn: &Connection, now_ms: i64) -> DbResult<VocabularyProjection> {
    let evidence = load_evidence(conn, instant(now_ms)?)?;
    let entries = reviewed_entries(conn, &evidence)?;
    let dimensions = dimension_stats(&entries);
    let weakest = dimensions
        .iter()
        .filter(|stat| stat.weak > 0 || stat.error_rate > 0.0)
        .take(MAX_WEAKEST)
        .map(|stat| stat.label.clone())
        .collect();
    let projection = VocabularyProjection {
        learned: entries.len() as u32,
        mastered: count_status(&entries, Status::Mastered),
        learning: count_status(&entries, Status::Learning),
        weak: count_status(&entries, Status::Weak),
        dimensions,
        weakest,
        weak_words: Vec::new(),
    };
    let weak: Vec<Entry> = entries.into_iter().filter(|entry| entry.status == Status::Weak).collect();
    let weak_words = top_states(conn, weak, &evidence, MAX_WEAK_WORDS)?;
    Ok(VocabularyProjection { weak_words, ..projection })
}

pub fn vocabulary_state_for_terms(
    conn: &Connection,
    terms: &[String],
    now_ms: i64,
    limit: usize,
) -> DbResult<Vec<TermState>> {
    let evidence = load_evidence(conn, instant(now_ms)?)?;
    let mut seen = HashSet::new();
    let wanted: Vec<String> = terms
        .iter()
        .map(|term| normalize_term(term))
        .filter(|term| !term.is_empty() && seen.insert(term.clone()))
        .take(limit.clamp(1, MAX_TERMS))
        .collect();
    let mut found = Vec::new();
    for term in &wanted {
        found.extend(entry_for_term(conn, term, &evidence)?);
    }
    let mut states: HashMap<String, TermState> = term_states(conn, &found, &evidence)?
        .into_iter()
        .map(|state| (normalize_term(&state.term), state))
        .collect();
    Ok(wanted
        .iter()
        .map(|term| states.remove(term).unwrap_or_else(|| unseen_state(term)))
        .collect())
}

pub fn vocabulary_terms_by_dimension(
    conn: &Connection,
    key: &str,
    now_ms: i64,
    limit: usize,
) -> DbResult<Vec<TermState>> {
    if bucket_label(key).is_none() {
        return Err(DbError::Validation(format!("unknown vocabulary dimension: {key}")));
    }
    let evidence = load_evidence(conn, instant(now_ms)?)?;
    let members = reviewed_entries(conn, &evidence)?
        .into_iter()
        .filter(|entry| bucket_keys(entry).iter().any(|own| own == key))
        .collect();
    top_states(conn, members, &evidence, limit.clamp(1, MAX_TERMS))
}

// ---- passage overlap ---------------------------------------------------------------------------------

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|token| token.len() >= MIN_TOKEN_LEN)
        .map(str::to_ascii_lowercase)
        .collect()
}

/// The token itself, then its stems after stripping an inflection (also with `e` restored).
fn candidate_forms(token: &str) -> Vec<String> {
    let mut forms = vec![token.to_owned()];
    for suffix in INFLECTIONS {
        let stem = token.strip_suffix(suffix).filter(|stem| stem.len() >= MIN_TOKEN_LEN);
        if let Some(stem) = stem {
            forms.push(stem.to_owned());
            forms.push(format!("{stem}e"));
        }
    }
    forms
}

/// Top passage topics `(id, name, words)`: every table-known token adds its topics.
fn passage_topics(tokens: &[String]) -> Vec<(u8, String, u32)> {
    let mut counts: BTreeMap<u8, u32> = BTreeMap::new();
    for dims in tokens.iter().filter_map(|token| table().words.get(token)) {
        for id in &dims.topics {
            *counts.entry(*id).or_default() += 1;
        }
    }
    let mut named: Vec<(u8, String, u32)> = counts
        .into_iter()
        .filter_map(|(id, count)| Some((id, topic_name(id)?.to_owned(), count)))
        .collect();
    named.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    named.truncate(MAX_PASSAGE_TOPICS);
    named
}

/// The learner's weak or learning words that occur in the token list, once each.
fn passage_entries(entries: Vec<Entry>, tokens: &[String]) -> Vec<Entry> {
    let mut by_term: HashMap<String, Entry> = entries
        .into_iter()
        .filter(|entry| matches!(entry.status, Status::Weak | Status::Learning))
        .map(|entry| (entry.word.normalized.clone(), entry))
        .collect();
    let mut found = Vec::new();
    for token in tokens {
        let hit = candidate_forms(token).into_iter().find(|form| by_term.contains_key(form));
        found.extend(hit.and_then(|form| by_term.remove(&form)));
    }
    found
}

pub fn passage_vocabulary_overlap(
    conn: &Connection,
    text: &str,
    now_ms: i64,
    limit: usize,
) -> DbResult<PassageVocabulary> {
    let projection = vocabulary_projection(conn, now_ms)?;
    let evidence = load_evidence(conn, instant(now_ms)?)?;
    let tokens = tokens(text);
    let topics = passage_topics(&tokens);
    let weak_topic_match = topics
        .iter()
        .filter(|(id, _, _)| {
            bucket_label(&format!("topic:{id}")).is_some_and(|label| projection.weakest.contains(&label))
        })
        .map(|(_, name, _)| name.clone())
        .collect();
    let found = passage_entries(reviewed_entries(conn, &evidence)?, &tokens);
    Ok(PassageVocabulary {
        topics: topics.into_iter().map(|(_, name, count)| (name, count)).collect(),
        user_words: top_states(conn, found, &evidence, limit.clamp(1, MAX_PASSAGE_TERMS))?,
        weak_topic_match,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrate::migrate;
    use crate::vocab::{record_vocab_answer, upsert_vocab, UpsertVocabCommand};
    use ielts_domain::dto::RecordVocabAnswerCommand;
    use uuid::Uuid;

    fn db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        migrate(&mut conn).unwrap();
        conn
    }

    fn now_ms() -> i64 {
        Utc::now().timestamp_millis()
    }

    fn add_word(conn: &Connection, term: &str) {
        let cmd = UpsertVocabCommand {
            id: Some(term.into()),
            term: term.into(),
            definition: None,
            phonetic: None,
            part_of_speech: None,
            example: None,
            source_asset_id: None,
            source_attempt_id: None,
            tags: vec![],
        };
        upsert_vocab(conn, &cmd).unwrap();
    }

    /// A reviewed word: one global review-state row, as a final answer would leave it.
    fn review(conn: &Connection, term: &str, interval_days: f64, lapses: u32) {
        add_word(conn, term);
        conn.execute(
            "INSERT INTO vocabulary_review_state (item_id, list_id, interval_days, lapses, last_reviewed_at)
             VALUES (?1, '', ?2, ?3, ?4)
             ON CONFLICT(item_id, list_id) DO UPDATE SET interval_days = excluded.interval_days,
               lapses = excluded.lapses, last_reviewed_at = excluded.last_reviewed_at",
            rusqlite::params![term, interval_days, lapses, Utc::now().to_rfc3339()],
        )
        .unwrap();
    }

    fn log_answer(conn: &Connection, term: &str, grade: u8) {
        let cmd = RecordVocabAnswerCommand {
            request_id: Uuid::new_v4().to_string(),
            item_id: term.into(),
            list_id: None,
            session_id: None,
            recognition: grade,
            grade,
            spelling_answer: None,
            spelling_misses: 0,
            skipped: false,
            cycle_type: Some("normal".into()),
            intra_cycles: 1,
            answered_at: None,
            is_final: false,
            intra_grades: None,
        };
        record_vocab_answer(conn, &cmd).unwrap();
    }

    fn state(conn: &Connection, term: &str) -> TermState {
        let terms = [term.to_owned()];
        vocabulary_state_for_terms(conn, &terms, now_ms(), 1).unwrap().remove(0)
    }

    #[test]
    fn word_dimensions_normalize_and_know_the_bundled_words() {
        assert_eq!(word_dimensions("However,").unwrap().level, Some(1));
        assert!(word_dimensions("zzzzqqxx").is_none());
        let labels = dimension_labels(word_dimensions("contaminate").unwrap());
        assert!(labels.contains(&"话题·环境生态".to_owned()));
        assert!(labels.contains(&"长词".to_owned()));
        assert!(labels.iter().any(|label| label.starts_with("L2 ")));
    }

    #[test]
    fn status_follows_lapses_interval_and_recent_answers() {
        let conn = db();
        review(&conn, "lapsed", 2.0, 3);
        review(&conn, "settled", 21.0, 0);
        review(&conn, "fresh", 5.0, 0);
        review(&conn, "wobbly", 5.0, 0);
        add_word(&conn, "untouched");
        for grade in [0, 0, 3, 3, 3] {
            log_answer(&conn, "wobbly", grade);
        }
        assert_eq!(state(&conn, "lapsed").status, "weak");
        assert_eq!(state(&conn, "settled").status, "mastered");
        assert_eq!(state(&conn, "fresh").status, "learning");
        assert_eq!(state(&conn, "wobbly").status, "weak");
        assert_eq!(state(&conn, "untouched").status, "new");
        let unseen = state(&conn, "Nonexistent");
        assert_eq!(unseen.status, "unseen");
        assert_eq!(unseen.term, "nonexistent");
        assert!(state(&conn, "wobbly").last_answer.is_some());
    }

    #[test]
    fn term_lookup_preserves_order_and_clamps_the_limit() {
        let conn = db();
        review(&conn, "bravo", 1.0, 0);
        review(&conn, "alpha", 1.0, 0);
        let terms: Vec<String> = ["bravo", "missing", "alpha"].map(String::from).to_vec();
        let found = vocabulary_state_for_terms(&conn, &terms, now_ms(), 0).unwrap();
        assert_eq!(found.len(), 1);
        let found = vocabulary_state_for_terms(&conn, &terms, now_ms(), 99).unwrap();
        let order: Vec<&str> = found.iter().map(|state| state.term.as_str()).collect();
        assert_eq!(order, ["bravo", "missing", "alpha"]);
    }

    #[test]
    fn projection_is_bounded_and_buckets_need_three_words() {
        let conn = db();
        let topic_words = ["aeration", "aridity", "biodiversity", "climatic", "deplete"];
        for word in topic_words {
            review(&conn, word, 1.0, 4);
        }
        for index in 0..6 {
            review(&conn, &format!("filler{index}"), 30.0, 0);
        }
        let projection = vocabulary_projection(&conn, now_ms()).unwrap();
        assert_eq!(projection.learned, 11);
        assert_eq!(projection.weak, 5);
        assert_eq!(projection.mastered, 6);
        assert_eq!(projection.weak_words.len(), 5);
        assert!(projection.dimensions.iter().all(|stat| stat.learned >= 3));
        assert!(projection.dimensions.iter().any(|stat| stat.key == "topic:1" && stat.weak == 5));
        assert!(projection.weakest.len() <= 3);
        assert!(projection.weakest.len() <= 3);

        for index in 0..10 {
            review(&conn, &format!("hard{index}"), 1.0, 5);
        }
        let projection = vocabulary_projection(&conn, now_ms()).unwrap();
        assert_eq!(projection.weak_words.len(), 8);
    }

    #[test]
    fn terms_by_dimension_rejects_unknown_keys_and_lists_members() {
        let conn = db();
        for word in ["aeration", "aridity"] {
            review(&conn, word, 1.0, 3);
        }
        for key in ["topic:99", "bogus", "mode:telepathy", "affix:tion"] {
            assert!(matches!(
                vocabulary_terms_by_dimension(&conn, key, now_ms(), 5),
                Err(DbError::Validation(_))
            ));
        }
        let members = vocabulary_terms_by_dimension(&conn, "topic:1", now_ms(), 5).unwrap();
        assert_eq!(members.len(), 2);
        assert!(members.iter().all(|state| state.status == "weak"));
        assert!(vocabulary_terms_by_dimension(&conn, "long", now_ms(), 5).unwrap().len() <= 2);
    }

    #[test]
    fn passage_overlap_finds_inflected_learner_words_and_topics() {
        let conn = db();
        review(&conn, "contaminate", 1.0, 3);
        review(&conn, "unrelated", 1.0, 3);
        let text = "Factories contaminated the river. Landfill methane and pollution worsen biodiversity loss.";
        let overlap = passage_vocabulary_overlap(&conn, text, now_ms(), 5).unwrap();
        assert_eq!(overlap.user_words.len(), 1);
        assert_eq!(overlap.user_words[0].term, "contaminate");
        assert_eq!(overlap.topics[0].0, "环境生态");
        assert!(overlap.topics.len() <= 3);
        assert!(overlap.weak_topic_match.is_empty());
    }

    #[test]
    fn candidate_forms_strip_inflections() {
        assert!(candidate_forms("contaminated").contains(&"contaminate".to_owned()));
        assert!(candidate_forms("running").contains(&"runn".to_owned()));
        assert!(candidate_forms("quickly").contains(&"quick".to_owned()));
    }
}
