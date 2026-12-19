//! Revisions of portable documents: what this machine holds, how a peer's
//! revision joins it, and what a learner can look at afterwards.
//!
//! One row per (object, revision, role). Roles: `head` (what this machine
//! last agreed on), `prior` (older heads, merge ancestors), `pending` (one
//! draft revision waiting for the learner to open it), `kept` (a conflict
//! copy), `request` / `archive` / `forget` (see the caller).
use super::merge::{self, Side};
use super::*;
use crate::memory::redaction;
use chrono::{DateTime, Duration, Utc};
use rusqlite::params;
use serde_json::json;
use Record::{Document, Removal};

pub(super) fn stored(c: &Connection, k: &str, state: &str) -> DbResult<Option<Record>> {
    let raw: Option<String> = c
        .query_row(
            "SELECT payload FROM sync_revisions WHERE object_key=?1 AND state=?2 ORDER BY saved_at DESC,rowid DESC",
            [k, state],
            |r| r.get(0),
        )
        .optional()?;
    raw.map(|s| serde_json::from_str(&s).map_err(|_| invalid()))
        .transpose()
}
fn touch(c: &Connection, k: &str) -> DbResult<()> {
    c.execute("INSERT INTO sync_changes(object_key,removed) VALUES(?1,0) ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0",[k])?;
    Ok(())
}
pub(super) fn save(c: &Connection, k: &str, r: &Record, state: &str) -> DbResult<()> {
    let hash = digest(r)?;
    if state == "kept" && sensitive(k) {
        // Read-only archives are never offered back as copies.
        return see(c, k, &hash);
    }
    match state {
        "head" => {
            c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND state='prior' AND revision IN
                (SELECT revision FROM sync_revisions WHERE object_key=?1 AND state='head' AND revision<>?2)", [k, &hash])?;
            c.execute("UPDATE sync_revisions SET state='prior' WHERE object_key=?1 AND state='head' AND revision<>?2", [k, &hash])?;
            c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND state='prior' AND revision=?2", [k, &hash])?;
        }
        "pending" => retire(c, k, Some(&hash))?,
        "prior" if held(c, k, &hash, &["head"])? => return Ok(()),
        _ => (),
    }
    let inserted = c.execute(
        "INSERT INTO sync_revisions VALUES(?1,?2,?3,?4,datetime('now')) ON CONFLICT(object_key,revision,state) DO NOTHING",
        params![k, hash, serde_json::to_string(r).map_err(|_| invalid())?, state],
    )?;
    if matches!(state, "head" | "request") {
        touch(c, k)?
    }
    if matches!(state, "head" | "prior") && !sensitive(k) {
        // Frequent autosaves can produce thousands of ancestors in one day.
        c.prepare_cached("DELETE FROM sync_revisions WHERE rowid IN (
            SELECT rowid FROM sync_revisions WHERE object_key=?1 AND state='prior'
            ORDER BY saved_at DESC,rowid DESC LIMIT -1 OFFSET ?2)")?
            .execute(params![k, PRIORS_PER_OBJECT])?;
    }
    if state == "kept" && !k.starts_with("x:") && inserted > 0 {
        // A copy supersedes the memory of having seen the same revision.
        c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='seen'", [k, &hash])?;
        bound_copies(c, k)?;
    }
    Ok(())
}
/// A pending revision that leaves the queue is remembered as seen, so peers
/// do not send it again.
pub(super) fn retire(c: &Connection, k: &str, except: Option<&str>) -> DbResult<()> {
    let except = except.unwrap_or("");
    c.execute("INSERT OR IGNORE INTO sync_revisions SELECT object_key,revision,'null','seen',datetime('now') FROM sync_revisions
        WHERE object_key=?1 AND state='pending' AND revision<>?2
        AND revision NOT IN (SELECT revision FROM sync_revisions WHERE object_key=?1 AND state='kept')", [k, except])?;
    c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND state='pending' AND revision<>?2", [k, except])?;
    trim_seen(c, k)
}
pub(super) fn drop_pending(c: &Connection, k: &str) -> DbResult<()> {
    retire(c, k, None)
}

/// Preserve the exact failed frame, including one an older client queued with
/// an unfamiliar shape. Never retire a newer revision in the same slot.
pub(super) fn shelve_pending(c: &Connection, key: &str, revision: &str) -> DbResult<()> {
    let inserted = c.execute(
        "INSERT INTO sync_revisions(object_key, revision, payload, state, saved_at)
         SELECT object_key, revision, payload, 'kept', datetime('now') FROM sync_revisions
          WHERE object_key=?1 AND revision=?2 AND state='pending'
         ON CONFLICT(object_key,revision,state) DO NOTHING",
        [key, revision],
    )?;
    c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='pending'",
        [key, revision])?;
    if inserted > 0 {
        c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='seen'",
            [key, revision])?;
        bound_copies(c, key)?;
    }
    Ok(())
}
const SEEN_PER_OBJECT: i64 = 8;
fn trim_seen(c: &Connection, k: &str) -> DbResult<()> {
    c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND state='seen' AND rowid NOT IN (SELECT rowid FROM sync_revisions WHERE object_key=?1 AND state='seen' ORDER BY saved_at DESC,rowid DESC LIMIT ?2)", params![k, SEEN_PER_OBJECT])?;
    Ok(())
}
/// Remember that this machine has dealt with a revision without keeping it.
pub(super) fn see(c: &Connection, k: &str, revision: &str) -> DbResult<()> {
    c.execute("INSERT OR IGNORE INTO sync_revisions VALUES(?1,?2,'null','seen',datetime('now'))", [k, revision])?;
    trim_seen(c, k)
}
/// This machine already has this exact revision, in one of `states`.
fn held(c: &Connection, k: &str, rev: &str, states: &[&str]) -> DbResult<bool> {
    let list = states.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(",");
    Ok(c.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state IN ({list}))"),
        [k, rev],
        |r| r.get(0),
    )?)
}
pub(super) fn parents(r: &Record) -> &[String] {
    match r {
        Document { parents, .. } => parents,
        _ => &[],
    }
}
pub(super) fn body(r: &Record) -> &Value {
    match r {
        Document { body, .. } => body,
        _ => &Value::Null,
    }
}
pub(super) fn successor(value: Value, records: &[&Record]) -> DbResult<Record> {
    let mut ids = records
        .iter()
        .map(|r| digest(*r))
        .collect::<DbResult<Vec<_>>>()?;
    ids.sort();
    ids.dedup();
    for i in 0..24 {
        let mut next = records
            .iter()
            .filter_map(|r| parents(r).get(i))
            .collect::<Vec<_>>();
        next.sort();
        for id in next {
            if !ids.contains(id) {
                ids.push(id.clone())
            }
        }
    }
    ids.truncate(24);
    Ok(Document {
        body: value,
        parents: ids,
    })
}
pub(super) fn export(c: &Connection, k: &str) -> DbResult<Option<Record>> {
    if k.starts_with("x:") {
        return stored(c, k, "request");
    }
    let (spec, id) = entities::split(k)?;
    if sensitive(k)
        && c.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key=?1 AND state='forget')",
            [k],
            |r| r.get::<_, bool>(0),
        )?
    {
        if spec.0 != "aiMemory" {
            return Ok(None);
        }
        return Ok(Some(Document {
            body: json!({"id":id,"status":"deleted"}),
            parents: vec![],
        }));
    }
    let head = stored(c, k, "head")?;
    let Some(mut v) = entities::read(c, k)? else {
        if let Some(record) = head.as_ref().filter(|_| spec.0 == "aiWeekly") {
            if redaction::redact_weekly_revision(record, &redaction::archive_deletions(c)?)?.is_some() {
                return Ok(None);
            }
        }
        return Ok(head.filter(|_| sensitive(k)));
    };
    if spec.0 == "aiWeekly" {
        if let Some(raw) = v["digest_json"].as_str() {
            if let Some(report) = redaction::redact_weekly(raw, &redaction::deleted_ids(c)?)? {
                v["digest_json"] = Value::String(report);
            }
        }
    }
    if let Some(h) = &head {
        entities::overlay(c, k, &mut v, body(h))?;
    }
    match head {
        Some(r) if body(&r) == &v => Ok(Some(r)),
        Some(r) => Ok(Some(successor(v, &[&r])?)),
        None => Ok(Some(Document {
            body: v,
            parents: vec![],
        })),
    }
}
pub fn published(c: &Connection, generation: &str, k: &str, r: &Record) -> DbResult<()> {
    if !matches!(r, Document { .. }) {
        return Ok(());
    }
    let tx = c.unchecked_transaction()?;
    check_binding(&tx, generation)?;
    if export(&tx, k)?.as_ref().map(digest).transpose()? != Some(digest(r)?) {
        return Err(invalid());
    }
    if body(r)["status"] != "deleted" {
        save(&tx, k, r, "head")?
    }
    tx.commit()?;
    Ok(())
}

