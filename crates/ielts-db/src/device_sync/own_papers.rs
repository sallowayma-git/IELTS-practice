//! Papers the learner wrote, and anything quoting them, stay on this machine:
//! no peer has the paper. Whole rows are withheld; settings documents that mix
//! papers are filtered entry by entry, and the wire form is the filtered one,
//! so digests and merge bases never see a local entry.
use super::*;
use super::entities;
use serde_json::{Map, Value};

/// The first string after every id that starts with `AUTHORED_ASSET_PREFIX`.
const PREFIX_END: &str = "user.";
// Reading and listening generate these ids only for the learner's own papers.
// No retained copy of a deleted attempt is needed to recognise a quotation.
const LOCAL_ATTEMPT: &str = "authored-attempt-";
const PREFERENCES: &str = "frontend-preferences";
const OCCURRENCES: &str = "reading-vocabulary-occurrences";

/// The object is wholly about an own paper: neither send nor accept it.
pub(super) fn owned(c: &Connection, key: &str) -> DbResult<bool> {
    let attempt = key.strip_prefix("a:").map(|id| ("draft", id));
    let document = || key.strip_prefix("v:").and_then(|k| k.split_once(':'));
    let Some((mut kind, mut id)) = attempt.or_else(document) else {
        return Ok(false);
    };
    // A mistake note is about the paper its attempt was made on.
    let attempt_of_note = (kind == "note").then(|| mistake_attempt(id)).flatten();
    if let Some(attempt) = &attempt_of_note {
        (kind, id) = ("draft", attempt);
    }
    let asset_of = match kind {
        "draft" if id.starts_with(LOCAL_ATTEMPT) => return Ok(true),
        "wordList" => return local_word_metadata(c, id),
        "draft" => "SELECT asset_id FROM attempts WHERE id=?1",
        "mark" => "SELECT asset_id FROM attempt_annotations WHERE id=?1",
        "rating" => "SELECT CASE WHEN json_valid(?1) THEN json_extract(?1,'$[0]') END",
        "aiThread" => "SELECT coalesce(t.asset_id,a.asset_id) FROM coach_threads t
            LEFT JOIN attempts a ON a.id=t.attempt_id WHERE t.id=?1",
        "aiCoach" => "SELECT coalesce(t.asset_id,a.asset_id) FROM coach_messages m
            JOIN coach_threads t ON t.id=m.thread_id LEFT JOIN attempts a ON a.id=t.attempt_id WHERE m.id=?1",
        "aiFeedback" => "SELECT coalesce(t.asset_id,a.asset_id) FROM coach_feedback f
            JOIN coach_messages m ON m.id=f.coach_message_id JOIN coach_threads t ON t.id=m.thread_id
            LEFT JOIN attempts a ON a.id=t.attempt_id WHERE f.id=?1",
        "aiLink" => "SELECT coalesce(t.asset_id,a.asset_id) FROM coach_messages m
            JOIN coach_threads t ON t.id=m.thread_id LEFT JOIN attempts a ON a.id=t.attempt_id
            WHERE m.id=CASE WHEN json_valid(?1) THEN json_extract(?1,'$[0]') END",
        _ => return Ok(false),
    };
    let asset: Option<Option<String>> = c.query_row(asset_of, [id], |r| r.get(0)).optional()?;
    match asset.flatten() {
        Some(asset) => is_own_paper(c, &asset),
        None => Ok(false),
    }
}

/// Progress files can carry the original question and typed answer even when
/// the vocabulary item itself has no source. Keep this list entry local in
/// both directions, without blocking the term or its other lists.
fn local_word_metadata(c: &Connection, id: &str) -> DbResult<bool> {
    let Some(row) = words::read(c, "wordList", id)? else {
        return Ok(false);
    };
    let metadata = json_field(&row["metadata_json"])?;
    for field in ["examId", "sourceAssetId"] {
        if let Some(asset) = metadata[field].as_str() {
            if is_own_paper(c, asset)? {
                return Ok(true);
            }
        }
    }
    match metadata["sourceAttemptId"].as_str() {
        Some(attempt) => owned(c, &format!("a:{attempt}")),
        None => Ok(false),
    }
}

/// Nothing about this object may be sent, though a peer's version of it may
/// still be welcome.
pub(super) fn withheld(c: &Connection, key: &str) -> DbResult<bool> {
    Ok(owned(c, key)? || only_own_sources(c, key)? || quotes_own(c, key)?)
}

