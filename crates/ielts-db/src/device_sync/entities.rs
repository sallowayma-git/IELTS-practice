//! A fixed projection for each syncable entity. Only these identifiers become
//! SQL. No table names, clauses, paths or executable actions come from a peer.
use super::*;
use super::words;
use super::own_papers;
use rusqlite::{params, params_from_iter};
use serde_json::json;

pub(super) struct Spec(
    pub &'static str,
    pub &'static str,
    pub &'static str,
    pub &'static str,
    pub &'static str,
);
const SPECS:&[Spec]=&[
    Spec("list", "checklist_lists", "id", "name,color,builtin,position,created_at,updated_at", "builtin=0"),
    Spec("task", "checklist_tasks", "id", "list_id,parent_id,title,note,due_date,start_minute,repeat_days,repeat_until,priority,pinned,position,estimated_minutes,origin,skill_probe,why_text,status,closed_at,armed_at,receipt_id,focus_seconds,created_at,updated_at", "1"),
    Spec("mark", "attempt_annotations", "id", "attempt_id,asset_id,scope,question_id,kind,anchor_json,note_text,created_at,updated_at", "1"),
    // Words are keyed by normalized term; `words.rs` owns how they are read and written.
    Spec("word", "vocabulary_items", "normalized_term", "term", "1"),
    Spec("wordLog", "vocabulary_answer_log", "id", "term", "1"),
    Spec("wordList", "vocabulary_list_metadata", "list_id", "term", "1"),
    Spec("wordKnown", "vocabulary_dictation_known", "item_id", "term", "1"),
    Spec("wordDismiss", "vocabulary_dictation_dismissals", "item_id", "term", "1"),
    Spec("rating", "practice_review_ratings", "asset_id,rated_day", "grade,rated_at", "1"),
    Spec("note", "settings", "namespace,key", "value_json,updated_at", "{r}namespace IN ('mistake_reasons','mistake_entries','day-mood','vocabulary-list-content','vocabulary-list-order') OR ({r}namespace='frontend-preferences' AND {r}key IN ('vocabulary-notes','vocabulary-custom-lists','reading-vocabulary-occurrences'))"),
    Spec("plan", "study_plans", "id", "user_id,goal,available_minutes,target_date,created_at,updated_at", "id NOT LIKE 'daily:%'"),
    Spec("planItem", "study_plan_items", "id", "plan_id,skill_probe,why_text,estimated_minutes,done,created_at", "plan_id NOT LIKE 'daily:%'"),
    Spec("feedback", "writing_feedback_entries", "id", "attempt_id,kind,body,anchor_start,anchor_end,created_at,updated_at,revision", "1"),
    Spec("essay", "writing_topics", "asset_id", "task_type,title_json,image_path,is_official,created_at,updated_at,chart_facts", "is_official=0"),
    Spec("schedule", "vocabulary_memory", "item_id", "", "1"),
    Spec("draft", "attempts", "id", "activity,asset_id,mode,suite_id,status,started_at,submitted_at,completed_at,duration_ms,score_value,score_scale,correct_count,question_count,title_snapshot,prompt_snapshot,content_text,schema_version,created_at,updated_at,task_type,submitted_asset_fingerprint,chart_facts_snapshot,chart_image_snapshot", "status IN ('draft','active') AND suite_id IS NULL AND activity IN ('reading','listening','writing') AND mode IN ('single','endless','bank','freeform')"),
    Spec("suite", "reading_suites", "id", "flow_mode,status,current_index,frequency_scope,workflow_json,completed_at,created_at,updated_at", "1"),
    Spec("endless", "endless_sessions", "id", "status,pool_policy_json,pool_json,current_asset_id,current_attempt_id,completed_asset_ids_json,created_at,updated_at", "status='active'"),
    Spec("aiDaily", "daily_journals", "id", "journal_date,version,rendered_markdown,source_hash", "status='published'"),
    Spec("aiWeekly", "weekly_digests", "run_id", "digest_json,updated_at", "1"),
    Spec("aiCoach", "coach_messages", "id", "thread_id,role,content,created_at,sequence", "role IN ('user','assistant') AND status='completed'"),
    Spec("aiFeedback", "coach_feedback", "id", "coach_message_id,feedback_kind,created_at", "1"),
    Spec("aiAgent", "agent_messages", "id", "thread_id,role,content,created_at,sequence", "role IN ('user','assistant')"),
    Spec("aiMemory", "memory_items", "id", "namespace,canonical_key,content,status,version,updated_at", "status IN ('active','deleted')"),
    Spec("aiPreference", "explicit_user_preferences", "user_id,preference_key,scope", "value_json,status,updated_at", "1"),
    Spec("aiMemoryFeedback", "memory_feedback", "id", "memory_id,feedback_kind,created_at", "1"),
    Spec("aiThread", "coach_threads", "id", "title,created_at,attempt_id,asset_id", "1"),
    Spec("aiAgentThread", "agent_threads", "id", "title,created_at", "1"),
    Spec("aiLink", "coach_reask_links", "parent_assistant_message_id,new_user_message_id", "feedback_kind,created_at", "1"),
];