/// The nearest revision both sides descend from that this machine still has.
pub(super) fn ancestor(c: &Connection, k: &str, a: &Record, b: &Record) -> DbResult<Value> {
    // Parent lists saturate at 24 entries. A long-lived document's nearest
    // ancestor is then determined by distance, never by the hash alone.
    let mut best: Option<((usize, String), Value)> = None;
    for (i, id) in parents(a).iter().enumerate() {
        let Some(j) = parents(b).iter().position(|p| p == id) else { continue };
        let raw: Option<String> = c
            .query_row(
                "SELECT payload FROM sync_revisions WHERE object_key=?1 AND revision=?2
                    AND state IN ('head','prior','pending','kept') LIMIT 1",
                [k, id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(s) = raw else { continue };
        let r: Record = serde_json::from_str(&s).map_err(|_| invalid())?;
        let rank = (i + j, id.clone());
        if best.as_ref().is_none_or(|(old, _)| rank < *old) {
            best = Some((rank, body(&r).clone()));
        }
    }
    Ok(best.map_or(Value::Null, |(_, v)| v))
}
pub(super) fn project(c: &Connection, k: &str, r: &Record, replace: bool) -> DbResult<()> {
    if !sensitive(k) {
        entities::project(c, k, body(r), replace)?
    }
    save(c, k, r, "head")
}
/// The word a document is about, for kinds that hang off a word.
fn term_of(spec: &str, id: &str, b: &Value) -> Option<String> {
    match spec {
        "wordLog" => b["term"].as_str().map(str::to_owned),
        "wordList" => serde_json::from_str::<(String, String)>(id).ok().map(|p| p.1),
        "wordKnown" | "wordDismiss" | "schedule" => Some(id.to_owned()),
        _ => None,
    }
}
fn removal(c: &Connection, k: &str, r: &Record, target: &str) -> DbResult<Outcome> {
    let answered = stored(c, k, "kept")?.is_some();
    if answered || super::export(c, target)?.is_none() {
        return Ok(Outcome::Settled);
    }
    // Only a learner may delete something because another device did.
    save(c, k, r, "pending")?;
    Ok(Outcome::Settled)
}
fn absent(c: &Connection, k: &str, kind: &str, id: &str, r: &Record) -> DbResult<Outcome> {
    let forgotten = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key=?1 AND state='forget')",
        [k],
        |row| row.get::<_, bool>(0),
    )?;
    let attempt_here = kind == "draft"
        && c.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE id=?1)", [id], |row| row.get::<_, bool>(0))?;
    let word_gone = match term_of(kind, id, body(r)) {
        Some(t) => words::gone(c, &t)?,
        None => false,
    };
    if attempt_here {
        settlement::drafts(c, id, Some(r))?;
        return Ok(Outcome::Settled);
    }
    if (sensitive(k) && forgotten) || word_gone {
        return Ok(Outcome::Settled);
    }
    project(c, k, r, false)?;
    Ok(Outcome::Applied)
}
pub(super) fn apply(c: &Connection, k: &str, r: &Record) -> DbResult<Outcome> {
    if let Removal { target } = r {
        return removal(c, k, r, target);
    }
    let (spec, id) = entities::split(k)?;
    if spec.0 == "aiMemory" && body(r)["status"] == "deleted" {
        if body(r) != &json!({"id":id,"status":"deleted"}) {
            return Err(invalid());
        }
        c.execute("DELETE FROM sync_revisions WHERE object_key=?1", [k])?;
        c.execute(
            "INSERT INTO sync_revisions VALUES(?1,'forget','null','forget',datetime('now'))",
            [k],
        )?;
        redaction::redact_peer_archives(c, id)?;
        touch(c, k)?;
        return Ok(Outcome::Applied);
    }
    if spec.0 == "aiWeekly" && redaction::redact_weekly_revision(r, &redaction::archive_deletions(c)?)?.is_some() {
        // An older peer may replay the original after the forget arrived.
        // Never persist that content, even as a merge parent.
        return Ok(Outcome::Settled);
    }
    let hash = digest(r)?;
    if held(c, k, &hash, &["head", "prior", "kept", "pending", "seen"])? {
        if spec.0 == "draft" {
            settlement::drafts(c, id, None)?;
        }
        return Ok(Outcome::Settled);
    }
    let Some(local) = export(c, k)? else {
        return absent(c, k, spec.0, id, r);
    };
    if digest(&local)? == hash || parents(&local).contains(&hash) || body(&local)["status"] == "deleted" {
        return Ok(Outcome::Settled);
    }
    if matches!(spec.0, "draft" | "suite" | "endless") {
        return drafts::hold(c, k, spec.0, &local, r);
    }
    merged(c, k, &local, r)
}
fn merged(c: &Connection, k: &str, local: &Record, r: &Record) -> DbResult<Outcome> {
    let (next, loser) = if parents(r).contains(&digest(local)?) {
        (r.clone(), None)
    } else {
        let m = merge::merge(k, &ancestor(c, k, local, r)?, body(local), body(r));
        (successor(m.body, &[local, r])?, m.loser)
    };
    if sensitive(k) && entities::read(c, k)?.is_some() && body(local) != body(&next) {
        // An archive never overwrites what this machine produced itself.
        see(c, k, &digest(r)?)?;
        return Ok(Outcome::Settled);
    }
    if let Some(side) = loser {
        save(c, k, if side == Side::A { local } else { r }, "kept")?;
    }
    save(c, k, local, "head")?;
    if digest(&next)? != digest(r)? {
        save(c, k, r, "prior")?;
    }
    if body(local) == body(&next) {
        save(c, k, &next, "head")?;
        return Ok(Outcome::Settled);
    }
    project(c, k, &next, true)?;
    Ok(Outcome::Applied)
}

