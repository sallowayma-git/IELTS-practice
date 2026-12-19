//! Deterministic three-way merge of portable documents.
//!
//! Both machines run the same function over the same three documents and get
//! the same bytes, whichever side performs the merge. Nothing here asks the
//! learner: a field changed on both sides goes to one winner chosen per
//! document pair, and what the winner overwrote is reported so the caller can
//! keep it as a copy.
use super::{answer_col, schedule};
use chrono::{DateTime, NaiveDateTime};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    A,
    B,
}
#[derive(Debug)]
pub struct Merged {
    pub body: Value,
    /// The side whose non-blank learner content the result overwrote.
    pub loser: Option<Side>,
}

/// Merged as lines.
const TEXT: &[&str] = &[
    "note", "note_text", "definition", "content_text", "body", "example", "why_text",
];
/// Always taken whole from one side.
const ATOMS: &[&str] = &["timer", "parts", "position", "timelineState"];
/// Both sides changed a number: the larger one stands.
const LARGER: &[&str] = &["duration_ms", "revision"];
/// Moved as one unit, per document kind.
const UNITS: &[(&str, &[&[&str]])] = &[(
    "v:task:",
    &[
        &["status", "closed_at", "receipt_id", "armed_at"],
        &["due_date", "start_minute", "repeat_days", "repeat_until"],
    ],
)];
/// Where a document carries its last edit.
const STAMPS: &[&str] = &["updated_at", "rated_at", "marked_at", "dismissed_at"];
/// Overwriting these never counts as losing something the learner wrote.
const STRUCTURE: &[&str] = &[
    "status", "color", "kind", "mode", "scope", "origin", "activity", "fingerprint", "priority",
    "position", "grade", "state", "namespace", "key", "type", "role",
];

pub fn instant(s: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.timestamp_millis())
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                .ok()
                .map(|d| d.and_utc().timestamp_millis())
        })
}
pub(super) fn stamp(v: &Value) -> i64 {
    STAMPS
        .iter()
        .find_map(|k| v.get(k).and_then(Value::as_str).and_then(instant))
        .unwrap_or(i64::MIN)
}
/// Key-sorted JSON: the same text for the same value on every machine.
pub fn canonical(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let sorted: BTreeMap<_, _> = m.iter().collect();
            let parts = sorted
                .iter()
                .map(|(k, v)| format!("{}:{}", Value::from(k.as_str()), canonical(v)));
            format!("{{{}}}", parts.collect::<Vec<_>>().join(","))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        _ => v.to_string(),
    }
}
fn rank(v: &Value) -> (i64, String) {
    (stamp(v), canonical(v))
}
pub fn digest_of(v: &Value) -> String {
    hex::encode(Sha256::digest(canonical(v).as_bytes()))
}
fn blank(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        _ => false,
    }
}
fn learner_content(field: &str, v: Option<&Value>) -> bool {
    let named = field.ends_with("_at")
        || field.ends_with("_date")
        || field.ends_with("_day")
        || field.ends_with("_id")
        || field.ends_with("_ms")
        || STRUCTURE.contains(&field);
    matches!(v, Some(Value::String(_))) && !blank(v) && !named
}