impl Spec {
    fn identity(&self, prefix: &str) -> String {
        let keys = self
            .2
            .split(',')
            .map(|k| format!("{prefix}{k}"))
            .collect::<Vec<_>>();
        if keys.len() == 1 {
            keys[0].clone()
        } else {
            format!("json_array({})", keys.join(","))
        }
    }
    fn columns(&self) -> String {
        format!("{},{}", self.2, self.3)
    }
    fn filter(&self, row: &str) -> String {
        self.4.replace("{r}", row)
    }
    fn object(&self) -> String {
        let pairs = self
            .columns()
            .split(',')
            .map(|col| format!("'{col}',{col}"))
            .collect::<Vec<_>>();
        format!("json_object({})", pairs.join(","))
    }
    // json_array is the public identity used by the catalog and frozen triggers.
    // Equality on the individual columns lets SQLite seek the original primary key.
    fn select_one(&self) -> String {
        let predicate = self.2.split(',')
            .map(|column| format!("{column}=?"))
            .collect::<Vec<_>>()
            .join(" AND ");
        format!(
            "SELECT {} FROM {} WHERE {predicate} AND ({})",
            self.object(),
            self.1,
            self.filter("")
        )
    }
    pub(super) fn one(&self, c: &Connection, id: &str) -> DbResult<Option<Value>> {
        let mut stmt = c.prepare_cached(&self.select_one())?;
        let raw: Option<String> = if stmt.parameter_count() == 1 {
            stmt.query_row([id], |r| r.get(0)).optional()?
        } else {
            let keys: Vec<String> = serde_json::from_str(id).map_err(|_| invalid())?;
            if keys.len() != stmt.parameter_count() || serde_json::to_string(&keys).map_err(|_| invalid())? != id {
                return Err(invalid());
            }
            stmt.query_row(params_from_iter(keys), |r| r.get(0)).optional()?
        };
        raw.map(|s| serde_json::from_str(&s).map_err(|_| invalid()))
            .transpose()
    }
    pub(super) fn write(
        &self,
        c: &Connection,
        id: &str,
        row: &Value,
        replace: bool,
    ) -> DbResult<()> {
        let keys = self
            .2
            .split(',')
            .map(|k| row[k].as_str().ok_or_else(invalid))
            .collect::<DbResult<Vec<_>>>()?;
        let actual = if keys.len() == 1 {
            keys[0].to_string()
        } else {
            json!(keys).to_string()
        };
        if actual != id {
            return Err(invalid());
        }
        let columns = self.columns();
        for col in columns.split(',') {
            let v = row.get(col).ok_or_else(invalid)?;
            if v.is_object() || v.is_array() || v.is_boolean() {
                return Err(invalid());
            }
            if !v.is_null() && col.ends_with("_json") {
                json_field(v)?;
            }
        }
        let values = columns
            .split(',')
            .map(|col| format!("json_extract(?1,'$.{col}')"))
            .collect::<Vec<_>>()
            .join(",");
        let mut sql = format!("INSERT INTO {} ({columns}) VALUES ({values})", self.1);
        if replace {
            let updates = self
                .3
                .split(',')
                .map(|k| format!("{k}=excluded.{k}"))
                .collect::<Vec<_>>()
                .join(",");
            sql.push_str(&format!(" ON CONFLICT({}) DO UPDATE SET {updates}", self.2));
        }
        c.prepare_cached(&sql)?.execute([row.to_string()])?;
        Ok(())
    }
}
pub(super) fn split(key: &str) -> DbResult<(&'static Spec, &str)> {
    let (kind, id) = key
        .strip_prefix("v:")
        .and_then(|k| k.split_once(':'))
        .ok_or_else(invalid)?;
    if id.is_empty() || id.len() > 2048 || id.chars().any(char::is_control) {
        return Err(invalid());
    }
    Ok((SPECS.iter().find(|s| s.0 == kind).ok_or_else(invalid)?, id))
}
pub fn sensitive(key: &str) -> bool {
    key.starts_with("v:ai")
}
pub fn attachment(key: &str) -> bool {
    key.starts_with("v:essay:")
}
pub(super) fn kind_of(key: &str) -> Option<&'static str> {
    split(key).ok().map(|(s, _)| s.0)
}

