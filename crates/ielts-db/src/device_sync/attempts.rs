//! A submission arrives for an attempt this machine already has. A draft is
//! finished by it once the learner has stopped editing; two submissions of the
//! same work are joined; two different ones stay as they are, one beside the other.
use super::drafts::blank_draft;
use super::merge::{canonical, instant};
use super::revisions::{body, drop_pending, save, stored};
use super::*;
use std::collections::BTreeMap;

/// A draft edited more recently than this is the learner's, not a leftover.
const IDLE_MS: i64 = 120_000;
/// Columns that follow the evaluation: score, grading counts, last change.
const DERIVED: &[usize] = &[
    attempt_col::SCORE, attempt_col::SCALE, attempt_col::CORRECT,
    attempt_col::QUESTIONS, attempt_col::UPDATED,
];

fn pending(tx: &Connection, key: &str) -> DbResult<Option<Record>> {
    let held = stored(tx, key, "pending")?;
    if let Some(record) = &held {
        validate(key, record)?;
    }
    Ok(held)
}

pub(super) fn apply(tx: &Connection, key: &str, expected: &str, record: &Record) -> DbResult<Outcome> {
    let Record::Attempt { attempt, .. } = record else {
        return Err(invalid());
    };
    let id = attempt[attempt_col::ID].as_str().ok_or_else(invalid)?;
    let status: Option<String> = tx
        .query_row("SELECT status FROM attempts WHERE id=?1", [id], |r| r.get(0))
        .optional()?;
    match status.as_deref() {
        None => {
            write_new(tx, key, expected, record, false)?;
            if let Some(held) = pending(tx, key)? {
                // An older backup can carry a waiting payload without its
                // draft. Reconcile it against the newly inserted submission.
                completed(tx, key, &held, id)?;
            }
            Ok(Outcome::Applied)
        }
        Some("completed") => {
            // A local submission may have finished while another was waiting.
            // Settle that one before the new arrival can retire its payload.
            let mut first = Outcome::Settled;
            if let Some(held) = pending(tx, key)? {
                if digest(&held)? != expected {
                    first = completed(tx, key, &held, id)?;
                }
            }
            let next = completed(tx, key, record, id)?;
            Ok(if first == Outcome::Applied { first } else { next })
        }
        Some("draft" | "active") => {
            if let Some(held) = pending(tx, key)? {
                if digest(&held)? != expected {
                    return another_submission(tx, key, &held, record, id);
                }
            }
            open(tx, key, expected, record, id)
        },
        Some(_) => {
            if let Some(held) = pending(tx, key)? {
                drop_pending(tx, key)?;
                save(tx, key, &held, "kept")?;
            }
            save(tx, key, record, "kept")?;
            Ok(Outcome::Settled)
        }
    }
}

/// One pending slot per active draft. Combine grades for identical work,
/// and put independent submissions beside it without touching the editor.
fn another_submission(tx: &Connection, key: &str, held: &Record, record: &Record, id: &str) -> DbResult<Outcome> {
    if !same_submission(held, record) {
        save(tx, key, record, "kept")?;
        return Ok(Outcome::Settled);
    }
    let combined = join(held, record).ok_or_else(invalid)?;
    open(tx, key, &digest(&combined)?, &combined, id)
}