struct Ctx {
    a_wins: bool,
    lost: [bool; 2],
    units: &'static [&'static [&'static str]],
}
impl Ctx {
    fn pick(&mut self, field: &str, a: Option<&Value>, b: Option<&Value>) -> Option<Value> {
        let (win, lose) = if self.a_wins { (a, b) } else { (b, a) };
        if win != lose && learner_content(field, lose) {
            self.lost[usize::from(self.a_wins)] = true;
        }
        win.cloned()
    }
    /// `None` is a field the document does not have.
    fn val(
        &mut self,
        field: &str,
        parent: &str,
        base: Option<&Value>,
        a: Option<&Value>,
        b: Option<&Value>,
    ) -> Option<Value> {
        if a == b || base == b {
            return a.cloned();
        }
        if base == a {
            return b.cloned();
        }
        let (Some(x), Some(y)) = (a, b) else {
            return self.pick(field, a, b);
        };
        if ATOMS.contains(&field) {
            return self.pick(field, a, b);
        }
        let no_ancestor = blank(base) && !matches!(base, Some(Value::String(_)));
        if no_ancestor && blank(a) != blank(b) {
            return if blank(a) { b.cloned() } else { a.cloned() };
        }
        match (x, y) {
            (Value::Object(p), Value::Object(q)) => {
                Some(self.object(field, base.and_then(Value::as_object), p, q))
            }
            (Value::Array(p), Value::Array(q)) => {
                self.array(field, parent, base.and_then(Value::as_array), p, q)
            }
            (Value::String(p), Value::String(q)) => self.string(field, parent, base, p, q),
            (Value::Number(p), Value::Number(q)) => {
                if LARGER.contains(&field) || parent == "segments" {
                    let (m, n) = (p.as_f64().unwrap_or(0.0), q.as_f64().unwrap_or(0.0));
                    return Some(if m >= n { x.clone() } else { y.clone() });
                }
                self.pick(field, a, b)
            }
            _ => self.pick(field, a, b),
        }
    }
    fn string(
        &mut self,
        field: &str,
        parent: &str,
        base: Option<&Value>,
        p: &str,
        q: &str,
    ) -> Option<Value> {
        let (x, y) = (Value::from(p), Value::from(q));
        if field.ends_with("_json") {
            let parse = |s: &str| serde_json::from_str::<Value>(s).ok();
            let base_json = base.and_then(Value::as_str).and_then(parse);
            if let (Some(l), Some(r)) = (parse(p), parse(q)) {
                let merged = self.val(field, parent, base_json.as_ref(), Some(&l), Some(&r))?;
                return Some(Value::from(serde_json::to_string(&merged).ok()?));
            }
        }
        match field {
            "updated_at" | "created_at" => {
                let (m, n) = (instant(p), instant(q));
                let later = (m, p) > (n, q);
                let first = if field == "updated_at" { later } else { !later };
                return Some(if first { x } else { y });
            }
            f if TEXT.contains(&f) => {
                let old = base.and_then(Value::as_str).unwrap_or("");
                if let Some(text) = diff3(old, p, q).or_else(|| separate_edits(old, p, q)) {
                    return Some(Value::from(text));
                }
            }
            _ => (),
        }
        self.pick(field, Some(&x), Some(&y))
    }
    fn array(
        &mut self,
        field: &str,
        parent: &str,
        base: Option<&Vec<Value>>,
        p: &[Value],
        q: &[Value],
    ) -> Option<Value> {
        if !settable(p) || !settable(q) {
            return self.pick(field, Some(&Value::Array(p.to_vec())), Some(&Value::Array(q.to_vec())));
        }
        let keys = |s: &[Value]| s.iter().filter_map(element_key).collect::<BTreeSet<_>>();
        let (inp, inq) = (keys(p), keys(q));
        let old = base.map(|b| keys(b)).unwrap_or_default();
        let gone: BTreeSet<_> = old.iter().filter(|k| !inp.contains(*k) || !inq.contains(*k)).collect();
        let (first, second) = if self.a_wins { (p, q) } else { (q, p) };
        let find = |s: &[Value], k: &str| s.iter().find(|e| element_key(e).as_deref() == Some(k)).cloned();
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for e in first.iter().chain(second) {
            let k = element_key(e)?;
            if gone.contains(&k) || !seen.insert(k.clone()) {
                continue;
            }
            let merged = match e {
                Value::Object(_) => {
                    let o = base.and_then(|b| find(b, &k));
                    let (l, r) = (find(p, &k), find(q, &k));
                    self.val(field, parent, o.as_ref(), l.as_ref(), r.as_ref())?
                }
                _ => e.clone(),
            };
            out.push(merged);
        }
        Some(Value::Array(out))
    }
    fn unit(&mut self, group: &[&str], base: Option<&Map<String, Value>>, p: &Map<String, Value>, q: &Map<String, Value>, out: &mut Map<String, Value>) {
        let (x, y, o) = (tuple(group, Some(p)), tuple(group, Some(q)), tuple(group, base));
        let chosen = if x == y || o == y {
            x
        } else if o == x {
            y
        } else if self.a_wins {
            x
        } else {
            y
        };
        for (k, v) in group.iter().zip(chosen) {
            if let Some(v) = v {
                out.insert((*k).into(), v.clone());
            }
        }
    }
    fn object(&mut self, field: &str, base: Option<&Map<String, Value>>, p: &Map<String, Value>, q: &Map<String, Value>) -> Value {
        let mut out = Map::new();
        let mut handled = BTreeSet::new();
        if field.is_empty() {
            for group in self.units {
                self.unit(group, base, p, q, &mut out);
                handled.extend(group.iter().copied());
            }
        }
        let names: BTreeSet<_> = p.keys().chain(q.keys()).chain(base.into_iter().flat_map(Map::keys)).collect();
        for name in names.into_iter().filter(|n| !handled.contains(n.as_str())) {
            let (o, l, r) = (base.and_then(|m| m.get(name)), p.get(name), q.get(name));
            let v = if field == "answers" {
                self.answer_row(o, l, r)
            } else {
                self.val(name, field, o, l, r)
            };
            if let Some(v) = v {
                out.insert(name.clone(), v);
            }
        }
        Value::Object(out)
    }
    // The review flag is independent of the answer and its grading metadata.
    fn answer_row(&mut self, base: Option<&Value>, a: Option<&Value>, b: Option<&Value>) -> Option<Value> {
        let mut row = self.whole(base, a, b)?;
        let marked = |v: &Value| v.get(answer_col::MARKED).and_then(Value::as_i64);
        if let (Some(x), Some(y), Some(flag)) = (a.and_then(marked), b.and_then(marked), row.get_mut(answer_col::MARKED)) {
            let old = base.and_then(marked).unwrap_or(0);
            *flag = Value::from(if x == old { y } else { x });
        }
        Some(row)
    }

