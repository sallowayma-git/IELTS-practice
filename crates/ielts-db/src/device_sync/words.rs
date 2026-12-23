//! Words travel by their normalized term. A local id never leaves the machine
//! and is never rewritten: ids in the vocabulary settings are translated to
//! terms on export and back to this machine's ids on apply.
use super::*;
use super::own_papers;
use serde_json::{json, Map};
use std::collections::HashMap;

pub(super) const KINDS: &[&str] = &["word", "wordLog", "wordList", "wordKnown", "wordDismiss", "schedule"];
const PREFERENCES: &str = "frontend-preferences";
const LISTS: &str = "vocabulary-custom-lists";
const NOTES: &str = "vocabulary-notes";
const OCCURRENCES: &str = "reading-vocabulary-occurrences";
const CONTENT: &str = "vocabulary-list-content";
const ORDER: &str = "vocabulary-list-order";

pub(super) fn valid_term(t: &str) -> bool {
    !t.is_empty() && t.len() <= 512 && !t.chars().any(char::is_control)
}
/// The row that speaks for a term: the oldest one, as `upsert_vocab` finds it.
pub(super) fn canonical(c: &Connection, term: &str) -> DbResult<Option<String>> {
    Ok(c.query_row(
        "SELECT id FROM vocabulary_items WHERE normalized_term=?1 ORDER BY created_at,id LIMIT 1",
        [term],
        |r| r.get(0),
    )
    .optional()?)
}
/// SQL: `col` is the row that speaks for its word.
pub(super) fn canon(col: &str) -> String {
    format!("{col}=(SELECT k.id FROM vocabulary_items k WHERE k.normalized_term=
        (SELECT normalized_term FROM vocabulary_items WHERE id={col}) ORDER BY k.created_at,k.id LIMIT 1)")
}
/// The learner deleted this word here: whatever peers send about it is settled.
pub(super) fn gone(c: &Connection, term: &str) -> DbResult<bool> {
    Ok(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_changes WHERE object_key=?1 AND removed=1)",
        [format!("v:word:{term}")],
        |r| r.get(0),
    )?)
}
fn json_row(c: &Connection, sql: &str, args: impl rusqlite::Params) -> DbResult<Option<Value>> {
    let raw: Option<String> = c.query_row(sql, args, |r| r.get(0)).optional()?;
    raw.map(|s| serde_json::from_str(&s).map_err(|_| invalid())).transpose()
}
fn pair(id: &str) -> DbResult<(String, String)> {
    serde_json::from_str(id).map_err(|_| invalid())
}

