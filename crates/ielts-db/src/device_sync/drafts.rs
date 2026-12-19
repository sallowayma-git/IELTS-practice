//! Drafts belong to whoever has them open. A peer's newer checkpoint never
//! overwrites a known draft in the background: it waits, one revision per
//! draft, until the learner opens it, and is merged then.
use super::merge::{self, Merged, Side};
use super::revisions::{ancestor, body, drop_pending, parents, project, save, stored, successor};
use super::*;

fn answer_blank(raw: &Value) -> bool {
    let parsed = raw.as_str().and_then(|s| serde_json::from_str::<Value>(s).ok());
    match parsed {
        None => raw.is_null(),
        Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        Some(Value::Object(o)) => o.is_empty(),
        Some(_) => false,
    }
}
/// A draft nobody has typed into.
pub(super) fn blank_draft(v: &Value) -> bool {
    let text = v["content_text"].as_str().is_none_or(|s| s.trim().is_empty());
    let answers = v["answers"].as_object().is_none_or(|m| m.values().all(|row| answer_blank(&row[answer_col::ANSWER])));
    text && answers
}
/// Suites: completed beats active, then more finished passages. Endless
/// sessions: more finished passages.
fn progress(kind: &str, v: &Value) -> (bool, usize) {
    match kind {
        "suite" => {
            let done = v["parts"].as_array().map_or(0, |p| p.iter().filter(|x| x["status"] == "submitted").count());
            (v["status"] == "completed", done)
        }
        "endless" => {
            let list = v["completed_asset_ids_json"].as_str().and_then(|s| serde_json::from_str::<Vec<Value>>(s).ok());
            (false, list.map_or(0, |l| l.len()))
        }
        _ => (false, 0),
    }
}
fn has_work(kind: &str, v: &Value) -> bool {
    let (done, count) = progress(kind, v);
    match kind {
        "suite" => done || count > 0 || v["parts"].as_array().is_some_and(|parts| {
            parts.iter().any(|p| !blank_draft(&p["attempt"]))
        }),
        "endless" => count > 0,
        _ => !blank_draft(v),
    }
}
/// One side's whole state wins; the other is reported as the loser.
fn whole(kind: &str, a: &Value, b: &Value) -> Merged {
    let rank = |v: &Value| (progress(kind, v), has_work(kind, v), merge::stamp(v), merge::canonical(v));
    let a_wins = rank(a) > rank(b);
    let (win, lose, side) = if a_wins { (a, b, Side::B) } else { (b, a, Side::A) };
    let loser = has_work(kind, lose).then_some(side);
    Merged { body: win.clone(), loser }
}
fn merge_states(k: &str, kind: &str, base: &Value, a: &Value, b: &Value) -> Merged {
    let same = ["activity", "asset_id", "mode"].iter().all(|f| a[*f] == b[*f]);
    if kind != "draft" || !same {
        return whole(kind, a, b);
    }
    merge::merge(k, base, a, b)
}
/// The merge of two revisions of one draft, and the revision it overwrote.
fn combine(c: &Connection, k: &str, kind: &str, a: &Record, b: &Record) -> DbResult<(Record, Option<Record>)> {
    let m = merge_states(k, kind, &ancestor(c, k, a, b)?, body(a), body(b));
    let loser = match m.loser {
        Some(Side::A) => Some(a.clone()),
        Some(Side::B) => Some(b.clone()),
        None => None,
    };
    Ok((successor(m.body, &[a, b])?, loser))
}

/// A peer's revision of a draft that exists here: keep at most one, the
/// newest, as the thing to merge when the learner opens the draft.
pub(super) fn hold(c: &Connection, k: &str, kind: &str, local: &Record, r: &Record) -> DbResult<Outcome> {
    let hash = digest(r)?;
    let (next, loser) = match stored(c, k, "pending")? {
        None => (r.clone(), None),
        Some(p) if parents(r).contains(&digest(&p)?) => (r.clone(), None),
        Some(p) if parents(&p).contains(&hash) => return Ok(Outcome::Settled),
        Some(p) => combine(c, k, kind, &p, r)?,
    };
    if let Some(l) = loser {
        save(c, k, &l, "kept")?;
    }
    if body(&next) == body(local) {
        save(c, k, &next, "prior")?;
        drop_pending(c, k)?;
    } else {
        save(c, k, &next, "pending")?;
    }
    Ok(Outcome::Settled)
}

fn adopt(c: &Connection, key: &str) -> DbResult<bool> {
    let Some(kind) = entities::kind_of(key).filter(|k| matches!(*k, "draft" | "suite" | "endless")) else {
        return Ok(false);
    };
    let (Some(p), Some(local)) = (stored(c, key, "pending")?, super::export(c, key)?) else {
        return Ok(false);
    };
    if digest(&local)? == digest(&p)? || parents(&local).contains(&digest(&p)?) {
        drop_pending(c, key)?;
        return Ok(false);
    }
    let (next, loser) = if parents(&p).contains(&digest(&local)?) {
        (p.clone(), None)
    } else if kind == "draft" && blank_draft(body(&local)) {
        (successor(body(&p).clone(), &[&local, &p])?, None)
    } else {
        combine(c, key, kind, &local, &p)?
    };
    save(c, key, &local, "head")?;
    project(c, key, &next, true)?;
    if let Some(l) = loser {
        save(c, key, &l, "kept")?;
    }
    drop_pending(c, key)?;
    Ok(true)
}
/// A failure no later attempt can cure, as opposed to a missing dependency or
/// a busy database.
pub(super) fn refuses(e: &DbError) -> bool {
    match e {
        DbError::Validation(_) => !waits(e),
        DbError::Sqlite(rusqlite::Error::SqliteFailure(f, _)) => {
            matches!(f.extended_code,
                rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
                | rusqlite::ffi::SQLITE_CONSTRAINT_NOTNULL
                | rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
                | rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE)
        }
        _ => false,
    }
}
/// The waiting revision cannot be merged: list it as a copy instead of
/// keeping it pending for ever.
fn shelve(c: &Connection, key: &str) -> DbResult<()> {
    if let Some(p) = stored(c, key, "pending")? {
        drop_pending(c, key)?;
        save(c, key, &p, "kept")?;
    }
    Ok(())
}

/// The learner opens a draft: bring in what another device saved meanwhile.
/// `Ok(true)` when the live draft changed. Any failure leaves both the live
/// draft and the waiting revision as they were. Nothing to do (the usual case)
/// costs one indexed lookup. Safe inside a caller's transaction.
pub fn adopt_on_open(c: &Connection, key: &str) -> DbResult<bool> {
    let waiting: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key=?1 AND state='pending')",
        [key],
        |r| r.get(0),
    )?;
    if !waiting {
        return Ok(false);
    }
    c.execute_batch("SAVEPOINT sync_adopt")?;
    match adopt(c, key) {
        Ok(done) => {
            c.execute_batch("RELEASE sync_adopt")?;
            Ok(done)
        }
        Err(e) => {
            c.execute_batch("ROLLBACK TO sync_adopt; RELEASE sync_adopt")?;
            if refuses(&e) {
                shelve(c, key)?;
            }
            Ok(false)
        }
    }
}