    fn whole(&mut self, base: Option<&Value>, a: Option<&Value>, b: Option<&Value>) -> Option<Value> {
        if a == b || base == b {
            return a.cloned();
        }
        if base == a {
            return b.cloned();
        }
        // Revisiting a question changes timestamps and counters even if the
        // learner never edited the answer. Keep the row of the actual edit.
        let answer = |row: Option<&Value>| {
            row.and_then(|r| r.get(answer_col::ANSWER)).and_then(Value::as_str)
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .unwrap_or_default()
        };
        let (x, y, old) = (answer(a), answer(b), answer(base));
        if x != y {
            if old == x || (base.is_none() && !answered(a) && answered(b)) {
                return b.cloned();
            }
            if old == y || (base.is_none() && !answered(b) && answered(a)) {
                return a.cloned();
            }
        }
        let (win, lose) = if self.a_wins { (a, b) } else { (b, a) };
        if x != y && answered(lose) {
            self.lost[usize::from(self.a_wins)] = true;
        }
        win.cloned()
    }
}

/// An answer row `[attempt, question, answer_json, ...]` the learner filled in.
fn answered(row: Option<&Value>) -> bool {
    let raw = row.and_then(|r| r.get(answer_col::ANSWER)).and_then(Value::as_str);
    match raw.and_then(|s| serde_json::from_str::<Value>(s).ok()) {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(_) => true,
    }
}
fn tuple<'a>(group: &[&str], m: Option<&'a Map<String, Value>>) -> Vec<Option<&'a Value>> {
    group.iter().map(|k| m.and_then(|m| m.get(*k))).collect()
}
fn element_key(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(m) => match m.get("id")? {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        },
        _ => None,
    }
}
fn settable(items: &[Value]) -> bool {
    let strings = items.iter().all(Value::is_string);
    let objects = items.iter().all(|e| e.is_object() && element_key(e).is_some());
    strings || objects
}

// ---- lines -----------------------------------------------------------------

