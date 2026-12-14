//! First-class writing topic aggregate.
//!
//! `practice_assets` remains the only asset identity referenced by attempts;
//! `writing_topics` adds the rich writing-only fields. This prevents the old
//! settings-KV topic bank from becoming a second source of truth.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use ielts_domain::domain::WritingTaskType;
use ielts_domain::dto::{
    ImportWritingTopicsCommand, ListWritingTopicsQuery, UpsertWritingTopicCommand,
    WritingTopicCount, WritingTopicDto, WritingTopicImportReport, WritingTopicPage,
    WritingTopicStatistics,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::safety::with_delete_gate;
use crate::sqlite::{DbError, DbResult};

const MAX_TOPIC_ID_LEN: usize = 160;
const MAX_CATEGORY_LEN: usize = 120;
const MAX_TITLE_JSON_LEN: usize = 64 * 1024;
const MAX_IMPORT_TOPICS: usize = 500;
const MAX_CHART_FACTS_CHARS: usize = 2_000;
const MAX_TOPIC_IMAGE_BYTES: usize = 5 * 1024 * 1024;

/// Outcome of indexing the immutable writing catalog shipped with the app.
/// `preserved` means a user-owned record already claimed the catalog id, so
/// startup deliberately left it intact instead of treating it as a catalog
/// update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinWritingCatalogSeedReport {
    pub declared: usize,
    pub created: u32,
    pub updated: u32,
    pub unchanged: u32,
    pub preserved: u32,
}

#[derive(Debug, Deserialize)]
struct BuiltinWritingCatalog {
    topics: Vec<BuiltinWritingCatalogTopic>,
}

#[derive(Debug, Deserialize)]
struct BuiltinWritingCatalogTopic {
    #[serde(alias = "sourceId")]
    source_id: String,
    #[serde(rename = "type", alias = "taskType", alias = "task_type")]
    task_type: String,
    prompt: String,
    category: String,
    difficulty: u8,
    #[serde(default, alias = "chartFacts")]
    chart_facts: Option<String>,
}

#[derive(Debug)]
struct RawTopic {
    id: String,
    task_type: String,
    category: String,
    difficulty: String,
    title_json: String,
    image_path: Option<String>,
    chart_facts: Option<String>,
    is_official: i64,
    usage_count: i64,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Clone, Copy)]
enum TopicSource {
    User,
    Import,
    /// The bundled catalog seed: the only source allowed to set `is_official`.
    Catalog,
}

impl TopicSource {
    fn asset_source_kind(self, is_official: bool) -> &'static str {
        if is_official {
            "builtin"
        } else {
            match self {
                Self::User => "freeform",
                Self::Import | Self::Catalog => "imported",
            }
        }
    }
}