/// This machine already holds, or has declined, exactly this revision: there is
/// nothing to gain from sending it again.
pub fn settled(c: &Connection, key: &str, revision: &str) -> DbResult<bool> {
    let sibling = key
        .strip_prefix("a:")
        .map(|id| format!("v:draft:{id}"))
        .or_else(|| key.strip_prefix("v:draft:").map(|id| format!("a:{id}")))
        .unwrap_or_default();
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key=?1 AND revision=?2
             AND state IN ('head','prior','pending','kept','request','seen'))
         OR EXISTS(SELECT 1 FROM sync_changes WHERE object_key IN (?1,?3) AND removed=1)",
        params![key, revision, sibling],
        |r| r.get(0),
    )?)
}

// ---- what the learner sees ---------------------------------------------------

const PAGE: u32 = 10;
fn first_line(s: &str) -> String {
    let line = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    line.chars().take(60).collect()
}
fn text<'a>(v: &'a Value, field: &str) -> Option<&'a str> {
    v[field].as_str().filter(|s| !s.trim().is_empty())
}
fn lists_title(v: &Value) -> String {
    let titles = v["value"].as_array().into_iter().flatten().filter_map(|l| text(l, "title"));
    titles.collect::<Vec<_>>().join(", ")
}
fn title_of(c: &Connection, k: &str, r: &Record) -> String {
    let attempt_title = |id: &str| -> Option<String> {
        c.query_row("SELECT coalesce(title_snapshot,substr(content_text,1,60)) FROM attempts WHERE id=?1", [id], |r| r.get(0)).ok().flatten()
    };
    let named = match r {
        Record::Attempt { attempt, .. } => attempt.get(attempt_col::TITLE).and_then(Value::as_str)
            .map(str::to_owned).or_else(|| attempt.get(attempt_col::CONTENT).and_then(Value::as_str).map(first_line)),
        Removal { target } => target.strip_prefix("a:").and_then(attempt_title),
        Record::Favorite => None,
        Document { body, .. } => {
            let kind = entities::kind_of(k).unwrap_or("");
            match kind {
                "list" => text(body, "name").map(str::to_owned),
                "task" => text(body, "title").or_else(|| text(body, "why_text")).map(str::to_owned),
                "mark" => text(body, "note_text").map(first_line),
                "note" if body["key"] == "vocabulary-custom-lists" => Some(lists_title(body)),
                "draft" if body["activity"] == "writing" => text(body, "content_text").map(first_line).or_else(|| text(body, "title_snapshot").map(str::to_owned)),
                "draft" => text(body, "title_snapshot").map(str::to_owned),
                "suite" | "endless" => None,
                "essay" => text(body, "title_json").map(first_line),
                _ => text(body, "term").map(str::to_owned),
            }
        }
    };
    named.filter(|s| !s.is_empty()).unwrap_or_else(|| k.to_owned())
}
fn kind_name(k: &str) -> String {
    if k.starts_with("x:") {
        return "removal".into();
    }
    match k.split(':').next() {
        Some("a") => "practice".into(),
        Some("f") => "favorite".into(),
        _ => entities::kind_of(k).unwrap_or("document").into(),
    }
}
/// Removal requests first, then conflict copies, then own removals, newest
/// first. Drafts that wait for the learner to open them are only counted.
pub fn review(c: &Connection, page: u32) -> DbResult<Value> {
    review_section(c, page, None)
}
const LOCAL_REMOVALS: &str = "removed=1 AND (object_key LIKE 'a:%' OR object_key LIKE 'f:%')
    AND NOT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='x:'||sync_changes.object_key)";