struct Hunk<'a> {
    start: usize,
    end: usize,
    lines: Vec<&'a str>,
}
/// The changes that turn `old` into `new`, as replaced ranges of `old`.
fn hunks<'a>(old: &[&str], new: &[&'a str]) -> Option<Vec<Hunk<'a>>> {
    let head = old.iter().zip(new).take_while(|(x, y)| x == y).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (o, n) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    if (o.len() + 1) * (n.len() + 1) > 4_000_000 {
        return None;
    }
    let w = n.len() + 1;
    let mut table = vec![0u32; (o.len() + 1) * w];
    for i in (0..o.len()).rev() {
        for j in (0..n.len()).rev() {
            table[i * w + j] = if o[i] == n[j] {
                table[(i + 1) * w + j + 1] + 1
            } else {
                table[(i + 1) * w + j].max(table[i * w + j + 1])
            };
        }
    }
    let mut out: Vec<Hunk> = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut open: Option<Hunk> = None;
    while i < o.len() || j < n.len() {
        if i < o.len() && j < n.len() && o[i] == n[j] {
            out.extend(open.take());
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let h = open.get_or_insert(Hunk { start: head + i, end: head + i, lines: vec![] });
        if j >= n.len() || (i < o.len() && table[(i + 1) * w + j] >= table[i * w + j + 1]) {
            i += 1;
            h.end = head + i;
        } else {
            h.lines.push(n[j]);
            j += 1;
        }
    }
    out.extend(open);
    Some(out)
}
fn clash(x: &Hunk, y: &Hunk) -> bool {
    x.start == y.start || (x.start < y.end && y.start < x.end)
}
fn lines(s: &str) -> Vec<&str> {
    s.split('\n').collect()
}
/// If two edits overlap at line granularity, try the smallest span of
/// changed text on each side. Require an unchanged word or sentence boundary
/// between them. Inserting at the same position must still keep a copy.
fn separate_edits(base: &str, a: &str, b: &str) -> Option<String> {
    fn shared_bytes(x: impl Iterator<Item = char>, y: impl Iterator<Item = char>) -> usize {
        x.zip(y).take_while(|(a, b)| a == b).map(|(c, _)| c.len_utf8()).sum()
    }
    fn span<'a>(base: &str, edited: &'a str) -> (usize, usize, &'a str) {
        let start = shared_bytes(base.chars(), edited.chars());
        let tail = shared_bytes(base[start..].chars().rev(), edited[start..].chars().rev());
        (start, base.len() - tail, &edited[start..edited.len() - tail])
    }
    let (mut x, mut y) = (span(base, a), span(base, b));
    if x.0 > y.0 {
        std::mem::swap(&mut x, &mut y);
    }
    if x.1 >= y.0 {
        return None;
    }
    let gap = &base[x.1..y.0];
    if !gap.chars().any(|c| c.is_whitespace() || "。！？；，、".contains(c)) {
        return None;
    }
    Some([&base[..x.0], x.2, gap, y.2, &base[y.1..]].concat())
}
/// Line-based three-way merge. `None` when two edits touch the same lines.
pub fn diff3(base: &str, a: &str, b: &str) -> Option<String> {
    if a == b || base == b {
        return Some(a.into());
    }
    if base == a {
        return Some(b.into());
    }
    let (old, x, y) = (lines(base), lines(a), lines(b));
    let (ha, hb) = (hunks(&old, &x)?, hunks(&old, &y)?);
    let (mut i, mut j, mut at) = (0, 0, 0);
    let mut out: Vec<&str> = Vec::new();
    while i < ha.len() || j < hb.len() {
        let from_a = j >= hb.len() || (i < ha.len() && ha[i].start <= hb[j].start);
        let (h, other) = if from_a { (&ha[i], hb.get(j)) } else { (&hb[j], ha.get(i)) };
        if let Some(o) = other.filter(|o| clash(h, o)) {
            if (h.start, h.end, &h.lines) != (o.start, o.end, &o.lines) {
                return None;
            }
            j += 1;
            i += 1;
        } else if from_a {
            i += 1;
        } else {
            j += 1;
        }
        out.extend_from_slice(&old[at..h.start]);
        out.extend_from_slice(&h.lines);
        at = h.end;
    }
    out.extend_from_slice(&old[at..]);
    Some(out.join("\n"))
}

// ---- documents -------------------------------------------------------------

fn focus(v: &Value) -> Option<u64> {
    v["segments"].as_object()?.values().try_fold(0u64, |s, n| s.checked_add(n.as_u64()?))
}
/// `focus_seconds` counts the segments too: merge the part that is not in them.
fn without_segments(v: &Value) -> Option<Value> {
    if v.is_null() {
        return Some(Value::Null);
    }
    let mut v = v.clone();
    v["focus_seconds"] = v["focus_seconds"].as_u64()?.checked_sub(focus(&v)?)?.into();
    Some(v)
}
fn with_segments(mut v: Value) -> Option<Value> {
    v["focus_seconds"] = v["focus_seconds"].as_u64()?.checked_add(focus(&v)?)?.into();
    Some(v)
}