/// Index the official catalog bundled with the desktop application.
///
/// The catalog is immutable application data, while `writing_topics` is the
/// SQLite projection used by every product path.  We deliberately preserve a
/// non-official record that already owns a catalog id: a seed must never turn
/// a user/imported topic into an official one merely because an identifier
/// collides.
pub fn seed_builtin_writing_catalog(
    conn: &Connection,
    catalog_path: &Path,
) -> DbResult<BuiltinWritingCatalogSeedReport> {
    let raw = fs::read_to_string(catalog_path)?;
    let catalog: BuiltinWritingCatalog = serde_json::from_str(&raw)
        .map_err(|error| DbError::Validation(format!("writing catalog: {error}")))?;
    if catalog.topics.is_empty() {
        return Err(DbError::Validation(
            "writing catalog must contain at least one topic".into(),
        ));
    }
    if catalog.topics.len() > MAX_IMPORT_TOPICS {
        return Err(DbError::Validation(format!(
            "writing catalog contains more than {MAX_IMPORT_TOPICS} topics"
        )));
    }

    let mut ids = HashSet::new();
    let mut commands = Vec::with_capacity(catalog.topics.len());
    for topic in catalog.topics {
        let command = builtin_catalog_command(topic)?;
        let id = command
            .id
            .as_deref()
            .expect("builtin catalog IDs are required");
        if !ids.insert(id.to_string()) {
            return Err(DbError::Validation(format!(
                "duplicate writing catalog topic id: {id}"
            )));
        }
        commands.push(command);
    }

    // A pre-Rust UI may still have an old settings projection. Import it first
    // so a user-owned collision is visible and can be preserved below.

    let tx = conn.unchecked_transaction()?;
    let mut report = BuiltinWritingCatalogSeedReport {
        declared: commands.len(),
        created: 0,
        updated: 0,
        unchanged: 0,
        preserved: 0,
    };
    for command in &commands {
        match builtin_catalog_seed_action(&tx, command)? {
            BuiltinCatalogSeedAction::Create => {
                upsert_writing_topic_inner(&tx, command, TopicSource::Catalog)?;
                report.created += 1;
            }
            BuiltinCatalogSeedAction::Update => {
                upsert_writing_topic_inner(&tx, command, TopicSource::Catalog)?;
                report.updated += 1;
            }
            BuiltinCatalogSeedAction::Unchanged => report.unchanged += 1,
            BuiltinCatalogSeedAction::Preserve => report.preserved += 1,
        }
    }
    tx.commit()?;
    Ok(report)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BuiltinCatalogSeedAction {
    Create,
    Update,
    Unchanged,
    Preserve,
}

fn builtin_catalog_command(raw: BuiltinWritingCatalogTopic) -> DbResult<UpsertWritingTopicCommand> {
    let id = validate_topic_id(&raw.source_id)?;
    let task_type = WritingTaskType::parse_loose(&raw.task_type).ok_or_else(|| {
        DbError::Validation(format!(
            "writing catalog topic {id} has invalid task type: {}",
            raw.task_type
        ))
    })?;
    let command = UpsertWritingTopicCommand {
        id: Some(id),
        task_type,
        category: raw.category,
        difficulty: raw.difficulty,
        title_json: raw.prompt,
        image_path: None,
        chart_facts: raw.chart_facts,
        is_official: Some(true),
    };
    validate_writing_topic_command(&command)?;
    Ok(command)
}

fn builtin_catalog_seed_action(
    conn: &Connection,
    command: &UpsertWritingTopicCommand,
) -> DbResult<BuiltinCatalogSeedAction> {
    let id = command
        .id
        .as_deref()
        .ok_or_else(|| DbError::Message("builtin writing topic is missing an id".into()))?;
    let normalized = normalize_writing_topic_command(command)?;
    let expected_fingerprint = topic_fingerprint(
        task_type_name(command.task_type),
        &normalized.category,
        normalized.difficulty,
        &normalized.title_json,
        normalized.image_path.as_deref(),
        normalized.chart_facts.as_deref(),
        true,
    );
    let existing: Option<(String, Option<i64>, String)> = conn
        .query_row(
            "SELECT pa.activity, wt.is_official, pa.fingerprint
             FROM practice_assets pa
             LEFT JOIN writing_topics wt ON wt.asset_id = pa.id
             WHERE pa.id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((activity, official, fingerprint)) = existing else {
        return Ok(BuiltinCatalogSeedAction::Create);
    };

    if activity != "writing" || official != Some(1) {
        return Ok(BuiltinCatalogSeedAction::Preserve);
    }
    if fingerprint == expected_fingerprint {
        Ok(BuiltinCatalogSeedAction::Unchanged)
    } else {
        Ok(BuiltinCatalogSeedAction::Update)
    }
}

pub fn list_writing_topics(
    conn: &Connection,
    query: &ListWritingTopicsQuery,
) -> DbResult<WritingTopicPage> {

    let limit = query.limit.clamp(1, MAX_IMPORT_TOPICS as u32);
    let offset = query.offset;
    let task_type = query.task_type.map(task_type_name);
    let category = normalized_optional_text(query.category.as_deref());
    let difficulty = query
        .difficulty
        .filter(|value| (1..=5).contains(value))
        .map(i64::from);
    let search = normalized_optional_text(query.search.as_deref());

    let total: i64 = conn.query_row(
        "SELECT COUNT(*)
         FROM writing_topics wt
         JOIN practice_assets pa ON pa.id = wt.asset_id
         WHERE pa.activity = 'writing'
           AND (?1 IS NULL OR wt.task_type = ?1)
           AND (?2 IS NULL OR pa.category = ?2)
           AND (?3 IS NULL OR CAST(pa.difficulty AS INTEGER) = ?3)
           AND (
             ?4 IS NULL
             OR lower(pa.title) LIKE '%' || lower(?4) || '%'
             OR lower(wt.title_json) LIKE '%' || lower(?4) || '%'
           )",
        params![
            task_type,
            category.as_deref(),
            difficulty,
            search.as_deref()
        ],
        |row| row.get(0),
    )?;

    let mut stmt = conn.prepare(
        "SELECT
            wt.asset_id, wt.task_type, COALESCE(pa.category, ''), COALESCE(pa.difficulty, ''),
            wt.title_json, wt.image_path, wt.is_official,
            COUNT(at.id), pa.created_at, pa.updated_at, wt.chart_facts
         FROM writing_topics wt
         JOIN practice_assets pa ON pa.id = wt.asset_id
         LEFT JOIN attempts at ON at.asset_id = wt.asset_id AND at.activity = 'writing'
         WHERE pa.activity = 'writing'
           AND (?1 IS NULL OR wt.task_type = ?1)
           AND (?2 IS NULL OR pa.category = ?2)
           AND (?3 IS NULL OR CAST(pa.difficulty AS INTEGER) = ?3)
           AND (
             ?4 IS NULL
             OR lower(pa.title) LIKE '%' || lower(?4) || '%'
             OR lower(wt.title_json) LIKE '%' || lower(?4) || '%'
           )
         GROUP BY wt.asset_id
         ORDER BY pa.updated_at DESC, wt.asset_id ASC
         LIMIT ?5 OFFSET ?6",
    )?;
    let rows = stmt.query_map(
        params![
            task_type,
            category.as_deref(),
            difficulty,
            search.as_deref(),
            i64::from(limit),
            i64::from(offset),
        ],
        raw_topic_from_row,
    )?;
    let mut items = Vec::new();
    for row in rows {
        items.push(raw_topic_into_dto(conn, row?)?);
    }

    Ok(WritingTopicPage {
        items,
        total: total.clamp(0, i64::from(u32::MAX)) as u32,
        limit,
        offset,
    })
}

pub fn get_writing_topic(conn: &Connection, id: &str) -> DbResult<Option<WritingTopicDto>> {
    load_writing_topic(conn, id)
}

pub fn upsert_writing_topic(
    conn: &Connection,
    command: &UpsertWritingTopicCommand,
) -> DbResult<WritingTopicDto> {
    let tx = conn.unchecked_transaction()?;
    let (topic, _) = upsert_writing_topic_inner(&tx, command, TopicSource::User)?;
    tx.commit()?;
    Ok(topic)
}

/// A personal topic never changes an official or unrelated asset.
pub(crate) fn import_synced_topic(c:&Connection,id:&str,v:&Value)->DbResult<()>{
    let invalid=||DbError::Validation("sync.invalid_topic".into());
    if v["asset_id"]!=id || v["is_official"]!=0 || c.query_row(
        "SELECT EXISTS(SELECT 1 FROM writing_topics WHERE asset_id=?1 AND is_official=1)",[id],|r|r.get::<_,bool>(0))?{return Err(invalid())}
    let image=v["image_path"].as_str();
    if let Some(value)=image { validate_inline_chart_image(value)?; }
    let cmd=UpsertWritingTopicCommand{
        id:Some(id.to_owned()),task_type:WritingTaskType::parse_loose(v["task_type"].as_str().ok_or_else(invalid)?).ok_or_else(invalid)?,
        category:v["category"].as_str().ok_or_else(invalid)?.into(),
        difficulty:v["difficulty"].as_str().ok_or_else(invalid)?.parse().map_err(|_|invalid())?,
        title_json:v["title_json"].as_str().ok_or_else(invalid)?.into(),
        image_path:image.map(str::to_owned),chart_facts:v["chart_facts"].as_str().map(str::to_owned),is_official:Some(false)
    };
    upsert_writing_topic_inner(c,&cmd,TopicSource::User)?;
    c.execute("UPDATE writing_topics SET created_at=?1, updated_at=?2 WHERE asset_id=?3 AND is_official=0",
        params![v["created_at"].as_str(),v["updated_at"].as_str(),id])?;
    Ok(())
}

pub fn import_writing_topics(
    conn: &Connection,
    command: &ImportWritingTopicsCommand,
) -> DbResult<WritingTopicImportReport> {
    if command.topics.len() > MAX_IMPORT_TOPICS {
        return Err(DbError::Validation(format!(
            "at most {MAX_IMPORT_TOPICS} writing topics may be imported at once"
        )));
    }

    // Validate the complete input before opening the mutation transaction so a
    // malformed row cannot leave the user with a half-imported topic bank.
    let mut supplied_ids = HashSet::new();
    for topic in &command.topics {
        validate_writing_topic_command(topic)?;
        if let Some(id) = topic.id.as_deref() {
            let id = validate_topic_id(id)?;
            if !supplied_ids.insert(id.clone()) {
                return Err(DbError::Validation(format!("duplicate topic id: {id}")));
            }
        }
    }

    let tx = conn.unchecked_transaction()?;
    let mut report = WritingTopicImportReport {
        created: 0,
        updated: 0,
    };
    for topic in &command.topics {
        let (_, created) = upsert_writing_topic_inner(&tx, topic, TopicSource::Import)?;
        if created {
            report.created += 1;
        } else {
            report.updated += 1;
        }
    }
    tx.commit()?;
    Ok(report)
}

pub fn delete_writing_topic(conn: &Connection, id: &str) -> DbResult<bool> {
    let id = validate_topic_id(id)?;
    let tx = conn.unchecked_transaction()?;
    let is_official: Option<i64> = tx
        .query_row(
            "SELECT is_official FROM writing_topics WHERE asset_id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(is_official) = is_official else {
        tx.commit()?;
        return Ok(false);
    };
    if is_official != 0 {
        return Err(DbError::Validation(
            "official writing topics cannot be deleted".into(),
        ));
    }

    // Keep the generic asset row so existing attempts retain their stable
    // asset_id and historical links. Only the topic-bank projection disappears.
    let deleted = with_delete_gate(&tx, || {
        Ok(tx.execute(
            "DELETE FROM writing_topics WHERE asset_id = ?1",
            params![id],
        )?)
    })?;
    tx.commit()?;
    Ok(deleted > 0)
}

pub fn writing_topic_statistics(conn: &Connection) -> DbResult<WritingTopicStatistics> {
    let mut task1 = 0u32;
    let mut task2 = 0u32;
    let mut stmt = conn.prepare(
        "SELECT task_type, COUNT(*)
         FROM writing_topics
         GROUP BY task_type",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    for row in rows {
        let (task_type, count) = row?;
        let count = count.clamp(0, i64::from(u32::MAX)) as u32;
        match task_type.as_str() {
            "task1" => task1 = count,
            "task2" => task2 = count,
            _ => {}
        }
    }

    Ok(WritingTopicStatistics {
        total: task1.saturating_add(task2),
        by_task_type: vec![
            WritingTopicCount {
                task_type: WritingTaskType::Task1,
                count: task1,
            },
            WritingTopicCount {
                task_type: WritingTaskType::Task2,
                count: task2,
            },
        ],
    })
}

fn upsert_writing_topic_inner(
    conn: &Connection,
    command: &UpsertWritingTopicCommand,
    source: TopicSource,
) -> DbResult<(WritingTopicDto, bool)> {
    let id = resolve_topic_id(command.id.as_deref())?;
    let normalized = normalize_writing_topic_command(command)?;
    let existing_activity: Option<String> = conn
        .query_row(
            "SELECT activity FROM practice_assets WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()?;
    if existing_activity.as_deref().is_some_and(|activity| activity != "writing") {
        return Err(DbError::Validation(format!(
            "writing topic id collides with non-writing asset: {id}"
        )));
    }

    let existing_official: Option<i64> = conn
        .query_row(
            "SELECT is_official FROM writing_topics WHERE asset_id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()?;
    if existing_activity.is_some() && existing_official.is_none() {
        return Err(DbError::Validation(format!(
            "writing topic id collides with an existing writing asset: {id}"
        )));
    }
    let created = existing_official.is_none();
    // `is_official` is what the delete gate keys on, so only the catalog seed
    // may change it; user and import paths keep the stored value (new rows are
    // never official).
    let kept_official = existing_official.unwrap_or(0) != 0;
    let is_official = match source {
        TopicSource::Catalog => command.is_official.unwrap_or(kept_official),
        TopicSource::User | TopicSource::Import => kept_official,
    };
    let now = chrono::Utc::now().to_rfc3339();
    let task_type = task_type_name(command.task_type);
    let metadata_json = json!({ "kind": "writing_topic", "taskType": task_type }).to_string();
    let fingerprint = topic_fingerprint(
        task_type,
        &normalized.category,
        normalized.difficulty,
        &normalized.title_json,
        normalized.image_path.as_deref(),
        normalized.chart_facts.as_deref(),
        is_official,
    );

    conn.execute(
        "INSERT INTO practice_assets (
            id, activity, source_kind, source_key, title, category, difficulty, frequency,
            content_ref, schema_version, fingerprint, pdf_only, metadata_json, created_at, updated_at
         ) VALUES (
            ?1, 'writing', ?2, ?3, ?4, ?5, ?6, NULL,
            NULL, 2, ?7, 0, ?8, ?9, ?9
         )
         ON CONFLICT(id) DO UPDATE SET
            activity = 'writing',
            source_kind = excluded.source_kind,
            source_key = excluded.source_key,
            title = excluded.title,
            category = excluded.category,
            difficulty = excluded.difficulty,
            frequency = NULL,
            content_ref = NULL,
            schema_version = excluded.schema_version,
            fingerprint = excluded.fingerprint,
            pdf_only = 0,
            metadata_json = excluded.metadata_json,
            updated_at = excluded.updated_at",
        params![
            id,
            source.asset_source_kind(is_official),
            format!("writing-topic:{id}"),
            normalized.title_text,
            normalized.category,
            normalized.difficulty.to_string(),
            fingerprint,
            metadata_json,
            now,
        ],
    )?;
    conn.execute(
        "INSERT INTO writing_topics (
            asset_id, task_type, title_json, image_path, chart_facts, is_official, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
         ON CONFLICT(asset_id) DO UPDATE SET
            task_type = excluded.task_type,
            title_json = excluded.title_json,
            image_path = excluded.image_path,
            chart_facts = excluded.chart_facts,
            is_official = excluded.is_official,
            updated_at = excluded.updated_at",
        params![
            id,
            task_type,
            normalized.title_json,
            match normalized.image_path.as_deref() {
                Some(s) if s.starts_with("data:") => Some(crate::charts::store(conn,s)?),
                Some(s) if s.starts_with(crate::charts::PREFIX) => return Err(DbError::Validation("reserved image identifier".into())),
                _ => normalized.image_path,
            },
            normalized.chart_facts,
            if is_official { 1 } else { 0 },
            now,
        ],
    )?;

    let topic = load_writing_topic(conn, &id)?.ok_or_else(|| {
        DbError::Message(format!("writing topic disappeared during upsert: {id}"))
    })?;
    Ok((topic, created))
}

#[derive(Debug)]
struct NormalizedTopicInput {
    category: String,
    difficulty: u8,
    title_json: String,
    title_text: String,
    image_path: Option<String>,
    chart_facts: Option<String>,
}

fn validate_writing_topic_command(command: &UpsertWritingTopicCommand) -> DbResult<()> {
    if let Some(id) = command.id.as_deref() {
        validate_topic_id(id)?;
    }
    normalize_writing_topic_command(command)?;
    Ok(())
}

fn normalize_writing_topic_command(
    command: &UpsertWritingTopicCommand,
) -> DbResult<NormalizedTopicInput> {
    let category = command.category.trim();
    if category.is_empty() || category.chars().count() > MAX_CATEGORY_LEN {
        return Err(DbError::Validation(format!(
            "writing topic category must contain 1..={MAX_CATEGORY_LEN} characters"
        )));
    }
    if !(1..=5).contains(&command.difficulty) {
        return Err(DbError::Validation(
            "writing topic difficulty must be between 1 and 5".into(),
        ));
    }
    let (title_json, title_text) = normalize_title_json(&command.title_json)?;
    Ok(NormalizedTopicInput {
        category: category.to_string(),
        difficulty: command.difficulty,
        title_json,
        title_text,
        image_path: normalize_topic_image_path(command.image_path.as_deref())?,
        chart_facts: normalize_chart_facts(command.chart_facts.as_deref())?,
    })
}

pub(crate) fn normalize_chart_facts(value: Option<&str>) -> DbResult<Option<String>> {
    if value.is_some_and(|text| text.chars().count() > MAX_CHART_FACTS_CHARS) {
        return Err(DbError::Validation(format!(
            "chart facts must contain at most {MAX_CHART_FACTS_CHARS} characters"
        )));
    }
    Ok(normalized_optional_text(value))
}

fn normalize_topic_image_path(value: Option<&str>) -> DbResult<Option<String>> {
    let Some(value) = normalized_optional_text(value) else {
        return Ok(None);
    };
    if !value.starts_with("data:") {
        // Preserve historical opaque paths during migration. Shipping UI only
        // renders validated data URLs, so an old local path cannot regain a
        // file:// capability through this field.
        return Ok(Some(value));
    }
    validate_inline_chart_image(&value)?;
    Ok(Some(value))
}

pub(crate) fn validate_inline_chart_image(value: &str) -> DbResult<()> {
    let (header, payload) = value
        .split_once(',')
        .ok_or_else(|| DbError::Validation("topic image data URL is missing its payload".into()))?;
    if !matches!(
        header,
        "data:image/png;base64"
            | "data:image/jpeg;base64"
            | "data:image/jpg;base64"
            | "data:image/webp;base64"
    ) {
        return Err(DbError::Validation(
            "topic image must be a PNG, JPEG, or WebP data URL".into(),
        ));
    }
    if payload.len() > MAX_TOPIC_IMAGE_BYTES.div_ceil(3) * 4 {
        return Err(DbError::Validation(format!(
            "topic image must contain 1..={MAX_TOPIC_IMAGE_BYTES} bytes"
        )));
    }
    let bytes = STANDARD
        .decode(payload)
        .map_err(|_| DbError::Validation("topic image data URL contains invalid base64".into()))?;
    if bytes.is_empty() || bytes.len() > MAX_TOPIC_IMAGE_BYTES {
        return Err(DbError::Validation(format!(
            "topic image must contain 1..={MAX_TOPIC_IMAGE_BYTES} bytes"
        )));
    }
    Ok(())
}

fn load_writing_topic(conn: &Connection, id: &str) -> DbResult<Option<WritingTopicDto>> {
    let raw = conn
        .query_row(
            "SELECT
                wt.asset_id, wt.task_type, COALESCE(pa.category, ''), COALESCE(pa.difficulty, ''),
                wt.title_json, wt.image_path, wt.is_official,
                COUNT(at.id), pa.created_at, pa.updated_at, wt.chart_facts
             FROM writing_topics wt
             JOIN practice_assets pa ON pa.id = wt.asset_id
             LEFT JOIN attempts at ON at.asset_id = wt.asset_id AND at.activity = 'writing'
             WHERE wt.asset_id = ?1 AND pa.activity = 'writing'
             GROUP BY wt.asset_id",
            params![id],
            raw_topic_from_row,
        )
        .optional()?;
    raw.map(|t| raw_topic_into_dto(conn,t)).transpose()
}

fn raw_topic_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawTopic> {
    Ok(RawTopic {
        id: row.get(0)?,
        task_type: row.get(1)?,
        category: row.get(2)?,
        difficulty: row.get(3)?,
        title_json: row.get(4)?,
        image_path: row.get(5)?,
        is_official: row.get(6)?,
        usage_count: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
        chart_facts: row.get(10)?,
    })
}

fn raw_topic_into_dto(conn: &Connection, raw: RawTopic) -> DbResult<WritingTopicDto> {
    let task_type = WritingTaskType::parse_loose(&raw.task_type).ok_or_else(|| {
        DbError::Validation(format!(
            "stored writing topic has invalid task type: {}",
            raw.id
        ))
    })?;
    let difficulty = raw
        .difficulty
        .parse::<u8>()
        .ok()
        .filter(|value| (1..=5).contains(value))
        .ok_or_else(|| {
            DbError::Validation(format!(
                "stored writing topic has invalid difficulty: {}",
                raw.id
            ))
        })?;
    Ok(WritingTopicDto {
        id: raw.id,
        task_type,
        category: raw.category,
        difficulty,
        title_json: raw.title_json,
        image_path: raw.image_path.map(|s| crate::charts::expand(conn,s)).transpose()?,
        chart_facts: raw.chart_facts,
        is_official: raw.is_official != 0,
        usage_count: raw.usage_count.clamp(0, i64::from(u32::MAX)) as u32,
        created_at: raw.created_at,
        updated_at: raw.updated_at,
    })
}
fn resolve_topic_id(id: Option<&str>) -> DbResult<String> {
    match id {
        Some(id) => validate_topic_id(id),
        None => Ok(format!("topic-{}", Uuid::new_v4())),
    }
}

fn validate_topic_id(id: &str) -> DbResult<String> {
    let id = id.trim();
    if id.is_empty() || id.chars().count() > MAX_TOPIC_ID_LEN {
        return Err(DbError::Validation(format!(
            "writing topic id must contain 1..={MAX_TOPIC_ID_LEN} characters"
        )));
    }
    if id.chars().any(|ch| ch.is_control()) {
        return Err(DbError::Validation(
            "writing topic id cannot contain control characters".into(),
        ));
    }
    Ok(id.to_string())
}

fn task_type_name(value: WritingTaskType) -> &'static str {
    match value {
        WritingTaskType::Task1 => "task1",
        WritingTaskType::Task2 => "task2",
    }
}

fn normalized_optional_text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn topic_fingerprint(
    task_type: &str,
    category: &str,
    difficulty: u8,
    title_json: &str,
    image_path: Option<&str>,
    chart_facts: Option<&str>,
    is_official: bool,
) -> String {
    let mut hasher = Sha256::new();
    for value in [
        task_type,
        category,
        &difficulty.to_string(),
        title_json,
        image_path.unwrap_or_default(),
        if is_official { "1" } else { "0" },
    ] {
        hasher.update(value.as_bytes());
        hasher.update([0]);
    }
    if let Some(chart_facts) = chart_facts {
        hasher.update(chart_facts.as_bytes());
        hasher.update([0]);
    }
    hex::encode(hasher.finalize())
}

fn normalize_title_json(raw: &str) -> DbResult<(String, String)> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > MAX_TITLE_JSON_LEN {
        return Err(DbError::Validation(format!(
            "writing topic title must contain 1..={MAX_TITLE_JSON_LEN} bytes"
        )));
    }
    if let Ok(value) = serde_json::from_str::<Value>(raw) {
        let text = extract_text_from_json(&value).trim().to_string();
        if text.is_empty() {
            return Err(DbError::Validation(
                "writing topic title must contain visible text".into(),
            ));
        }
        return Ok((
            serde_json::to_string(&value).map_err(|error| DbError::Message(error.to_string()))?,
            text,
        ));
    }

    let text = raw.to_string();
    let title_json = json!({
        "type": "doc",
        "content": [{
            "type": "paragraph",
            "content": [{ "type": "text", "text": text }]
        }]
    });
    Ok((
        serde_json::to_string(&title_json).map_err(|error| DbError::Message(error.to_string()))?,
        raw.to_string(),
    ))
}

pub(crate) fn extract_text_from_json(value: &Value) -> String {
    match value {
        Value::String(value) => value.to_string(),
        Value::Array(values) => values
            .iter()
            .map(extract_text_from_json)
            .collect::<Vec<_>>()
            .join(""),
        Value::Object(values) => {
            let own_text = values
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let child_text = values
                .get("content")
                .map(extract_text_from_json)
                .unwrap_or_default();
            format!("{own_text}{child_text}")
        }
        _ => String::new(),
    }
}