pub fn review_section(c: &Connection, page: u32, section: Option<&str>) -> DbResult<Value> {
    let rank = match section {
        None => None,
        Some("requests") => Some(0),
        Some("copies") => Some(1),
        Some("removed") => Some(2),
        _ => return Err(invalid()),
    };
    let tx = c.unchecked_transaction()?;
    let mut stmt = tx.prepare(&format!(
        "SELECT object_key,revision,payload,rank,saved_at FROM (
           SELECT object_key,revision,payload,0 AS rank,saved_at FROM sync_revisions WHERE state='pending' AND object_key LIKE 'x:%'
           UNION ALL SELECT object_key,revision,payload,1,saved_at FROM sync_revisions WHERE state='kept' AND object_key NOT LIKE 'x:%'
           UNION ALL SELECT object_key,'-','null',2,'' FROM sync_changes WHERE {LOCAL_REMOVALS})
         WHERE ?3 IS NULL OR rank=?3
         ORDER BY rank,saved_at DESC,object_key,revision LIMIT ?1 OFFSET ?2",
    ))?;
    let mut rows = stmt.query(params![PAGE + 1, u64::from(page) * u64::from(PAGE), rank])?;
    let mut items = vec![];
    while let Some(row) = rows.next()? {
        let (k, rank): (String, i64) = (row.get(0)?, row.get(3)?);
        let record = match rank {
            2 => Some(Removal { target: k.clone() }),
            1 if k.starts_with("a:") => serde_json::from_str(&row.get::<_, String>(2)?).ok()
                .filter(|r| matches!(r, Record::Attempt { .. })),
            1 if k.starts_with("v:draft:") => serde_json::from_str(&row.get::<_, String>(2)?).ok()
                .filter(|r| matches!(r, Document { .. })),
            _ => Some(serde_json::from_str(&row.get::<_, String>(2)?).map_err(|_| invalid())?),
        };
        let target = match &record {
            Some(Removal { target }) => target.clone(),
            _ => k.clone(),
        };
        let kind = ["request", "copy", "removed"][rank as usize];
        // An unreadable archived submission is still listed. It cannot be
        // restored and must not prevent viewing other copies on this page.
        let restore = match (rank, &record) {
            (1, Some(copy)) => capability(&tx, &k, copy)?,
            _ => "none",
        };
        let comparison = record.as_ref().filter(|_| restore == "live")
            .and_then(|copy| compare_text(&tx, &k, copy));
        let title = record.as_ref().map_or_else(|| k.clone(), |r| title_of(&tx, &target, r));
        let current = if rank == 0 || restore == "live" { Some(review_version(&tx, &target)?) } else { None };
        items.push(json!({"key":k,"revision":row.get::<_,String>(1)?,"kind":kind,"restore":restore,"comparison":comparison,
            "currentVersion":current,
            "type":kind_name(&k),"title":title,"savedAt":row.get::<_,String>(4)?}));
    }
    let more = items.len() > PAGE as usize;
    items.truncate(PAGE as usize);
    let waiting = counts(&tx)?.drafts;
    Ok(json!({"items":items,"more":more,"waiting":waiting}))
}

