//! A fixed projection for each syncable entity. Only these identifiers become
//! SQL. No table names, clauses, paths or executable actions come from a peer.
use super::*;
use rusqlite::params;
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
    Spec("word", "vocabulary_items", "id", "term,normalized_term,definition,phonetic,part_of_speech,example,source_asset_id,source_attempt_id,tags_json,created_at,updated_at", "1"),
    Spec("wordLog", "vocabulary_answer_log", "id", "item_id,list_id,session_id,answered_at,recognition,grade,spelling_answer,spelling_misses,skipped,cycle_type,intra_cycles,final,answer_mode,practice_mode", "1"),
    Spec("wordList", "vocabulary_list_metadata", "list_id,item_id", "metadata_json,updated_at", "1"),
    Spec("wordKnown", "vocabulary_dictation_known", "item_id", "marked_at", "1"),
    Spec("wordDismiss", "vocabulary_dictation_dismissals", "item_id", "dismissed_at", "1"),
    Spec("rating", "practice_review_ratings", "asset_id,rated_day", "grade,rated_at", "1"),
    Spec("note", "settings", "namespace,key", "value_json", "namespace IN ('mistake_reasons','mistake_entries','day-mood') OR (namespace='frontend-preferences' AND key IN ('vocabulary-notes','vocabulary-custom-lists','reading-vocabulary-occurrences'))"),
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
    fn object(&self) -> String {
        let pairs = self
            .columns()
            .split(',')
            .map(|col| format!("'{col}',{col}"))
            .collect::<Vec<_>>();
        format!("json_object({})", pairs.join(","))
    }
    pub(super) fn one(&self, c: &Connection, id: &str) -> DbResult<Option<Value>> {
        let sql = format!(
            "SELECT {} FROM {} WHERE {}=?1 AND ({})",
            self.object(),
            self.1,
            self.identity(""),
            self.4
        );
        let raw: Option<String> = c
            .prepare_cached(&sql)?
            .query_row([id], |r| r.get(0))
            .optional()?;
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

pub fn install_watchers(c: &Connection) -> DbResult<()> {
    for spec in SPECS {
        if spec.0.starts_with("ai") {
            // A deleted source must never become a relay archive, even if the
            // user removed it while sync was turned off.
            let key = spec.identity("OLD.");
            let (name, table) = (spec.0, spec.1);
            c.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS sync_purge_{name}
                AFTER DELETE ON {table}
                WHEN EXISTS(SELECT 1 FROM sync_binding)
                  OR EXISTS(SELECT 1 FROM sync_revisions WHERE object_key='v:{name}:'||{key})
                BEGIN
                DELETE FROM sync_revisions WHERE object_key='v:{name}:'||{key};
                INSERT INTO sync_revisions VALUES('v:{name}:'||{key},'forget','null','forget',datetime('now'));
                END;"))?;
        }
        for op in ["INSERT", "UPDATE", "DELETE"] {
            let row = if op == "DELETE" { "OLD." } else { "NEW." };
            let key = spec.identity(row);
            let condition = match spec.0 {
                "note" => spec
                    .4
                    .replace("namespace", &format!("{row}namespace"))
                    .replace(" key IN", &format!(" {row}key IN")),
                "draft" if op == "DELETE" => "OLD.status IN ('active','draft')".into(),
                "draft" if op == "UPDATE" => {
                    "(NEW.status IN ('active','draft') OR OLD.status IN ('active','draft'))".into()
                }
                "draft" => "NEW.status IN ('active','draft')".into(),
                "essay" => format!("{row}is_official=0"),
                _ => "1".into(),
            };
            let removed = u8::from(op == "DELETE");
            let name = spec.0;
            let table = spec.1;
            c.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS sync_{name}_{op} AFTER {op} ON {table}
                WHEN EXISTS(SELECT 1 FROM sync_binding) AND ({condition})
                BEGIN
                  INSERT INTO sync_changes(object_key,removed) VALUES('v:{name}:'||{key},{removed})
                    ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=excluded.removed;
                END;"))?;
        }
    }
    for (table,expression) in [
        ("writing_drafts","'v:draft:'||$.attempt_id"),
        ("attempt_answers","(SELECT CASE WHEN suite_id IS NULL THEN 'v:draft:'||id ELSE 'v:suite:'||suite_id END FROM attempts WHERE id=$.attempt_id AND (status IN ('draft','active') OR suite_id IS NOT NULL))"),
        ("reading_suite_items","'v:suite:'||$.suite_id"),
        ("reading_timer_states","coalesce('v:draft:'||$.attempt_id,'v:suite:'||$.suite_id,'v:endless:'||$.endless_id)"),
        ("settings","CASE WHEN $.namespace='listening_draft' THEN 'v:draft:'||$.key END"),
        ("attempts","'v:suite:'||$.suite_id")
    ]{
        for op in ["INSERT","UPDATE","DELETE"]{
            let key=expression.replace('$',if op=="DELETE"{"OLD"}else{"NEW"});
            c.execute_batch(&format!("CREATE TRIGGER IF NOT EXISTS sync_part_{table}_{op} AFTER {op} ON {table}
              WHEN EXISTS(SELECT 1 FROM sync_binding) AND ({key}) IS NOT NULL
              BEGIN INSERT INTO sync_changes(object_key,removed) VALUES({key},0)
                ON CONFLICT(object_key) DO UPDATE SET serial=excluded.serial,removed=0; END;"))?;
        }
    }
    Ok(())
}

pub(super) fn enumerate(c: &Connection, keys: &mut BTreeMap<String, bool>) -> DbResult<()> {
    for spec in SPECS {
        let mut q = c.prepare(&format!(
            "SELECT {} FROM {} WHERE {}",
            spec.identity(""),
            spec.1,
            spec.4
        ))?;
        for r in q.query_map([], |r| r.get::<_, String>(0))? {
            keys.insert(format!("v:{}:{}", spec.0, r?), false);
        }
    }
    let mut stmt=c.prepare("SELECT object_key FROM sync_revisions WHERE state IN ('archive','forget','request') OR (state='head' AND object_key LIKE 'v:ai%')")?;
    for k in stmt.query_map([], |r| r.get::<_, String>(0))? {
        keys.insert(k?, false);
    }
    Ok(())
}

pub(super) fn read(c: &Connection, key: &str) -> DbResult<Option<Value>> {
    let (spec, id) = split(key)?;
    if spec.0 == "schedule" {
        return schedule::body(c, id);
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
            v["value"] = json_field(&v["value_json"])?;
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
                crate::writing::topics::validate_inline_chart_image(image)?
            }
            let (category,difficulty):(String,String)=c.query_row("SELECT category,difficulty FROM practice_assets WHERE id=?1 AND activity='writing' AND category IS NOT NULL AND difficulty IS NOT NULL",[id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or_else(invalid)?;
            v["category"] = category.into();
            v["difficulty"] = difficulty.into();
        }
        _ => (),
    }
    Ok(Some(v))
}

pub(super) fn project(c: &Connection, key: &str, v: &Value, replace: bool) -> DbResult<()> {
    let (spec, id) = split(key)?;
    if sensitive(key) {
        return Err(invalid());
    }
    match spec.0 {
        "schedule" => schedule::apply(c, id, v)?,
        "draft" | "suite" | "endless" => handoff::project(c, spec, id, v, replace)?,
        "essay" => crate::writing::topics::import_synced_topic(c, id, v)?,
        "note" => {
            let ns = v["namespace"].as_str().ok_or_else(invalid)?;
            let k = v["key"].as_str().ok_or_else(invalid)?;
            if !matches!(
                ns,
                "mistake_reasons" | "mistake_entries" | "day-mood" | "frontend-preferences"
            ) || (ns == "frontend-preferences"
                && !matches!(
                    k,
                    "vocabulary-custom-lists"
                        | "vocabulary-notes"
                        | "reading-vocabulary-occurrences"
                ))
                || json!([ns, k]).to_string() != id
            {
                return Err(invalid());
            }
            crate::settings::upsert_setting(c, ns, k, &v["value"])?;
            if ns == "mistake_reasons" {
                crate::mistake_book::index_reasons(c, Some(k))?;
            }
        }
        "task" => {
            if let Some(parent) = v["parent_id"].as_str() {
                let valid:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM checklist_tasks WHERE id=?1 AND parent_id IS NULL AND id<>?2)",[parent,id],|r|r.get(0))?;
                if !valid {
                    return Err(invalid());
                }
            }
            spec.write(c, id, v, replace)?;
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
    if read(c, key)?.as_ref() != Some(v) {
        return Err(invalid());
    }
    Ok(())
}
