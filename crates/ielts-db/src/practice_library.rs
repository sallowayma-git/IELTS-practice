//! User-owned state for listening and reading library entries.
use std::collections::BTreeMap;

use ielts_domain::Activity;
use rusqlite::{params, Connection, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::settings::{delete_setting, get_setting, list_settings, upsert_setting};
use crate::sqlite::{DbError, DbResult};

const FLAGS_NAMESPACE: &str = "practice_library_flags";

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LibraryFlags {
    pub is_favorite: bool,
    pub is_manually_done: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryProgress {
    pub asset_id: String,
    pub attempt_count: u32,
    pub average_duration_ms: Option<u64>,
    pub timed_attempt_count: u32,
    pub total_duration_ms: u64,
    /// Mean of per-attempt correct/total (0..1); attempts without a total are skipped.
    pub average_accuracy: Option<f64>,
    #[serde(flatten)]
    pub flags: LibraryFlags,
}

impl LibraryProgress {
    fn for_asset(asset_id: String) -> Self {
        Self {
            asset_id,
            attempt_count: 0,
            average_duration_ms: None,
            timed_attempt_count: 0,
            total_duration_ms: 0,
            average_accuracy: None,
            flags: LibraryFlags::default(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateLibraryFlags {
    pub activity: Activity,
    pub asset_id: String,
    pub is_favorite: Option<bool>,
    pub is_manually_done: Option<bool>,
}

fn activity_key(activity: Activity) -> DbResult<&'static str> {
    match activity {
        Activity::Reading => Ok("reading"),
        Activity::Listening => Ok("listening"),
        _ => Err(DbError::Validation("只有听力和阅读支持题库标记".into())),
    }
}

fn stored_flags(conn: &Connection, activity: &str) -> DbResult<BTreeMap<String, LibraryFlags>> {
    let prefix = format!("{activity}:");
    let rows = list_settings(conn, Some(FLAGS_NAMESPACE))?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let asset_id = row.key.strip_prefix(&prefix)?.to_owned();
            let flags = serde_json::from_value(row.value).ok()?;
            Some((asset_id, flags))
        })
        .collect())
}

pub fn manually_done_asset_ids(conn: &Connection, activity: Activity) -> DbResult<Vec<String>> {
    Ok(stored_flags(conn, activity_key(activity)?)?
        .into_iter()
        .filter_map(|(id, flags)| flags.is_manually_done.then_some(id))
        .collect())
}

pub fn done_assets(
    conn: &Connection,
    activity: Activity,
    owner: Option<&str>,
) -> DbResult<std::collections::HashSet<String>> {
    Ok(get_progress(conn, activity, owner)?
        .into_iter()
        .filter(|row| row.attempt_count > 0 || row.flags.is_manually_done)
        .map(|row| row.asset_id)
        .collect())
}

pub fn get_progress(
    conn: &Connection,
    activity: Activity,
    owner: Option<&str>,
) -> DbResult<Vec<LibraryProgress>> {
    let scope = activity_key(activity)?;
    let mut stmt = conn.prepare("
        WITH library_attempts(asset_id, duration_ms, accuracy) AS (
            SELECT CASE
                WHEN json_extract(asset.metadata_json, '$.jiufenOwner') = ?2 AND asset.source_key IS NOT NULL
                    THEN 'jiufen:' || a.activity || ':' || asset.source_key
                WHEN a.activity = 'reading' AND json_type(asset.metadata_json, '$.idictationTestId') = 'text'
                    THEN 'idictation:reading:' || json_extract(asset.metadata_json, '$.idictationTestId')
                ELSE a.asset_id
            END, a.duration_ms,
            CASE WHEN a.question_count > 0 THEN a.correct_count / a.question_count END
            FROM attempts a LEFT JOIN practice_assets asset ON asset.id = a.asset_id
            WHERE a.activity = ?1 AND a.status = 'completed' AND a.asset_id IS NOT NULL AND a.mode <> 'memorize'
            UNION ALL
            SELECT CASE WHEN slot.provider = 'jiufen' THEN 'jiufen:reading:' || slot.unit_id
                ELSE snapshot.asset_id END, slot.duration_ms,
            CASE WHEN slot.total_count > 0 THEN 1.0 * slot.correct_count / slot.total_count END
            FROM remote_reading_suites suite
            JOIN remote_reading_suite_parts slot ON slot.suite_id = suite.id
            JOIN remote_reading_suite_snapshots snapshot ON snapshot.id = slot.snapshot_id
            WHERE ?1 = 'reading' AND suite.owner = ?2 AND slot.review_json IS NOT NULL
        )
        SELECT asset_id, COUNT(*), CAST(ROUND(AVG(CASE WHEN duration_ms > 0 THEN duration_ms END)) AS INTEGER),
               COUNT(CASE WHEN duration_ms > 0 THEN 1 END),
               SUM(CASE WHEN duration_ms > 0 THEN duration_ms ELSE 0 END),
               AVG(accuracy)
        FROM library_attempts GROUP BY asset_id
    ")?;
    let mut rows = stmt
        .query_map(params![scope, owner], |row| {
            let asset_id: String = row.get(0)?;
            let attempt_count = row.get(1)?;
            let average_duration_ms = row.get(2)?;
            let timed_attempt_count = row.get(3)?;
            let total_duration_ms = row.get(4)?;
            let average_accuracy = row.get(5)?;
            Ok((
                asset_id.clone(),
                LibraryProgress {
                    asset_id,
                    attempt_count,
                    average_duration_ms,
                    timed_attempt_count,
                    total_duration_ms,
                    average_accuracy,
                    flags: LibraryFlags::default(),
                },
            ))
        })?
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    for (asset_id, flags) in stored_flags(conn, scope)? {
        rows.entry(asset_id.clone())
            .or_insert_with(|| LibraryProgress::for_asset(asset_id))
            .flags = flags;
    }
    Ok(rows.into_values().collect())
}

pub fn update_flags(conn: &Connection, cmd: UpdateLibraryFlags) -> DbResult<LibraryFlags> {
    let scope = activity_key(cmd.activity)?;
    let asset_id = cmd.asset_id.trim();
    if asset_id.is_empty() || asset_id.len() > 256 || asset_id.chars().any(char::is_control) {
        return Err(DbError::Validation("无效的题库编号".into()));
    }
    let key = format!("{scope}:{asset_id}");
    let tx = Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let mut flags: LibraryFlags = get_setting(&tx, FLAGS_NAMESPACE, &key)?
        .and_then(|row| serde_json::from_value(row.value).ok())
        .unwrap_or_default();
    if let Some(value) = cmd.is_favorite {
        flags.is_favorite = value;
    }
    if let Some(value) = cmd.is_manually_done {
        flags.is_manually_done = value;
    }
    if flags.is_favorite || flags.is_manually_done {
        upsert_setting(&tx, FLAGS_NAMESPACE, &key, &json!(flags))?;
    } else {
        delete_setting(&tx, FLAGS_NAMESPACE, &key)?;
    }
    tx.commit()?;
    Ok(flags)
}
