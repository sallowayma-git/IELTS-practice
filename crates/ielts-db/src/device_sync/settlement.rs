//! Submitted work and an editable checkpoint share an attempt ID but have
//! different sync keys. Resolve both while the submitter still owns the writer.
use super::revisions::{body, drop_pending, save, shelve_pending};
use super::*;

// Ignore visits, grading and playback position. The only answers at risk
// are nonempty responses the final submission doesn't already contain.
type Answers = BTreeMap<String, Value>;

fn answers<'a>(rows: impl Iterator<Item = &'a [Value]>) -> Answers {
    rows.filter_map(|r| {
        let question = r.get(answer_col::QUESTION)?.as_str()?;
        let raw = r.get(answer_col::ANSWER)?;
        let answer = json_field(raw).unwrap_or_else(|_| raw.clone());
        let blank = match &answer {
            Value::Null => true,
            Value::String(s) => s.trim().is_empty(),
            Value::Array(a) => a.is_empty(),
            Value::Object(o) => o.is_empty(),
            _ => false,
        };
        (!blank).then(|| (question.to_owned(), answer))
    }).collect()
}

fn draft_answers(v: &Value) -> Answers {
    answers(v["answers"].as_object().into_iter().flat_map(|m| m.values())
        .filter_map(Value::as_array).map(Vec::as_slice))
}

#[derive(PartialEq)]
struct Work {
    activity: String,
    asset: Option<String>,
    mode: String,
    text: String,
    prompt: String,
    answers: Answers,
}

impl Work {
    fn draft(v: &Value) -> Self {
        let field = |name: &str| v[name].as_str().unwrap_or_default().to_owned();
        Self {
            activity: field("activity"),
            asset: v["asset_id"].as_str().map(str::to_owned),
            mode: field("mode"),
            text: field("content_text"),
            prompt: field("prompt_snapshot"),
            answers: draft_answers(v),
        }
    }

    // This also covers submitted writing awaiting evaluation. It has no
    // portable completed record yet and must never be reopened as a draft.
    fn submitted(c: &Connection, id: &str) -> DbResult<Option<Self>> {
        let row = c.query_row(
            "SELECT activity,asset_id,mode,coalesce(content_text,''),coalesce(prompt_snapshot,'')
             FROM attempts WHERE id=?1 AND status NOT IN ('draft','active') AND suite_id IS NULL
               AND activity IN ('writing','reading','listening') AND mode IN ('bank','freeform','single','endless')",
            [id], |r| Ok(Self {
                activity: r.get(0)?, asset: r.get(1)?, mode: r.get(2)?,
                text: r.get(3)?, prompt: r.get(4)?, answers: Answers::new(),
            }),
        ).optional()?;
        let Some(mut work) = row else { return Ok(None) };
        work.answers = answers(ANSWER.read(c, id)?.iter().map(Vec::as_slice));
        Ok(Some(work))
    }

    fn adds_to(&self, submitted: &Self) -> bool {
        let has_text = !self.text.trim().is_empty();
        let has_prompt = self.activity == "writing" && !self.prompt.trim().is_empty();
        if !has_text && !has_prompt && self.answers.is_empty() {
            return false;
        }
        self.activity != submitted.activity || self.asset != submitted.asset || self.mode != submitted.mode
            || (has_text && self.text != submitted.text)
            || (has_prompt && self.prompt != submitted.prompt)
            || self.answers.iter().any(|(q, a)| submitted.answers.get(q) != Some(a))
    }
}