fn same_submission(a: &Record, b: &Record) -> bool {
    let (Record::Attempt { fingerprint: f, attempt: x, answers: p, .. }, Record::Attempt { fingerprint: g, attempt: y, answers: q, .. }) = (a, b) else {
        return false;
    };
    let core = |r: &Row| r.iter().enumerate().filter(|(i, _)| !DERIVED.contains(i)).map(|(_, v)| v.clone()).collect::<Vec<_>>();
    f == g && core(x) == core(y) && p == q
}
/// Rows of both sides by id; on the same id the later `stamp` column wins.
fn union_rows(a: &[Row], b: &[Row], id_col: usize, stamp: usize) -> Vec<Row> {
    let mut by_id: BTreeMap<String, Row> = BTreeMap::new();
    for row in a.iter().chain(b) {
        let id = row[id_col].as_str().unwrap_or("").to_owned();
        let rank = |r: &Row| (r[stamp].as_str().and_then(instant), canonical(&Value::Array(r.clone())));
        match by_id.get(&id) {
            Some(old) if rank(old) >= rank(row) => (),
            _ => {
                by_id.insert(id, row.clone());
            }
        }
    }
    by_id.into_values().collect()
}
fn join(local: &Record, remote: &Record) -> Option<Record> {
    let (Record::Attempt { fingerprint, attempt: x, answers, evaluations: e1, events: v1 },
        Record::Attempt { attempt: y, evaluations: e2, events: v2, .. }) = (local, remote) else {
        return None;
    };
    let rank = |r: &Row| (r[attempt_col::UPDATED].as_str().and_then(instant), canonical(&Value::Array(r.clone())));
    Some(Record::Attempt {
        fingerprint: fingerprint.clone(),
        attempt: if rank(x) >= rank(y) { x.clone() } else { y.clone() },
        answers: answers.clone(),
        evaluations: union_rows(e1, e2, evaluation_col::ID, evaluation_col::UPDATED),
        events: union_rows(v1, v2, event_col::ID, event_col::UPDATED),
    })
}
fn completed(tx: &Connection, key: &str, record: &Record, id: &str) -> DbResult<Outcome> {
    drop_pending(tx, key)?;
    let Some(local) = export(tx, key)? else {
        save(tx, key, record, "kept")?;
        return Ok(Outcome::Settled);
    };
    if digest(&local)? == digest(record)? {
        return Ok(Outcome::Settled);
    }
    let joined = match join(&local, record).filter(|_| same_submission(&local, record)) {
        Some(joined) => joined,
        None => {
            // Different work under one name: this machine's stays, the other is a copy.
            save(tx, key, record, "kept")?;
            return Ok(Outcome::Settled);
        }
    };
    if digest(&joined)? == digest(&local)? {
        return Ok(Outcome::Settled);
    }
    let Record::Attempt { attempt, evaluations, events, .. } = &joined else {
        return Err(invalid());
    };
    let derived = ATTEMPT.assignments(Some(DERIVED));
    tx.execute(
        &format!("UPDATE attempts SET {derived} WHERE id=?2"),
        [&serde_json::json!(attempt).to_string(), id],
    )?;
    for row in evaluations {
        EVALUATION.upsert(tx, id, row, "id")?;
    }
    for row in events {
        EVENT.upsert(tx, id, row, "id")?;
    }
    Ok(Outcome::Applied)
}

/// Milliseconds since the learner last touched the draft. Unreadable stamps
/// count as long ago.
fn idle_ms(tx: &Connection, id: &str) -> DbResult<i64> {
    let stamps: Vec<Option<String>> = {
        let mut q = tx.prepare("SELECT updated_at FROM attempts WHERE id=?1 UNION ALL SELECT updated_at FROM writing_drafts WHERE attempt_id=?1")?;
        let rows = q.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
        rows
    };
    let last = stamps.iter().flatten().filter_map(|s| instant(s)).max().unwrap_or(0);
    Ok(chrono::Utc::now().timestamp_millis() - last)
}
/// Did the learner write something here that the submission does not contain?
fn differs(draft: &Value, record: &Record) -> bool {
    let Record::Attempt { attempt, answers, .. } = record else {
        return false;
    };
    if blank_draft(draft) {
        return false;
    }
    if attempt[attempt_col::ACTIVITY] == "writing" {
        let text = |v: &Value| v.as_str().unwrap_or("").trim().to_owned();
        return text(&draft["content_text"]) != text(&attempt[attempt_col::CONTENT]);
    }
    let given = |rows: Vec<(&Value, &Value)>| {
        rows.into_iter().map(|(q, a)| (q.to_string(), a.to_string())).collect::<BTreeMap<_, _>>()
    };
    let mine = draft["answers"].as_object().into_iter().flatten()
        .map(|(_, r)| (&r[answer_col::QUESTION], &r[answer_col::ANSWER])).collect();
    let theirs = answers.iter().map(|r| (&r[answer_col::QUESTION], &r[answer_col::ANSWER])).collect();
    given(mine) != given(theirs)
}
fn open(tx: &Connection, key: &str, expected: &str, record: &Record, id: &str) -> DbResult<Outcome> {
    let draft_key = format!("v:draft:{id}");
    let Some(draft) = export(tx, &draft_key)? else {
        drop_pending(tx, key)?;
        save(tx, key, record, "kept")?;
        return Ok(Outcome::Settled);
    };
    if idle_ms(tx, id)? < IDLE_MS {
        // Still being edited here: not a conflict, try again in a later round.
        save(tx, key, record, "pending")?;
        return Ok(Outcome::Settled);
    }
    let Record::Attempt { attempt, .. } = record else { return Err(invalid()) };
    let current = body(&draft);
    if attempt[attempt_col::ACTIVITY] != current["activity"]
        || attempt[attempt_col::ASSET] != current["asset_id"]
        || attempt[attempt_col::MODE] != current["mode"]
    {
        // The learner reused the draft ID for a different question. Touch
        // neither the open draft nor its checkpoint on this machine.
        drop_pending(tx, key)?;
        save(tx, key, record, "kept")?;
        return Ok(Outcome::Settled);
    }
    if differs(body(&draft), record) {
        save(tx, &draft_key, &draft, "kept")?;
    }
    write_new(tx, key, expected, record, true)?;
    crate::settings::delete_setting(tx, "listening_draft", id)?;
    drop_pending(tx, key)?;
    Ok(Outcome::Applied)
}