/// Bind a destructive choice to the local item shown during review. A
/// different item's progress must not invalidate an open confirmation.
fn review_version(c: &Connection, target: &str) -> DbResult<String> {
    let generation: Option<String> = c.query_row("SELECT generation FROM sync_binding", [], |r| r.get(0)).optional()?;
    let serial: Option<i64> = c.query_row(
        "SELECT serial FROM sync_changes WHERE object_key=?1", [target], |r| r.get(0),
    ).optional()?;
    digest(&(generation, target, serial))
}

pub fn review_matches(c: &Connection, request: &Value, restore: bool) -> DbResult<bool> {
    let key = request["key"].as_str().ok_or_else(invalid)?;
    let rev = request["revision"].as_str().ok_or_else(invalid)?;
    let (target, state) = if restore {
        (key, "kept")
    } else {
        (key.strip_prefix("x:").ok_or_else(invalid)?, "pending")
    };
    Ok(held(c, key, rev, &[state])? && request["currentVersion"] == review_version(c, target)?)
}

/// Show one changed learner-written field before restoring. Do not send
/// raw documents, hidden metadata, AI archives or images to the webview.
fn compare_text(c: &Connection, k: &str, copy: &Record) -> Option<Value> {
    if !matches!(entities::kind_of(k)?, "draft" | "mark" | "list" | "task" | "word" | "feedback") {
        return None;
    }
    let live = super::export(c, k).ok()??;
    for field in ["content_text", "note_text", "note", "definition", "title", "why_text", "name", "body"] {
        let current = body(&live)[field].as_str().unwrap_or_default();
        let earlier = body(copy)[field].as_str().unwrap_or_default();
        if current == earlier {
            continue;
        }
        // Show the first difference, even near the end of a long essay.
        let shared = current.chars().zip(earlier.chars()).take_while(|(a, b)| a == b).count();
        let start = shared.saturating_sub(100);
        let excerpt = |s: &str| {
            let mut chars = s.chars().skip(start);
            let mut out = if start > 0 { "…".to_owned() } else { String::new() };
            out.extend(chars.by_ref().take(360));
            if chars.next().is_some() { out.push('…'); }
            out
        };
        return Some(json!({"current":excerpt(current), "earlier":excerpt(earlier)}));
    }
    None
}