// ---- triggers ----------------------------------------------------------------
// The SQL below is generated once into migrations/0003_sync_triggers.sql. A
// released schema step runs that frozen text, never this function.

#[cfg_attr(not(test), allow(dead_code))]
fn lookup(p: &str) -> String {
    format!("(SELECT normalized_term FROM vocabulary_items WHERE id={p}item_id)")
}
/// SQL for the object id of a row, and the guard that says it can be exported.
#[cfg_attr(not(test), allow(dead_code))]
fn row_key(spec: &Spec, p: &str) -> (String, String) {
    let usable = |t: &str| format!("length({t}) BETWEEN 1 AND 512");
    match spec.0 {
        "word" => (format!("{p}normalized_term"), usable(&format!("{p}normalized_term"))),
        // A log keeps its own id; only its word has to be usable (a cascade delete leaves none).
        "wordLog" => (format!("{p}id"), usable(&lookup(p))),
        "wordKnown" | "wordDismiss" | "schedule" => (lookup(p), usable(&lookup(p))),
        "wordList" => (format!("json_array({p}list_id,{})", lookup(p)), usable(&lookup(p))),
        _ => (spec.identity(p), "1".into()),
    }
}
#[cfg_attr(not(test), allow(dead_code))]
fn touch(key: &str, removed: &str) -> String {
    format!("INSERT INTO sync_changes(object_key,removed) VALUES('v:'||{key},{removed})
        ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;")
}
#[cfg_attr(not(test), allow(dead_code))]
fn word_gone(p: &str) -> String {
    format!("NOT EXISTS(SELECT 1 FROM vocabulary_items WHERE normalized_term={p}normalized_term)")
}
#[cfg_attr(not(test), allow(dead_code))]
fn entity_statements(spec: &Spec, op: &str, key: &str) -> Vec<String> {
    let name = spec.0;
    let removed = if op != "DELETE" { "0".to_string() } else if name == "word" { word_gone("OLD.") } else { "1".into() };
    let mut out = vec![touch(&format!("'{name}:'||{key}"), &removed)];
    if name == "word" && op == "INSERT" {
        // A word that comes back is news again: what peers sent about it
        // before it was deleted here must be allowed to arrive.
        out.push("DELETE FROM sync_revisions WHERE state='seen' AND (object_key LIKE 'v:word%' OR object_key LIKE 'v:schedule:%');".into());
    }
    if name == "word" && op == "UPDATE" {
        // A rename moves the word from one key to another.
        out.push(format!("INSERT INTO sync_changes(object_key,removed) SELECT 'v:word:'||OLD.normalized_term,{}
            WHERE OLD.normalized_term<>NEW.normalized_term AND length(OLD.normalized_term) BETWEEN 1 AND 512
            ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;", word_gone("OLD.")));
    }
    out
}
#[cfg_attr(not(test), allow(dead_code))]
fn condition(spec: &Spec, op: &str, row: &str) -> String {
    match spec.0 {
        "note" => spec.filter(row),
        "draft" if op == "DELETE" => "OLD.status IN ('active','draft')".into(),
        "draft" if op == "UPDATE" => "(NEW.status IN ('active','draft') OR OLD.status IN ('active','draft'))".into(),
        "draft" => "NEW.status IN ('active','draft')".into(),
        "essay" => format!("{row}is_official=0"),
        _ => "1".into(),
    }
}
#[cfg_attr(not(test), allow(dead_code))]
const PARTS: &[(&str, &str)] = &[
    ("writing_drafts", "'v:draft:'||$.attempt_id"),
    ("attempt_answers", "(SELECT CASE WHEN suite_id IS NULL THEN 'v:draft:'||id ELSE 'v:suite:'||suite_id END FROM attempts WHERE id=$.attempt_id AND (status IN ('draft','active') OR suite_id IS NOT NULL))"),
    ("reading_suite_items", "'v:suite:'||$.suite_id"),
    ("reading_timer_states", "coalesce('v:draft:'||$.attempt_id,'v:suite:'||$.suite_id,'v:endless:'||$.endless_id)"),
    ("settings", "CASE WHEN $.namespace='listening_draft' THEN 'v:draft:'||$.key END"),
    ("attempts", "'v:suite:'||$.suite_id"),
];
#[cfg_attr(not(test), allow(dead_code))]
const COPIES: &str = "CREATE TRIGGER sync_forget_memory AFTER UPDATE OF status ON memory_items
WHEN NEW.status='deleted'
BEGIN
    DELETE FROM sync_revisions WHERE object_key='v:aiMemory:'||NEW.id;
    INSERT INTO sync_revisions VALUES ('v:aiMemory:'||NEW.id,'forget','null','forget',datetime('now'))
    ON CONFLICT DO NOTHING;
END;
CREATE TRIGGER sync_clear_attempt_copies AFTER DELETE ON attempts
BEGIN
    DELETE FROM sync_revisions WHERE object_key IN ('v:draft:'||OLD.id,'a:'||OLD.id);
END;
CREATE TRIGGER sync_reset_schedule AFTER DELETE ON vocabulary_memory
BEGIN
    DELETE FROM sync_schedules WHERE item_id=OLD.item_id;
END;
";
/// Every trigger the sync layer needs on the entity tables.
#[cfg_attr(not(test), allow(dead_code))]
pub fn trigger_sql() -> String {
    let mut sql = String::from("-- Generated by device_sync::entities::trigger_sql. Frozen with schema 11.\n");
    sql.push_str(COPIES);
    for spec in SPECS {
        if spec.0.starts_with("ai") {
            // A deleted source must never become a relay archive.
            let key = spec.identity("OLD.");
            let (name, table) = (spec.0, spec.1);
            sql.push_str(&format!("CREATE TRIGGER sync_purge_{name} AFTER DELETE ON {table}
WHEN EXISTS(SELECT 1 FROM sync_binding) OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:{name}:'||{key})
BEGIN
DELETE FROM sync_revisions WHERE object_key='v:{name}:'||{key};
INSERT INTO sync_revisions VALUES('v:{name}:'||{key},'forget','null','forget',datetime('now'));
END;
"));
        }
        for op in ["INSERT", "UPDATE", "DELETE"] {
            let row = if op == "DELETE" { "OLD." } else { "NEW." };
            let (key, guard) = row_key(spec, row);
            let cond = condition(spec, op, row);
            let body = entity_statements(spec, op, &key).join("\n  ");
            let (name, table) = (spec.0, spec.1);
            sql.push_str(&format!("CREATE TRIGGER sync_{name}_{op} AFTER {op} ON {table}
WHEN EXISTS(SELECT 1 FROM sync_binding) AND ({cond}) AND ({guard})
BEGIN
  {body}
END;
"));
        }
    }
    for (table, expression) in PARTS {
        for op in ["INSERT", "UPDATE", "DELETE"] {
            let key = expression.replace('$', if op == "DELETE" { "OLD" } else { "NEW" });
            sql.push_str(&format!("CREATE TRIGGER sync_part_{table}_{op} AFTER {op} ON {table}
WHEN EXISTS(SELECT 1 FROM sync_binding) AND ({key}) IS NOT NULL
BEGIN INSERT INTO sync_changes(object_key,removed) VALUES({key},0)
  ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;
"));
        }
    }
    sql
}
/// The triggers a development build created before the layout marker existed
/// or that `trigger_sql` replaces. The attempt and favourite triggers of
/// `0003_device_sync.sql` are not among them.
pub(crate) fn drop_triggers(c: &Connection) -> DbResult<()> {
    let keep = ["attempts", "attempt_answers", "writing_evaluations", "learning_events", "settings"];
    let mut q = c.prepare("SELECT name FROM sqlite_schema WHERE type='trigger' AND name LIKE 'sync\\_%' ESCAPE '\\'")?;
    let names = q.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    for name in names {
        let frozen = ["insert", "update", "delete"].iter().any(|op| {
            keep.iter().any(|t| name == format!("sync_{t}_{op}"))
        });
        if !frozen {
            c.execute_batch(&format!("DROP TRIGGER \"{name}\""))?;
        }
    }
    Ok(())
}

pub(super) fn enumerate(c: &Connection, keys: &mut BTreeMap<String, bool>) -> DbResult<()> {
    for spec in SPECS.iter().filter(|s| !words::KINDS.contains(&s.0)) {
        let mut q = c.prepare(&format!(
            "SELECT {} FROM {} WHERE {}",
            spec.identity(""),
            spec.1,
            spec.filter("")
        ))?;
        for r in q.query_map([], |r| r.get::<_, String>(0))? {
            keys.insert(format!("v:{}:{}", spec.0, r?), false);
        }
    }
    words::keys(c, keys)?;
    let mut stmt=c.prepare("SELECT object_key FROM sync_revisions WHERE state IN ('archive','forget','request') OR (state='head' AND object_key LIKE 'v:ai%')")?;
    for k in stmt.query_map([], |r| r.get::<_, String>(0))? {
        keys.insert(k?, false);
    }
    Ok(())
}

pub(super) fn read(c: &Connection, key: &str) -> DbResult<Option<Value>> {
    let (spec, id) = split(key)?;
    if words::KINDS.contains(&spec.0) {
        return words::read(c, spec.0, id);
    }
    let Some(mut v) = spec.one(c, id)? else {
        return Ok(None);
    };
    match spec.0 {
        "aiMemory" if v["status"] == "deleted" => {
            return Ok(Some(json!({"id":id,"status":"deleted"})))
        }
        "draft" | "suite" | "endless" => handoff::extend(c, spec.0, id, &mut v)?,
        "note" => {
            let value = json_field(&v["value_json"])?;
            let (ns, k) = (v["namespace"].as_str().unwrap_or(""), v["key"].as_str().unwrap_or(""));
            v["value"] = words::note_out(c, ns, k, &value)?;
            v.as_object_mut().unwrap().remove("value_json");
        }
        "task" => {
            let mut q =
                c.prepare_cached("SELECT segment,seconds FROM sync_focus WHERE task_id=?1")?;
            let focus = q
                .query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))?
                .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
            v["segments"] = json!(focus);
        }
        "essay" => {
            if let Some(image) = v["image_path"].as_str() {
                let image = crate::charts::expand(c,image.to_owned())?;
                crate::writing::topics::validate_inline_chart_image(&image)?;
                v["image_path"] = image.into();
            }
            let (category,difficulty):(String,String)=c.query_row("SELECT category,difficulty FROM practice_assets WHERE id=?1 AND activity='writing' AND category IS NOT NULL AND difficulty IS NOT NULL",[id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or_else(invalid)?;
            v["category"] = category.into();
            v["difficulty"] = difficulty.into();
        }
        _ => (),
    }
    Ok(Some(v))
}

/// Put back what the last agreed revision said about things this machine
/// cannot show: words the learner deleted, an attempt that never arrived.
pub(super) fn overlay(c: &Connection, key: &str, v: &mut Value, head: &Value) -> DbResult<()> {
    let (spec, _) = split(key)?;
    match spec.0 {
        "word" if v["source_attempt_id"].is_null() => {
            let kept = head["source_attempt_id"].as_str().filter(|a| {
                !c.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE id=?1)", [a], |r| r.get::<_, bool>(0)).unwrap_or(true)
            });
            if let Some(a) = kept {
                v["source_attempt_id"] = a.into();
            }
        }
        "note" => {
            let (ns, k) = (v["namespace"].as_str().unwrap_or("").to_owned(), v["key"].as_str().unwrap_or("").to_owned());
            let mut value = v["value"].clone();
            words::note_carry(c, &ns, &k, &mut value, &head["value"])?;
            // Editing only a local highlight moves the row's stamp but is
            // not a new revision.
            if own_papers::is_sources(&ns, &k) && value == head["value"] {
                v["updated_at"] = head["updated_at"].clone();
            }
            v["value"] = value;
        }
        _ => (),
    }
    Ok(())
}

fn put_note(c: &Connection, id: &str, v: &Value) -> DbResult<()> {
    let ns = v["namespace"].as_str().ok_or_else(invalid)?;
    let k = v["key"].as_str().ok_or_else(invalid)?;
    let listed = matches!(ns, "mistake_reasons" | "mistake_entries" | "day-mood")
        || words::is_vocab_note(ns, k);
    if !listed || json!([ns, k]).to_string() != id {
        return Err(invalid());
    }
    let mut value = words::note_in(c, ns, k, &v["value"])?;
    if own_papers::is_sources(ns, k) {
        own_papers::keep_own_sources(c, &mut value)?;
    }
    // The stamp is part of the document: applying it must not make a new edit.
    c.execute("INSERT INTO settings(namespace,key,value_json,updated_at) VALUES(?1,?2,?3,?4)
        ON CONFLICT(namespace,key) DO UPDATE SET value_json=excluded.value_json,updated_at=excluded.updated_at",
        params![ns, k, value.to_string(), v["updated_at"].as_str().ok_or_else(invalid)?])?;
    match ns {
        "mistake_entries" => crate::mistake_book::index_reasons(c, Some(k))?,
        "mistake_reasons" => crate::mistake_book::index_reason_references(c, k)?,
        _ => (),
    }
    Ok(())
}

pub(super) fn project(c: &Connection, key: &str, v: &Value, replace: bool) -> DbResult<()> {
    let (spec, id) = split(key)?;
    if sensitive(key) {
        return Err(invalid());
    }
    let mut expect = v.clone();
    match spec.0 {
        kind if words::KINDS.contains(&kind) => words::write(c, kind, id, v)?,
        "draft" | "suite" | "endless" => handoff::project(c, spec, id, v, replace)?,
        "essay" => crate::writing::topics::import_synced_topic(c, id, v)?,
        "note" => put_note(c, id, v)?,
        "task" => {
            if let Some(parent) = v["parent_id"].as_str() {
                let valid:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM checklist_tasks WHERE id=?1 AND parent_id IS NULL AND id<>?2)",[parent,id],|r|r.get(0))?;
                if !valid {
                    return Err(unavailable());
                }
            }
            // A receipt belongs to one task; the first holder keeps it.
            if let Some(receipt) = v["receipt_id"].as_str() {
                let taken: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM checklist_tasks WHERE receipt_id=?1 AND id<>?2)", [receipt, id], |r| r.get(0))?;
                if taken {
                    expect["receipt_id"] = Value::Null;
                }
            }
            spec.write(c, id, &expect, replace)?;
            let parts = v["segments"].as_object().ok_or_else(invalid)?;
            c.execute("DELETE FROM sync_focus WHERE task_id=?1", [id])?;
            for (part, seconds) in parts {
                c.execute(
                    "INSERT INTO sync_focus VALUES(?1,?2,?3)",
                    params![id, part, seconds.as_i64().ok_or_else(invalid)?],
                )?;
            }
        }
        "mark" => {
            if let Some(before) = spec.one(c, id)? {
                if before["asset_id"] != v["asset_id"] || before["attempt_id"] != v["attempt_id"] {
                    return Err(invalid());
                }
            }
            spec.write(c, id, v, replace)?;
        }
        _ => spec.write(c, id, v, replace)?,
    }
    // A word may lose a dangling attempt link, and a vocabulary setting
    // leaves out words the learner deleted: those only have to exist.
    let back = read(c, key)?;
    let same = |x: &Value| {
        let mut x = x.clone();
        if spec.0 == "word" {
            x["source_attempt_id"] = Value::Null;
        }
        x
    };
    let loose = spec.0 == "note" && words::is_vocab_note(v["namespace"].as_str().unwrap_or(""), v["key"].as_str().unwrap_or(""));
    let ok = match &back {
        Some(b) if loose => b["namespace"] == v["namespace"],
        Some(b) => same(b) == same(&expect),
        None => false,
    };
    if !ok {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composite_lookups_seek_every_key_column_and_reject_aliases() {
        let mut c = Connection::open_in_memory().unwrap();
        crate::migrate(&mut c).unwrap();
        for spec in SPECS.iter().filter(|s| s.2.contains(',')) {
            let sql = format!("EXPLAIN QUERY PLAN {}", spec.select_one());
            let args = params_from_iter(spec.2.split(','));
            let plan: String = c.query_row(&sql, args, |r| r.get(3)).unwrap();
            assert!(plan.contains("SEARCH"), "{plan}");
            for col in spec.2.split(',') {
                assert!(plan.contains(&format!("{col}=?")), "{plan}");
            }
            for bad in [r#"["only"]"#, r#"["a",1]"#, r#"["a", "b"]"#, "garbage"] {
                assert!(spec.one(&c, bad).is_err(), "{} {bad}", spec.0);
            }
        }
    }

    #[test]
    fn cold_rating_catalog_matches_legacy_keys_and_digests_and_stays_idle() {
        let mut c = Connection::open_in_memory().unwrap();
        crate::migrate(&mut c).unwrap();
        c.execute("INSERT INTO sync_binding VALUES(1,'test',1)", []).unwrap();
        let asset = "a:题,\"\\\n";
        c.execute("INSERT INTO practice_assets(schema_version,id,activity,source_kind,title,fingerprint,created_at,updated_at)
            VALUES(1,?1,'reading','builtin','t','v1','now','now')", [asset]).unwrap();
        let spec = split("v:rating:x").unwrap().0;
        for (first, last) in [(1, 1_000), (1_001, 10_000)] {
            c.execute("WITH RECURSIVE days(n) AS (
                SELECT ?1 UNION ALL SELECT n+1 FROM days WHERE n<?2
            ) INSERT INTO practice_review_ratings(asset_id,rated_day,grade,rated_at)
                SELECT ?3,date('2000-01-01','+'||n||' days'),n%4,'now' FROM days",
                params![first, last, asset]).unwrap();
            let mut catalog = Catalog::default();
            let started = std::time::Instant::now();
            catalog.refresh(&c, "test").unwrap();
            let cold = started.elapsed();
            let before = catalog.index.clone();
            let serial = catalog.watermark();
            let started = std::time::Instant::now();
            catalog.refresh(&c, "test").unwrap();
            eprintln!("{last} ratings, cold {cold:?}, idle {:?}", started.elapsed());
            assert_eq!(catalog.index, before);
            assert_eq!(catalog.watermark(), serial);
            let sql = format!("SELECT {},{} FROM {}", spec.identity(""), spec.object(), spec.1);
            let mut q = c.prepare(&sql).unwrap();
            let mut rows = q.query([]).unwrap();
            let mut count = 0;
            while let Some(row) = rows.next().unwrap() {
                let key = format!("v:rating:{}", row.get::<_, String>(0).unwrap());
                let body = serde_json::from_str(&row.get::<_, String>(1).unwrap()).unwrap();
                let legacy = Record::Document { body, parents: vec![] };
                assert_eq!(catalog.index[&key], digest(&legacy).unwrap());
                count += 1;
            }
            assert_eq!(count, last);
        }
    }

    #[test]
    fn either_mistake_sync_order_and_later_renames_are_immediately_searchable() {
        for entries_first in [true, false] {
            let mut conn = Connection::open_in_memory().unwrap();
            crate::migrate(&mut conn).unwrap();
            let apply = |ns: &str, key: &str, value: Value| {
                let id = format!("v:note:{}", json!([ns, key]));
                let wire = json!({"namespace": ns, "key": key, "value": value, "updated_at": "2026-01-01"});
                project(&conn, &id, &wire, true).unwrap();
                assert_eq!(read(&conn, &id).unwrap(), Some(wire));
            };
            let labels = || {
                apply("mistake_reasons", "custom", json!("Synonym mismatch"));
                apply("mistake_reasons", "location", json!("Wrong paragraph"));
            };
            let hits = |term: &str| crate::recall::search_recall(&conn, term, &["mistake".into()], 10)
                .unwrap().into_iter().map(|hit| hit.ref_id).collect::<Vec<_>>();
            if !entries_first { labels(); }
            for question in ["q1", "q2"] {
                let key = json!(["answer", question]).to_string();
                apply("mistake_entries", &key, json!({
                    "attemptId":"answer", "reasonIds":["location","custom"], "note":"Check wording"
                }));
            }
            if entries_first { labels(); }
            for term in ["Synonym mismatch", "Wrong paragraph", "Check wording"] {
                assert_eq!(hits(term).len(), 2, "{term}");
            }
            apply("mistake_reasons", "custom", json!("Rephrasing"));
            assert!(hits("Synonym mismatch").is_empty());
            assert_eq!(hits("Rephrasing").len(), 2);
            let first = json!(["answer", "q1"]).to_string();
            apply("mistake_entries", &first, json!({"attemptId":"answer", "reasonIds":["custom"], "note":"Edited"}));
            assert_eq!(hits("Edited"), [first]);
            assert_eq!(hits("Wrong paragraph"), [json!(["answer", "q2"]).to_string()]);
            assert_eq!(hits("Rephrasing").len(), 2);
            apply("mistake_reasons", "location", Value::Null);
            assert!(hits("Wrong paragraph").is_empty());
        }
    }

    const FILE: &str = include_str!("../../migrations/0003_sync_triggers.sql");
    /// Run with `WRITE_SYNC_TRIGGERS=1` to regenerate the frozen file.
    #[test]
    fn frozen_trigger_sql_matches_the_entity_table() {
        let fresh = trigger_sql();
        if std::env::var_os("WRITE_SYNC_TRIGGERS").is_some() {
            std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/migrations/0003_sync_triggers.sql"), &fresh).unwrap();
            return;
        }
        assert_eq!(FILE.replace("\r\n", "\n"), fresh);
    }
}