fn pending(c: &Connection, key: &str) -> DbResult<Vec<(String, String)>> {
    let mut q = c.prepare_cached("SELECT revision,payload FROM sync_revisions
        WHERE object_key=?1 AND state='pending' ORDER BY saved_at,rowid")?;
    let rows = q.query_map([key], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn verified(key: &str, revision: &str, payload: &str) -> Option<Record> {
    let record: Record = serde_json::from_str(payload).ok()?;
    validate(key, &record).ok()?;
    (digest(&record).ok()? == revision).then_some(record)
}

fn keep_if_unique(c: &Connection, key: &str, submitted: &Work, draft: &Record) -> DbResult<()> {
    let work = Work::draft(body(draft));
    if !work.adds_to(submitted) {
        return Ok(());
    }
    // At most three copies per key. Different clocks and parent links may
    // describe exactly the same answers or essay.
    let mut q = c.prepare_cached("SELECT payload FROM sync_revisions WHERE object_key=?1 AND state='kept'")?;
    let rows = q.query_map([key], |r| r.get::<_, String>(0))?;
    for raw in rows {
        if let Ok(Record::Document { body, .. }) = serde_json::from_str(&raw?) {
            if Work::draft(&body) == work {
                return Ok(());
            }
        }
    }
    save(c, key, draft, "kept")
}

/// The extra version is the displaced local draft or a late checkpoint sent
/// after submission. A waiting peer checkpoint can be distinct from both.
pub(super) fn drafts(c: &Connection, id: &str, extra: Option<&Record>) -> DbResult<()> {
    let key = format!("v:draft:{id}");
    let waiting = pending(c, &key)?;
    if waiting.is_empty() && extra.is_none() {
        return Ok(());
    }
    let Some(submitted) = Work::submitted(c, id)? else { return Ok(()) };
    for (revision, payload) in &waiting {
        match verified(&key, revision, payload) {
            Some(draft) => keep_if_unique(c, &key, &submitted, &draft)?,
            None => shelve_pending(c, &key, revision)?,
        }
    }
    if !waiting.is_empty() {
        drop_pending(c, &key)?;
    }
    if let Some(draft) = extra {
        keep_if_unique(c, &key, &submitted, draft)?;
    }
    Ok(())
}

/// Inside the normal local submit transaction, after all answers and events.
pub(crate) fn settle_local_submission(c: &Connection, id: &str) -> DbResult<()> {
    drafts(c, id, None)?;
    let key = format!("a:{id}");
    for (revision, payload) in pending(c, &key)? {
        let Some(held) = verified(&key, &revision, &payload) else {
            shelve_pending(c, &key, &revision)?;
            continue;
        };
        c.execute_batch("SAVEPOINT sync_local_submission")?;
        match attempts::completed(c, &key, &held, id) {
            Ok(_) => c.execute_batch("RELEASE sync_local_submission")?,
            Err(e) => {
                c.execute_batch("ROLLBACK TO sync_local_submission; RELEASE sync_local_submission")?;
                if !super::drafts::refuses(&e) {
                    return Err(e);
                }
                shelve_pending(c, &key, &revision)?;
            }
        }
    }
    Ok(())
}

/// Older versions left checkpoints queued forever once an attempt closed.
/// Reconcile these during maintenance, including after restoring an unpaired backup.
pub(super) fn reconcile_closed(c: &Connection) -> DbResult<()> {
    let mut q = c.prepare(
        "SELECT DISTINCT a.id FROM sync_revisions r JOIN attempts a ON a.id=substr(r.object_key,9)
         WHERE r.state='pending' AND r.object_key GLOB 'v:draft:*' AND a.status NOT IN ('draft','active')"
    )?;
    let ids = q.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    for id in ids {
        drafts(c, &id, None)?;
    }
    Ok(())
}

/// Only learner-entered text crosses into the read-only review panel. Never
/// include grading, event payloads, attachments or playback metadata.
pub(super) fn copy_text(copy: &Record) -> Option<String> {
    let responses = match copy {
        Record::Attempt { attempt, answers: rows, .. } => {
            match attempt.get(attempt_col::ACTIVITY)?.as_str()? {
                "writing" => return Some(attempt.get(attempt_col::CONTENT)?.as_str()?.to_owned()),
                "reading" | "listening" => answers(rows.iter().map(Vec::as_slice)),
                _ => return None,
            }
        }
        Record::Document { body, .. } => match body["activity"].as_str()? {
            "writing" => {
                let essay = body["content_text"].as_str().filter(|s| !s.trim().is_empty());
                return essay.or_else(|| body["prompt_snapshot"].as_str()).map(str::to_owned);
            }
            "reading" | "listening" => draft_answers(body),
            _ => return None,
        },
        _ => return None,
    };
    if responses.is_empty() {
        return None;
    }
    let lines = responses.into_iter().map(|(question, value)| {
        let response = match value {
            Value::String(s) => s,
            other => other.to_string(),
        };
        format!("{question}\t{response}")
    });
    Some(lines.collect::<Vec<_>>().join("\n"))
}