/// What waits for the learner, without listing it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    /// Deletions other devices ask for.
    pub requests: i64,
    /// Earlier versions kept after a merge.
    pub copies: i64,
    /// Drafts with a newer version from another device, merged on open.
    pub drafts: i64,
    pub removed: i64,
    pub submissions: i64,
}
pub fn counts(c: &Connection) -> DbResult<Counts> {
    let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0));
    Ok(Counts {
        removed: n(&format!("SELECT count(*) FROM sync_changes WHERE {LOCAL_REMOVALS}"))?,
        submissions: n("SELECT count(*) FROM sync_revisions WHERE state='pending' AND object_key LIKE 'a:%'")?,
        requests: n("SELECT count(*) FROM sync_revisions WHERE state='pending' AND object_key LIKE 'x:%'")?,
        copies: n("SELECT count(*) FROM sync_revisions WHERE state='kept' AND object_key NOT LIKE 'x:%'")?,
        drafts: n("SELECT count(*) FROM sync_revisions WHERE state='pending' AND (object_key LIKE 'v:draft:%' OR object_key LIKE 'v:suite:%' OR object_key LIKE 'v:endless:%')")?,
    })
}

/// What the learner decides: ask the other devices to remove something this
/// one removed (`request`), or answer such a request here (`delete` / `keep`).
pub fn resolve(c: &Connection, generation: &str, request: &Value) -> DbResult<()> {
    let tx = c.unchecked_transaction()?;
    check_binding(&tx, generation)?;
    let k = request["key"].as_str().ok_or_else(invalid)?;
    let choice = request["choice"].as_str().ok_or_else(invalid)?;
    if choice == "request" {
        let name = format!("x:{k}");
        let r = Removal { target: k.into() };
        validate(&name, &r)?;
        if !tx.query_row("SELECT removed FROM sync_changes WHERE object_key=?1", [k], |row| row.get::<_, bool>(0))? {
            return Err(invalid());
        }
        save(&tx, &name, &r, "request")?;
        tx.commit()?;
        return Ok(());
    }
    let rev = request["revision"].as_str().ok_or_else(invalid)?;
    let raw: String = tx.query_row(
        "SELECT payload FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='pending'",
        [k, rev],
        |r| r.get(0),
    )?;
    let Removal { target } = serde_json::from_str::<Record>(&raw).map_err(|_| invalid())? else {
        return Err(invalid());
    };
    if !matches!(choice, "delete" | "keep") || !k.starts_with("x:") {
        return Err(invalid());
    }
    let asked: Record = Removal { target: target.clone() };
    if choice == "delete" && super::export(&tx, &target)?.is_some() {
        remove_target(&tx, &target)?;
    }
    save(&tx, k, &asked, "kept")?;
    drop_pending(&tx, k)?;
    tx.commit()?;
    Ok(())
}
fn remove_target(tx: &Connection, target: &str) -> DbResult<()> {
    if let Some(id) = target.strip_prefix("a:") {
        crate::history::delete_attempt_graph_in_transaction(tx, id)?;
        crate::learning_observations::learning_observations_rebuild_in_transaction(tx)?;
        return Ok(());
    }
    let key = target.strip_prefix("f:").ok_or_else(invalid)?;
    let mut flag = crate::settings::get_setting(tx, FLAGS, key)?.ok_or_else(invalid)?.value;
    flag["isFavorite"] = false.into();
    crate::settings::upsert_setting(tx, FLAGS, key, &flag)?;
    Ok(())
}