// The review flag is merged separately. Every other column, including the
// revision count, belongs to one source row and its unfinished text edit.
fn owns_row(source: &Value, question: &str, row: &Value) -> bool {
    let (Some(x), Some(y)) = (source["answers"][question].as_array(), row.as_array()) else {
        return false;
    };
    x.len() == y.len() && x.iter().zip(y).enumerate().all(|(i, (a, b))| i == answer_col::MARKED || a == b)
}

fn merge_draft_timeline(body: &mut Value, base: &Value, winner: &Value, other: &Value) {
    let key = "timelineState";
    if winner.get(key).is_none() && other.get(key).is_none() {
        return;
    }
    let Some(rows) = body["answers"].as_object() else { return };
    let mut editing = Map::new();
    let mut by_round = !rows.is_empty();
    for (q, row) in rows {
        let left = owns_row(winner, q, row);
        let right = owns_row(other, q, row);
        let owner = if right && (!left || winner[key]["editing"][q] == base[key]["editing"][q]) {
            other
        } else {
            winner
        };
        if let Some(edit) = owner[key]["editing"].get(q) {
            editing.insert(q.clone(), edit.clone());
        }
        // Never relabel counters contributed by a legacy draft.
        by_round &= owner[key]["changeCountVersion"] == crate::attempts::timeline::ROUND_VERSION;
    }
    let mut state = Map::new();
    if by_round {
        state.insert("changeCountVersion".into(), crate::attempts::timeline::ROUND_VERSION.into());
    }
    if !editing.is_empty() {
        state.insert("editing".into(), Value::Object(editing));
    }
    if !state.is_empty() {
        body[key] = Value::Object(state);
    } else if let Some(root) = body.as_object_mut() {
        root.remove(key);
    }
}

/// `base` is the common ancestor, `Null` when there is none.
pub fn merge(key: &str, base: &Value, a: &Value, b: &Value) -> Merged {
    let keep = |body: &Value| Merged { body: body.clone(), loser: None };
    if a == b {
        return keep(a);
    }
    if key.starts_with("v:wordLog:") {
        return keep(if digest_of(a) > digest_of(b) { a } else { b });
    }
    if key.starts_with("v:schedule:") {
        // Baseline and days belong together: when they cannot be joined, one side stays whole.
        return match schedule::merge(a, b) {
            Some(joined) => keep(&joined),
            None => keep(if rank(a) > rank(b) { a } else { b }),
        };
    }
    let a_wins = rank(a) > rank(b);
    let units = UNITS.iter().find(|(p, _)| key.starts_with(p)).map_or(&[][..], |u| u.1);
    let mut ctx = Ctx { a_wins, lost: [false; 2], units };
    let arithmetic = key.starts_with("v:task:");
    let parts = if arithmetic {
        (without_segments(base), without_segments(a), without_segments(b))
    } else {
        (Some(base.clone()), Some(a.clone()), Some(b.clone()))
    };
    let (Some(o), Some(x), Some(y)) = parts else {
        return keep(if a_wins { a } else { b });
    };
    let base_obj = o.is_object().then_some(&o);
    let mut body = ctx.val("", "", base_obj, Some(&x), Some(&y)).unwrap_or_else(|| if a_wins { a.clone() } else { b.clone() });
    if arithmetic {
        body = with_segments(body.clone()).unwrap_or(body);
    }
    if key.starts_with("v:draft:") {
        let (winner, other) = if a_wins { (a, b) } else { (b, a) };
        merge_draft_timeline(&mut body, base, winner, other);
    }
    let loser = match ctx.lost {
        [true, _] => Some(Side::A),
        [_, true] => Some(Side::B),
        _ => None,
    };
    Merged { body, loser }
}

#[test]
fn draft_review_flag_survives_concurrent_answer_edits_in_both_directions() {
    let draft = |answer: &str, mark: i64, visits: i64| {
        serde_json::json!({"answers":{"q":["a","q",answer,null,1,"text",0,visits,0,mark,null]}})
    };
    for old in [0, 1] {
        let base = draft(r#""A""#, old, 1);
        let edited = draft(r#""B""#, old, 2);
        let flagged = draft(r#""A""#, 1 - old, 1);
        for (a, b) in [(&edited, &flagged), (&flagged, &edited)] {
            let result = merge("draft", &base, a, b);
            assert_eq!(result.body, draft(r#""B""#, 1 - old, 2));
            assert_eq!(result.loser, None);
        }
    }
}
