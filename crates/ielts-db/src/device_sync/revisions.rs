use super::*;
use rusqlite::params;
use serde_json::json;
use Record::{Document, Removal};

fn stored(c: &Connection, k: &str, state: &str) -> DbResult<Option<Record>> {
    let raw: Option<String> = c
        .query_row(
            "SELECT payload FROM sync_revisions WHERE object_key=?1 AND state=?2",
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
    if state == "head" {
        c.execute("UPDATE sync_revisions SET state='prior' WHERE object_key=?1 AND state='head' AND revision<>?2",[k,&hash])?;
        c.execute("DELETE FROM sync_revisions WHERE object_key=?1 AND state='prior' AND rowid NOT IN (SELECT rowid FROM sync_revisions WHERE object_key=?1 AND state='prior' ORDER BY saved_at DESC,rowid DESC LIMIT 8)",[k])?;
    }
    c.execute("INSERT INTO sync_revisions VALUES(?1,?2,?3,?4,datetime('now')) ON CONFLICT(object_key,revision) DO UPDATE SET state=excluded.state WHERE excluded.state<>'pending'",
        params![k,hash,serde_json::to_string(r).map_err(|_|invalid())?,state])?;
    if matches!(state, "head" | "request") {
        touch(c, k)?
    }
    Ok(())
}
fn parents(r: &Record) -> &[String] {
    match r {
        Document { parents, .. } => parents,
        _ => &[],
    }
}
fn body(r: &Record) -> &Value {
    match r {
        Document { body, .. } => body,
        _ => &Value::Null,
    }
}
fn successor(value: Value, records: &[&Record]) -> DbResult<Record> {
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
    let Some(v) = entities::read(c, k)? else {
        return Ok(head.filter(|_| sensitive(k)));
    };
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

fn lines(base: &str, a: &str, b: &str) -> Option<Value> {
    let parts = |s: &str| s.split('\n').map(str::to_owned).collect::<Vec<_>>();
    let (old, x, y) = (parts(base), parts(a), parts(b));
    if old.len() != x.len() || x.len() != y.len() {
        return None;
    }
    let mut out = vec![];
    for ((o, l), r) in old.into_iter().zip(x).zip(y) {
        out.push(if o == l {
            r
        } else if o == r || l == r {
            l
        } else {
            return None;
        });
    }
    Some(out.join("\n").into())
}
fn fields(field: &str, old: &Value, a: &Value, b: &Value) -> Option<Value> {
    if a == b || old == b {
        return Some(a.clone());
    }
    if old == a {
        return Some(b.clone());
    }
    match field {
        "updated_at" | "closed_at" | "created_at" if a.is_string() && b.is_string() => {
            return Some(a.as_str()?.max(b.as_str()?).into())
        }
        "duration_ms" | "revision" => return Some(a.as_u64()?.max(b.as_u64()?).into()),
        "note" | "note_text" | "body" | "content_text" => {
            return lines(old.as_str()?, a.as_str()?, b.as_str()?)
        }
        "timer" => return None,
        _ => (),
    }
    let (x, y) = (a.as_object()?, b.as_object()?);
    let mut out = serde_json::Map::new();
    for name in x
        .keys()
        .chain(y.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let v = match (old.get(name), x.get(name), y.get(name)) {
            (Some(o), Some(l), Some(r)) => fields(name, o, l, r)?,
            (None, Some(l), Some(r)) if l == r => l.clone(),
            (None, Some(v), None) | (None, None, Some(v)) => v.clone(),
            (Some(o), Some(v), None) | (Some(o), None, Some(v)) if o == v => continue,
            _ => return None,
        };
        out.insert(name.clone(), v);
    }
    Some(Value::Object(out))
}
fn focus(v: &Value) -> Option<u64> {
    v["segments"]
        .as_object()?
        .values()
        .try_fold(0u64, |s, n| s.checked_add(n.as_u64()?))
}
fn combine(k: &str, base: &Value, a: &Value, b: &Value) -> Option<Value> {
    if k.starts_with("v:schedule:") {
        return schedule::merge(a, b);
    }
    if !base.is_object() {
        return None;
    }
    if !k.starts_with("v:task:") {
        return fields("", base, a, b);
    }
    let mut left = a.clone();
    let mut right = b.clone();
    for v in [&mut left, &mut right] {
        v["focus_seconds"] = v["focus_seconds"].as_u64()?.checked_sub(focus(v)?)?.into();
    }
    if left["focus_seconds"] != right["focus_seconds"] {
        return None;
    }
    let mut out = fields("", base, &left, &right)?;
    out["focus_seconds"] = out["focus_seconds"]
        .as_u64()?
        .checked_add(focus(&out)?)?
        .into();
    Some(out)
}
fn ancestor(c: &Connection, k: &str, a: &Record, b: &Record) -> DbResult<Value> {
    for id in parents(a).iter().filter(|id| parents(b).contains(id)) {
        let raw: Option<String> = c
            .query_row(
                "SELECT payload FROM sync_revisions WHERE object_key=?1 AND revision=?2",
                [k, id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(s) = raw {
            let r: Record = serde_json::from_str(&s).map_err(|_| invalid())?;
            return Ok(body(&r).clone());
        }
    }
    Ok(Value::Null)
}
fn candidate(c: &Connection, k: &str, a: &Record, b: &Record) -> DbResult<Option<Record>> {
    if parents(b).contains(&digest(a)?) {
        return Ok(Some(b.clone()));
    }
    let value = if body(a) == body(b) {
        Some(body(a).clone())
    } else {
        combine(k, &ancestor(c, k, a, b)?, body(a), body(b))
    };
    value.map(|v| successor(v, &[a, b])).transpose()
}
fn project(c: &Connection, k: &str, r: &Record, replace: bool) -> DbResult<()> {
    if !sensitive(k) {
        entities::project(c, k, body(r), replace)?
    }
    save(c, k, r, "head")
}
pub(super) fn apply(c: &Connection, k: &str, r: &Record) -> DbResult<bool> {
    if let Removal { target } = r {
        if stored(c, k, "kept")?.is_some() || super::export(c, target)?.is_none() {
            return Ok(true);
        }
        save(c, k, r, "pending")?;
        return Ok(false);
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
        touch(c, k)?;
        return Ok(true);
    }
    let Some(local) = export(c, k)? else {
        if sensitive(k) && c.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key=?1 AND state='forget')",
            [k], |r|r.get::<_,bool>(0),
        )? { return Ok(true) }
        if spec.0 == "draft"
            && c.query_row(
                "SELECT EXISTS(SELECT 1 FROM attempts WHERE id=?1)",
                [id],
                |row| row.get::<_, bool>(0),
            )?
        {
            save(c, k, r, "kept")?;
            return Ok(true);
        }
        project(c, k, r, false)?;
        return Ok(true);
    };
    if digest(&local)? == digest(r)?
        || parents(&local).contains(&digest(r)?)
        || body(&local)["status"] == "deleted"
    {
        return Ok(true);
    }
    if let Some(next) = candidate(c, k, &local, r)? {
        if body(&local) == body(&next)
            || !matches!(spec.0, "draft" | "suite" | "endless" | "wordLog")
        {
            if sensitive(k) && entities::read(c, k)?.is_some() && body(&local) != body(&next) {
                save(c, k, r, "kept")?;
                return Ok(false);
            }
            save(c, k, &local, "head")?;
            project(c, k, &next, true)?;
            return Ok(true);
        }
    }
    save(c, k, r, "pending")?;
    Ok(false)
}

fn current(c: &Connection, k: &str) -> DbResult<Option<Record>> {
    if let Some(id) = k.strip_prefix("a:") {
        return super::export(c, &format!("v:draft:{id}"));
    }
    super::export(c, k.strip_prefix("x:").unwrap_or(k))
}
pub fn review(c: &Connection, page: u32) -> DbResult<Value> {
    let tx = c.unchecked_transaction()?;
    let mut stmt=tx.prepare("SELECT object_key,revision,payload,state,saved_at FROM sync_revisions
        WHERE state IN ('pending','kept') OR (state='head' AND object_key LIKE 'v:ai%')
        UNION ALL SELECT object_key,'-','null','removed','' FROM sync_changes WHERE removed=1 AND
        (object_key LIKE 'a:%' OR object_key LIKE 'f:%') AND NOT EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='x:'||sync_changes.object_key)
        ORDER BY 4 DESC,5 DESC,1,2 LIMIT 6 OFFSET ?1")?;
    let mut rows = stmt.query([u64::from(page) * 6])?;
    let mut result = vec![];
    while let Some(row) = rows.next()? {
        let k: String = row.get(0)?;
        let state: String = row.get(3)?;
        let remote: Option<Record> =
            serde_json::from_str(&row.get::<_, String>(2)?).map_err(|_| invalid())?;
        let local = if state == "pending" {
            current(&tx, &k)?
        } else {
            None
        };
        let (base, merged) = match (&local, &remote) {
            (Some(a), Some(b)) if k.starts_with("v:") => {
                (ancestor(&tx, &k, a, b)?, candidate(&tx, &k, a, b)?)
            }
            _ => (Value::Null, None),
        };
        result.push(json!({"key":k,"revision":row.get::<_,String>(1)?,"state":state,"date":row.get::<_,String>(4)?,
            "expected":local.as_ref().map(digest).transpose()?,"local":local,"remote":remote,"base":base,"merged":merged}));
    }
    Ok(json!(result))
}

pub fn resolve(c: &Connection, generation: &str, request: &Value) -> DbResult<()> {
    let tx = c.unchecked_transaction()?;
    check_binding(&tx, generation)?;
    let k = request["key"].as_str().ok_or_else(invalid)?;
    let rev = request["revision"].as_str().ok_or_else(invalid)?;
    let choice = request["choice"].as_str().ok_or_else(invalid)?;
    if choice == "request" {
        let name = format!("x:{k}");
        let r = Removal { target: k.into() };
        validate(&name, &r)?;
        if !tx.query_row(
            "SELECT removed FROM sync_changes WHERE object_key=?1",
            [k],
            |row| row.get::<_, bool>(0),
        )? {
            return Err(invalid());
        }
        save(&tx, &name, &r, "request")?;
        tx.commit()?;
        return Ok(());
    }
    let raw:String=tx.query_row("SELECT payload FROM sync_revisions WHERE object_key=?1 AND revision=?2 AND state='pending'",[k,rev],|r|r.get(0))?;
    let other: Record = serde_json::from_str(&raw).map_err(|_| invalid())?;
    validate(k, &other)?;
    if digest(&other)? != rev {
        return Err(invalid());
    }
    let local = current(&tx, &k)?;
    if json!(local.as_ref().map(digest).transpose()?) != request["expected"] {
        return Err(invalid());
    }
    save(&tx, k, &other, "kept")?;
    if matches!(other, Record::Attempt { .. }) {
        if choice == "remote" {
            let draft = local.ok_or_else(invalid)?;
            save(&tx, &format!("v:draft:{}", &k[2..]), &draft, "kept")?;
            write_new(&tx, k, rev, &other, true)?;
        } else if choice != "both" {
            return Err(invalid());
        }
    } else if let Removal { target } = other {
        if choice == "delete" && local.is_some() {
            if let Some(id) = target.strip_prefix("a:") {
                crate::history::delete_attempt_graph_in_transaction(&tx, id)?;
                crate::learning_observations::learning_observations_rebuild_in_transaction(&tx)?;
            } else {
                let key = target.strip_prefix("f:").ok_or_else(invalid)?;
                let mut flag = crate::settings::get_setting(&tx, FLAGS, key)?
                    .ok_or_else(invalid)?
                    .value;
                flag["isFavorite"] = false.into();
                crate::settings::upsert_setting(&tx, FLAGS, key, &flag)?;
            }
        }
    } else if let Some(a) = local {
        let value = match choice {
            "both" | "local" => body(&a).clone(),
            "remote" => body(&other).clone(),
            "merge" => body(&candidate(&tx, k, &a, &other)?.ok_or_else(invalid)?).clone(),
            "edit" if body(&a)["content_text"].is_string() => {
                let mut value = body(&a).clone();
                value["content_text"] = request["text"].as_str().ok_or_else(invalid)?.into();
                value
            }
            _ => return Err(invalid()),
        };
        let next = successor(value, &[&a, &other])?;
        save(&tx, k, &a, "head")?;
        project(&tx, k, &next, true)?;
    } else if choice != "both" {
        return Err(invalid());
    }
    tx.commit()?;
    Ok(())
}