/// What restoring a copy can do: `live` makes it the current version, `text`
/// only hands back the learner's writing or answers, `none` cannot be
/// restored at all.
fn capability(c: &Connection, key: &str, copy: &Record) -> DbResult<&'static str> {
    if sensitive(key) {
        return Ok("none");
    }
    let text_or_none = || if settlement::copy_text(copy).is_some() { "text" } else { "none" };
    match copy {
        Record::Attempt { .. } => Ok(text_or_none()),
        Document { .. } if key.starts_with("v:draft:") => {
            let id = &key["v:draft:".len()..];
            let open: bool = c.query_row(
                "SELECT coalesce((SELECT status IN ('draft','active') FROM attempts WHERE id=?1),1)", [id], |r| r.get(0))?;
            Ok(if open { "live" } else { text_or_none() })
        }
        Document { .. } => Ok("live"),
        _ => Ok("none"),
    }
}
/// A conflict copy and what can be done with it (see `capability`).
fn copy_of(c: &Connection, key: &str, revision: &str) -> DbResult<(Record, &'static str)> {
    if sensitive(key) {
        return Err(invalid());
    }
    let raw: String = c.query_row(
        "SELECT payload FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='kept'",
        [key, revision],
        |r| r.get(0),
    )?;
    let copy: Record = serde_json::from_str(&raw).map_err(|_| invalid())?;
    if digest(&copy)? != revision {
        return Err(invalid());
    }
    let can = capability(c, key, &copy)?;
    Ok((copy, can))
}
/// The text or answers of a submitted attempt's copy. It may be copied, never
/// reopened. Reads only.
pub fn copy_text(c: &Connection, generation: &str, key: &str, revision: &str) -> DbResult<String> {
    check_binding(c, generation)?;
    match copy_of(c, key, revision)? {
        (copy, "text") => settlement::copy_text(&copy).ok_or_else(invalid),
        _ => Err(invalid()),
    }
}
/// Make a conflict copy the live version, as a successor of the current one.
/// The current version is kept as a copy, so this can be undone.
pub fn restore(c: &Connection, generation: &str, key: &str, revision: &str) -> DbResult<()> {
    let tx = c.unchecked_transaction()?;
    check_binding(&tx, generation)?;
    let (copy, "live") = copy_of(&tx, key, revision)? else {
        return Err(invalid());
    };
    let Document { body: old, .. } = &copy else {
        return Err(invalid());
    };
    let local = super::export(&tx, key)?;
    if local.as_ref().map(digest).transpose()?.as_deref() == Some(revision) {
        return Ok(());
    }
    tx.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='kept'", [key, revision])?;
    if let Some(l) = &local {
        save(&tx, key, l, "kept")?;
    }
    let mut from = vec![&copy];
    from.extend(local.as_ref());
    let next = successor(old.clone(), &from)?;
    project(&tx, key, &next, true)?;
    tx.commit()?;
    Ok(())
}

// ---- retention ----------------------------------------------------------------

/// Conflict copies. Answered removal requests are not copies and stay.
const COPIES: &str = "AND object_key NOT LIKE 'x:%'";
const STAMP: &str = "%Y-%m-%d %H:%M:%S";
const COPY_AGE_DAYS: i64 = 30;
const COPIES_PER_OBJECT: i64 = 3;
const COPIES_TOTAL: i64 = 300;
const COPY_BYTES: i64 = 50 * 1024 * 1024;
const PRIORS_PER_OBJECT: i64 = 8;
const PRIORS_NEWEST: i64 = 2;