/// SQL: `id` names a paper the learner wrote. A published paper is never
/// deleted; an imported writing topic may use any id, and it does sync.
pub(super) fn own_asset(id: &str) -> String {
    format!("EXISTS(SELECT 1 FROM practice_assets own WHERE own.id={id}
        AND own.id GLOB '{AUTHORED_ASSET_PREFIX}*' AND own.activity<>'writing')")
}

fn is_own_paper(c: &Connection, asset: &str) -> DbResult<bool> {
    if !is_own(asset) {
        return Ok(false);
    }
    Ok(c.query_row(&format!("SELECT {}", own_asset("?1")), [asset], |r| r.get(0))?)
}

fn is_own(asset: &str) -> bool {
    asset.starts_with(AUTHORED_ASSET_PREFIX)
}

/// The attempt of a `["mistake_entries", "[attempt, question]"]` setting.
fn mistake_attempt(id: &str) -> Option<String> {
    let (namespace, entry) = serde_json::from_str::<(String, String)>(id).ok()?;
    if namespace != "mistake_entries" {
        return None;
    }
    Some(serde_json::from_str::<(String, String)>(&entry).ok()?.0)
}

/// AI text is free-form: it stays here when it names an own paper by asset or
/// attempt id. A title proves nothing, it can be any ordinary words.
fn quotes_own(c: &Connection, key: &str) -> DbResult<bool> {
    if !entities::sensitive(key) {
        return Ok(false);
    }
    let mut q = c.prepare_cached(
        "SELECT id FROM practice_assets WHERE id>=?1 AND id<?2 AND activity<>'writing'
         UNION ALL SELECT id FROM attempts WHERE asset_id>=?1 AND asset_id<?2 AND activity<>'writing'",
    )?;
    let names = q
        .query_map(rusqlite::params![AUTHORED_ASSET_PREFIX, PREFIX_END], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    // Published assets survive deletion of the draft or the attempt.
    if names.is_empty() {
        return Ok(false);
    }
    Ok(entities::read(c, key)?.is_some_and(|body| mentions(&body, &names)))
}

fn mentions(value: &Value, names: &[String]) -> bool {
    match value {
        Value::String(s) => s.contains(LOCAL_ATTEMPT) || names.iter().any(|name| s.contains(name.as_str())),
        Value::Array(a) => a.iter().any(|v| mentions(v, names)),
        Value::Object(o) => o.values().any(|v| mentions(v, names)),
        _ => false,
    }
}

// ---- reading highlights: {["reading", asset id]: highlights of that paper} ----

pub(super) fn is_sources(namespace: &str, key: &str) -> bool {
    namespace == PREFERENCES && key == OCCURRENCES
}

fn own_source(key: &str) -> bool {
    serde_json::from_str::<(String, String)>(key).is_ok_and(|(_, asset)| is_own(&asset))
}

fn local_sources(c: &Connection) -> DbResult<Map<String, Value>> {
    let stored = crate::settings::get_setting(c, PREFERENCES, OCCURRENCES)?;
    Ok(stored.and_then(|s| s.value.as_object().cloned()).unwrap_or_default())
}

/// What of the stored document may travel.
pub(super) fn public_sources(value: &Value) -> Value {
    let mut out = value.clone();
    if let Some(sources) = out.as_object_mut() {
        sources.retain(|key, _| !own_source(key));
    }
    out
}

/// Applying a peer's document never adds, changes or removes a local entry.
pub(super) fn keep_own_sources(c: &Connection, incoming: &mut Value) -> DbResult<()> {
    let Some(out) = incoming.as_object_mut() else { return Ok(()) };
    out.retain(|key, _| !own_source(key));
    out.extend(local_sources(c)?.into_iter().filter(|(key, _)| own_source(key)));
    Ok(())
}

/// Highlights of own papers only, and nothing agreed with a peer yet: there
/// is no document to send.
fn only_own_sources(c: &Connection, key: &str) -> DbResult<bool> {
    if key.strip_prefix("v:note:") != Some(serde_json::json!([PREFERENCES, OCCURRENCES]).to_string().as_str()) {
        return Ok(false);
    }
    let sources = local_sources(c)?;
    if sources.is_empty() || !sources.keys().all(|k| own_source(k)) {
        return Ok(false);
    }
    let agreed: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key=?1 AND state='head')",
        [key],
        |r| r.get(0),
    )?;
    Ok(!agreed)
}