pub(super) fn read(c: &Connection, kind: &str, id: &str) -> DbResult<Option<Value>> {
    let term = if kind == "wordList" { pair(id)?.1 } else { id.to_owned() };
    if kind != "wordLog" && !valid_term(&term) {
        return Ok(None);
    }
    let known = |table: &str, col: &str| {
        let sql = format!("SELECT json_object('term',?1,'{col}',{col}) FROM {table} WHERE item_id=?2");
        canonical(c, id)?.map_or(Ok(None), |item| json_row(c, &sql, [id, item.as_str()]))
    };
    match kind {
        "word" => json_row(c, &format!("SELECT json_object('normalized_term',normalized_term,'term',term,'definition',definition,
            'phonetic',phonetic,'part_of_speech',part_of_speech,'example',example,
            'source_asset_id',CASE WHEN {} THEN NULL ELSE source_asset_id END,
            'source_attempt_id',CASE WHEN {} THEN NULL ELSE source_attempt_id END,'tags_json',tags_json,'created_at',created_at,'updated_at',updated_at)
            FROM vocabulary_items WHERE normalized_term=?1 ORDER BY created_at,id LIMIT 1", own_source_asset(), own_source_attempt()), [id]),
        "wordLog" => Ok(json_row(c, "SELECT json_object('id',l.id,'term',v.normalized_term,'list_id',l.list_id,'session_id',l.session_id,
            'answered_at',l.answered_at,'recognition',l.recognition,'grade',l.grade,'spelling_answer',l.spelling_answer,
            'spelling_misses',l.spelling_misses,'skipped',l.skipped,'cycle_type',l.cycle_type,'intra_cycles',l.intra_cycles,
            'final',l.final,'answer_mode',l.answer_mode,'practice_mode',l.practice_mode)
            FROM vocabulary_answer_log l JOIN vocabulary_items v ON v.id=l.item_id WHERE l.id=?1", [id])?
            .filter(|v| v["term"].as_str().is_some_and(valid_term))),
        "wordKnown" => known("vocabulary_dictation_known", "marked_at"),
        "wordDismiss" => known("vocabulary_dictation_dismissals", "dismissed_at"),
        "wordList" => {
            let (list, term) = pair(id)?;
            let Some(item) = canonical(c, &term)? else { return Ok(None) };
            json_row(c, "SELECT json_object('list_id',list_id,'term',?2,'metadata_json',metadata_json,'updated_at',updated_at)
                FROM vocabulary_list_metadata WHERE list_id=?1 AND item_id=?3", [list, term, item])
        }
        _ => canonical(c, id)?.map_or(Ok(None), |item| schedule::body(c, &item)),
    }
}

const WORD: &[&str] = &["term", "definition", "phonetic", "part_of_speech", "example", "source_asset_id", "source_attempt_id", "tags_json", "created_at", "updated_at"];
const LOG: &[&str] = &["list_id", "session_id", "answered_at", "recognition", "grade", "spelling_answer", "spelling_misses", "skipped", "cycle_type", "intra_cycles", "final", "answer_mode", "practice_mode"];

fn scalars(v: &Value, cols: &[&str]) -> DbResult<()> {
    for col in cols {
        let x = v.get(*col).ok_or_else(invalid)?;
        if x.is_object() || x.is_array() || x.is_boolean() {
            return Err(invalid());
        }
        if col.ends_with("_json") && !x.is_null() {
            json_field(x)?;
        }
    }
    Ok(())
}
fn word_item(c: &Connection, term: &str) -> DbResult<String> {
    canonical(c, term)?.ok_or_else(unavailable)
}
/// SQL: the word comes from a paper the learner wrote.
fn own_source_asset() -> String {
    own_papers::own_asset("vocabulary_items.source_asset_id")
}
/// SQL: the word comes from an attempt on such a paper.
fn own_source_attempt() -> String {
    format!("EXISTS(SELECT 1 FROM attempts a WHERE a.id=vocabulary_items.source_attempt_id AND {})", own_papers::own_asset("a.asset_id"))
}
/// A link to the learner's own paper was never sent, so its absence in a
/// peer's copy does not remove it here.
fn word_update(column: &str) -> String {
    let incoming = format!("json_extract(?1,'$.{column}')");
    let own = match column {
        "source_asset_id" => own_source_asset(),
        "source_attempt_id" => own_source_attempt(),
        _ => return format!("{column}={incoming}"),
    };
    format!("{column}=CASE WHEN {incoming} IS NULL AND {own} THEN {column} ELSE {incoming} END")
}
fn put_word(c: &Connection, term: &str, v: &Value) -> DbResult<()> {
    scalars(v, WORD)?;
    if v["normalized_term"] != term || v["term"].as_str().is_none_or(|t| t.trim().is_empty()) {
        return Err(invalid());
    }
    let mut body = v.clone();
    // A word does not need the attempt it came from to exist here.
    let missing = match body["source_attempt_id"].as_str() {
        Some(a) => !c.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE id=?1)", [a], |r| r.get::<_, bool>(0))?,
        None => false,
    };
    if missing {
        body["source_attempt_id"] = Value::Null;
    }
    let text = body.to_string();
    let values = WORD.iter().map(|k| format!("json_extract(?1,'$.{k}')")).collect::<Vec<_>>().join(",");
    match canonical(c, term)? {
        None => c.execute(&format!("INSERT INTO vocabulary_items(id,normalized_term,{}) VALUES(?2,?3,{values})", WORD.join(",")),
            rusqlite::params![text, format!("vocab-{}", uuid::Uuid::new_v4()), term])?,
        Some(item) => {
            let sets = WORD.iter().map(|k| word_update(k)).collect::<Vec<_>>().join(",");
            c.execute(&format!("UPDATE vocabulary_items SET {sets} WHERE id=?2"), rusqlite::params![text, item])?
        }
    };
    Ok(())
}
fn put_log(c: &Connection, id: &str, v: &Value) -> DbResult<()> {
    scalars(v, LOG)?;
    let item = word_item(c, v["term"].as_str().ok_or_else(invalid)?)?;
    let values = LOG.iter().map(|k| format!("json_extract(?1,'$.{k}')")).collect::<Vec<_>>().join(",");
    let sets = LOG.iter().map(|k| format!("{k}=excluded.{k}")).collect::<Vec<_>>().join(",");
    c.execute(&format!("INSERT INTO vocabulary_answer_log(id,item_id,{}) VALUES(?2,?3,{values})
        ON CONFLICT(id) DO UPDATE SET item_id=excluded.item_id,{sets}", LOG.join(",")),
        rusqlite::params![v.to_string(), id, item])?;
    Ok(())
}
pub(super) fn write(c: &Connection, kind: &str, id: &str, v: &Value) -> DbResult<()> {
    let term = if kind == "wordList" { pair(id)?.1 } else { id.to_owned() };
    if !valid_term(&term) && kind != "wordLog" {
        return Err(invalid());
    }
    let mark = |table: &str, col: &str| -> DbResult<()> {
        scalars(v, &[col])?;
        let item = word_item(c, id)?;
        c.execute(&format!("INSERT INTO {table}(item_id,{col}) VALUES(?1,?2) ON CONFLICT(item_id) DO UPDATE SET {col}=excluded.{col}"),
            rusqlite::params![item, v[col].as_str().ok_or_else(invalid)?])?;
        Ok(())
    };
    match kind {
        "word" => put_word(c, id, v),
        "wordLog" => put_log(c, id, v),
        "wordKnown" => mark("vocabulary_dictation_known", "marked_at"),
        "wordDismiss" => mark("vocabulary_dictation_dismissals", "dismissed_at"),
        "wordList" => {
            scalars(v, &["metadata_json", "updated_at"])?;
            let (list, term) = pair(id)?;
            c.execute("INSERT INTO vocabulary_list_metadata(list_id,item_id,metadata_json,updated_at) VALUES(?1,?2,?3,?4)
                ON CONFLICT(list_id,item_id) DO UPDATE SET metadata_json=excluded.metadata_json,updated_at=excluded.updated_at",
                rusqlite::params![list, word_item(c, &term)?, v["metadata_json"].as_str().ok_or_else(invalid)?, v["updated_at"].as_str().ok_or_else(invalid)?])?;
            Ok(())
        }
        _ => schedule::apply(c, &word_item(c, id)?, v),
    }
}
/// Every key this machine can export for words.
pub(super) fn keys(c: &Connection, out: &mut BTreeMap<String, bool>) -> DbResult<()> {
    let mut put = |sql: String, key: &dyn Fn(&str, &str) -> String| -> DbResult<()> {
        let mut q = c.prepare(&sql)?;
        for r in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (a, term) = r?;
            if valid_term(&term) {
                out.insert(key(&a, &term), false);
            }
        }
        Ok(())
    };
    let is_canon = canon("m.item_id");
    put("SELECT normalized_term,normalized_term FROM vocabulary_items GROUP BY normalized_term".into(), &|_, t| format!("v:word:{t}"))?;
    put("SELECT l.id,v.normalized_term FROM vocabulary_answer_log l JOIN vocabulary_items v ON v.id=l.item_id".into(), &|id, _| format!("v:wordLog:{id}"))?;
    for (kind, table) in [("wordKnown", "vocabulary_dictation_known"), ("wordDismiss", "vocabulary_dictation_dismissals"), ("schedule", "vocabulary_memory")] {
        put(format!("SELECT v.normalized_term,v.normalized_term FROM {table} m JOIN vocabulary_items v ON v.id=m.item_id WHERE {is_canon}"),
            &|_, t| format!("v:{kind}:{t}"))?;
    }
    put(format!("SELECT m.list_id,v.normalized_term FROM vocabulary_list_metadata m JOIN vocabulary_items v ON v.id=m.item_id WHERE {is_canon}"),
        &|list, t| format!("v:wordList:{}", json!([list, t])))
}

// ---- settings that name words ------------------------------------------------

pub(super) fn is_vocab_note(ns: &str, key: &str) -> bool {
    (ns == PREFERENCES && matches!(key, LISTS | NOTES | OCCURRENCES)) || matches!(ns, CONTENT | ORDER)
}
struct Terms {
    id_term: HashMap<String, String>,
    term_id: HashMap<String, String>,
}
impl Terms {
    fn load(c: &Connection) -> DbResult<Self> {
        let mut q = c.prepare("SELECT id,normalized_term FROM vocabulary_items ORDER BY created_at,id")?;
        let (mut id_term, mut term_id) = (HashMap::new(), HashMap::new());
        for r in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (id, term) = r?;
            if valid_term(&term) {
                term_id.entry(term.clone()).or_insert_with(|| id.clone());
                id_term.insert(id, term);
            }
        }
        Ok(Self { id_term, term_id })
    }
}
type Map1<'a> = &'a mut dyn FnMut(&str) -> Option<String>;
fn names(v: &Value, f: Map1) -> Value {
    Value::Array(v.as_array().into_iter().flatten().filter_map(|e| f(e.as_str()?).map(Value::from)).collect())
}
fn rekey(v: &Value, f: Map1, inner: &mut dyn FnMut(&Value, Map1) -> Value) -> Value {
    let mut out = Map::new();
    for (k, e) in v.as_object().into_iter().flatten() {
        if let Some(n) = f(k) {
            out.insert(n, inner(e, f));
        }
    }
    Value::Object(out)
}
/// `["<item>",scope,start,end,quote]`: only the item changes, the rest is kept as written.
fn occurrence_id(id: &str, f: Map1) -> Option<String> {
    let mut parts: Vec<Value> = serde_json::from_str(id).ok()?;
    let old = parts.first()?.as_str()?.to_owned();
    let new = f(&old)?;
    let quoted = Value::from(old.as_str()).to_string();
    if let Some(rest) = id.strip_prefix('[').and_then(|r| r.strip_prefix(quoted.as_str())) {
        return Some(format!("[{}{rest}", Value::from(new)));
    }
    parts[0] = new.into();
    serde_json::to_string(&parts).ok()
}
fn source(v: &Value, f: Map1) -> Value {
    let mut out = v.clone();
    let Some(o) = out.as_object_mut() else { return out };
    for field in ["excluded", "manual"] {
        if let Some(x) = v.get(field) {
            o.insert(field.into(), names(x, f));
        }
    }
    if let Some(rows) = v["occurrences"].as_array() {
        let kept = rows.iter().filter_map(|row| {
            let mut row = row.clone();
            let item = f(row["itemId"].as_str()?)?;
            row["itemId"] = item.into();
            let id = occurrence_id(row["id"].as_str()?, f)?;
            row["id"] = id.into();
            Some(row)
        });
        o.insert("occurrences".into(), Value::Array(kept.collect()));
    }
    if v["removed"].is_object() {
        let mut removed = Map::new();
        for (id, token) in v["removed"].as_object().into_iter().flatten() {
            if let Some(n) = occurrence_id(id, f) {
                removed.insert(n, token.clone());
            }
        }
        o.insert("removed".into(), Value::Object(removed));
    }
    out
}
fn walk(ns: &str, key: &str, v: &Value, f: Map1) -> Value {
    match (ns, key) {
        (PREFERENCES, LISTS) => {
            let lists = v.as_array().into_iter().flatten().map(|list| {
                let mut list = list.clone();
                if let Some(members) = list.get("members").map(|m| names(m, f)) {
                    list["members"] = members;
                }
                list
            });
            Value::Array(lists.collect())
        }
        (PREFERENCES, NOTES) => {
            // {list: {item: text}}: the outer key is a list, not a word.
            let mut out = Map::new();
            for (list, items) in v.as_object().into_iter().flatten() {
                out.insert(list.clone(), rekey(items, f, &mut |text, _| text.clone()));
            }
            Value::Object(out)
        }
        (PREFERENCES, OCCURRENCES) => {
            let mut out = Map::new();
            for (k, s) in v.as_object().into_iter().flatten() {
                out.insert(k.clone(), source(s, f));
            }
            Value::Object(out)
        }
        (CONTENT, _) => rekey(v, f, &mut |fields, _| fields.clone()),
        (ORDER, _) => names(v, f),
        _ => v.clone(),
    }
}
pub(super) fn note_out(c: &Connection, ns: &str, key: &str, v: &Value) -> DbResult<Value> {
    if !is_vocab_note(ns, key) {
        return Ok(v.clone());
    }
    let terms = Terms::load(c)?;
    let public;
    let v = if own_papers::is_sources(ns, key) {
        public = own_papers::public_sources(v);
        &public
    } else {
        v
    };
    Ok(walk(ns, key, v, &mut |id| terms.id_term.get(id).cloned()))
}
/// This machine's version of a wire document. A word it does not have yet
/// makes the document wait; a word the learner deleted here is left out.
pub(super) fn note_in(c: &Connection, ns: &str, key: &str, wire: &Value) -> DbResult<Value> {
    if !is_vocab_note(ns, key) {
        return Ok(wire.clone());
    }
    let terms = Terms::load(c)?;
    let mut missing = Vec::new();
    let local = walk(ns, key, wire, &mut |t| {
        let id = terms.term_id.get(t).cloned();
        if id.is_none() {
            missing.push(t.to_owned());
        }
        id
    });
    for t in missing {
        if !gone(c, &t)? {
            return Err(unavailable());
        }
    }
    Ok(local)
}