/// Rows of `state` beyond the newest `n` per object.
fn beyond(state: &str, n: i64, extra: &str) -> String {
    format!("SELECT rowid FROM (SELECT rowid,row_number() OVER (PARTITION BY object_key ORDER BY saved_at DESC,rowid DESC) AS n
        FROM sync_revisions WHERE state='{state}' {extra}) WHERE n>{n}")
}
/// Copies beyond the total count or size, oldest first.
fn beyond_total() -> String {
    format!("SELECT rowid FROM (
        SELECT rowid,row_number() OVER (ORDER BY saved_at DESC,rowid DESC) AS n,
               sum(octet_length(payload)) OVER (ORDER BY saved_at DESC,rowid DESC) AS bytes
          FROM sync_revisions WHERE state='kept' {COPIES}) WHERE n>{COPIES_TOTAL} OR bytes>{COPY_BYTES}")
}
/// Run inside the transaction adding a copy. Age-based rotation also runs
/// on startup and daily, but the count and byte budgets apply immediately.
fn bound_copies(c: &Connection, key: &str) -> DbResult<()> {
    let mut q = c.prepare_cached(
        "SELECT revision FROM sync_revisions WHERE object_key=?1 AND state='kept'
         ORDER BY saved_at DESC,rowid DESC LIMIT -1 OFFSET ?2",
    )?;
    let extra = q.query_map(params![key, COPIES_PER_OBJECT], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    for revision in extra {
        see(c, key, &revision)?;
        c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='kept'",
            [key, &revision])?;
    }
    let mut q = c.prepare_cached(&format!(
        "SELECT object_key,revision FROM sync_revisions WHERE rowid IN ({})", beyond_total()
    ))?;
    let extra = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    for (k, revision) in extra {
        see(c, &k, &revision)?;
        c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='kept'",
            [&k, &revision])?;
    }
    Ok(())
}

/// Drop copies selected by `rows`, remembering their revisions as seen so a
/// peer does not deliver them again.
fn expire(c: &Connection, rows: &str, now: &str) -> DbResult<()> {
    c.execute(&format!("INSERT OR IGNORE INTO sync_revisions SELECT object_key,revision,'null','seen',?1 FROM sync_revisions WHERE rowid IN ({rows})"), [now])?;
    c.execute(&format!("DELETE FROM sync_revisions WHERE rowid IN ({rows})"), [])?;
    Ok(())
}
fn trim(c: &Connection, state: &str, n: i64, extra: &str) -> DbResult<()> {
    c.execute(&format!("DELETE FROM sync_revisions WHERE rowid IN ({})", beyond(state, n, extra)), [])?;
    Ok(())
}
/// Bound what this machine keeps. Never touches live rows, heads, forget and
/// request markers, answered requests, pending drafts or read-only AI
/// archives. Works without a pairing: copies must expire after unpairing.
pub fn prune(c: &Connection, now: DateTime<Utc>) -> DbResult<()> {
    let cutoff = (now - Duration::days(COPY_AGE_DAYS)).format(STAMP).to_string();
    let stamp = now.format(STAMP).to_string();
    c.execute_batch("SAVEPOINT sync_prune")?;
    let done = (|| -> DbResult<()> {
        settlement::reconcile_closed(c)?;
        let copies = COPIES;
        expire(c, &format!("SELECT rowid FROM sync_revisions WHERE state='kept' {copies} AND saved_at<'{cutoff}'"), &stamp)?;
        expire(c, &beyond("kept", COPIES_PER_OBJECT, copies), &stamp)?;
        expire(c, &beyond_total(), &stamp)?;
        // A removal request means nothing without a pairing. Pending drafts
        // may be the only copy of a change and stay until they are opened.
        c.execute(
            "DELETE FROM sync_revisions WHERE state='pending' AND object_key LIKE 'x:%'
             AND NOT EXISTS(SELECT 1 FROM sync_binding)",
            [],
        )?;
        c.execute(
            &format!("DELETE FROM sync_revisions WHERE state='prior' AND object_key NOT LIKE 'v:ai%' AND saved_at<'{cutoff}' AND rowid IN ({})",
                beyond("prior", PRIORS_NEWEST, "")),
            [],
        )?;
        trim(c, "prior", PRIORS_PER_OBJECT, "AND object_key NOT LIKE 'v:ai%'")?;
        trim(c, "seen", SEEN_PER_OBJECT, "")
    })();
    match done {
        Ok(()) => c.execute_batch("RELEASE sync_prune")?,
        Err(e) => {
            c.execute_batch("ROLLBACK TO sync_prune; RELEASE sync_prune")?;
            return Err(e);
        }
    }
    Ok(())
}