/// What `head` says about words deleted here, laid back into `local`.
pub(super) fn note_carry(c: &Connection, ns: &str, key: &str, local: &mut Value, head: &Value) -> DbResult<()> {
    if !is_vocab_note(ns, key) {
        return Ok(());
    }
    let mut cache = HashMap::new();
    let mut test = |t: &str| -> Option<String> {
        let g = *cache.entry(t.to_owned()).or_insert_with(|| gone(c, t).unwrap_or(false));
        g.then(|| t.to_owned())
    };
    let mut residue = walk(ns, key, head, &mut test);
    if (ns, key) == (PREFERENCES, OCCURRENCES) {
        for s in residue.as_object_mut().into_iter().flat_map(|m| m.values_mut()) {
            s.as_object_mut().map(|o| o.retain(|k, _| matches!(k.as_str(), "excluded" | "manual" | "occurrences" | "removed")));
        }
    }
    reinsert(local, &residue, head);
    Ok(())
}
fn item_key(e: &Value) -> Option<String> {
    e.as_str().map(str::to_owned).or_else(|| e.get("id")?.as_str().map(str::to_owned))
}
fn empty(v: &Value) -> bool {
    match v {
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.values().all(empty),
        _ => false,
    }
}
fn reinsert(local: &mut Value, residue: &Value, head: &Value) {
    match (local, residue) {
        (Value::Object(l), Value::Object(r)) => {
            for (k, rv) in r {
                match l.get_mut(k) {
                    Some(lv) => reinsert(lv, rv, &head[k.as_str()]),
                    None if !empty(rv) => {
                        l.insert(k.clone(), rv.clone());
                    }
                    None => (),
                }
            }
        }
        (Value::Array(l), Value::Array(r)) => {
            let hs = head.as_array().cloned().unwrap_or_default();
            for e in r {
                let k = item_key(e);
                let at = l.iter().position(|x| item_key(x) == k);
                match at {
                    Some(i) => reinsert(&mut l[i], e, hs.iter().find(|h| item_key(h) == k).unwrap_or(&Value::Null)),
                    // A list entry is only a shell around its members: never revive it.
                    None if e.is_object() && e.get("itemId").is_none() => (),
                    None => {
                        let before = hs.iter().take_while(|h| item_key(h) != k).filter_map(item_key).collect::<Vec<_>>();
                        let pos = before.iter().rev().find_map(|b| l.iter().position(|x| item_key(x).as_ref() == Some(b)));
                        l.insert(pos.map_or(0, |p| p + 1), e.clone());
                    }
                }
            }
        }
        _ => (),
    }
}
