//! PASSAGE v1 records, personal backups and recovery wrappers. Never read
//! executable archive content or resolve anything outside the supplied JSON.
use super::*;
const STUDENT: &str = "zyz-reading-student-records.v1";
const SNAPSHOT: &str = "zyz-reading-private-attempt-snapshot.v1";

fn manual<'a>(backup: &'a Value, key: &str, kind: &str) -> DbResult<&'a [Value]> {
    let Some(v) = backup.get(key) else {
        return Ok(&[]);
    };
    if v["schemaVersion"] != kind || !v["entries"].is_array() {
        return Err(invalid("PASSAGE 手动记录无效"));
    }
    Ok(list(&v["entries"]))
}

fn marks(items: &mut BTreeMap<String, Value>, backup: &Value) -> DbResult<()> {
    let scores = manual(backup, "manualScores", "zyz-reading-manual-scores.v1")?;
    let scores: BTreeMap<_, _> = scores
        .iter()
        .filter_map(|v| Some((text(&v["passageId"])?, v)))
        .collect();
    let mut latest = BTreeMap::new();
    for mark in manual(backup, "manualPractice", "zyz-reading-manual-practice.v1")? {
        let (Some(id), Some(at)) = (text(&mark["passageId"]), timestamp(&mark["updatedAt"])) else {
            continue;
        };
        if latest.get(id).is_none_or(|(time, _)| *time < at) {
            latest.insert(id, (at, mark));
        }
    }
    for (id, (at, mark)) in latest {
        if mark["active"] != true {
            continue;
        }
        let score = scores
            .get(id)
            .copied()
            .filter(|s| s["markUpdatedAt"] == mark["updatedAt"])
            .unwrap_or(&Value::Null);
        let date = timestamp(&score["updatedAt"]).unwrap_or(at);
        items.insert(
            format!("passage-backup:manual:{id}"),
            json!({"type":"reading","examId":id,"title":id,
            "status":"completed","completedAt":iso(date),"passageImport":{"manual":true},
            "browseScore":score_fields(score)}),
        );
    }
    Ok(())
}

fn score_fields(score: &Value) -> Value {
    json!({"earned":number(&score["earnedMarks"]).or_else(||number(&score["correct"])),
        "possible":number(&score["availableMarks"]).or_else(||number(&score["total"])).filter(|n|n.fract()==0.).map(|n|n as u64)})
}

fn slots<'a>(
    archive: &'a Value,
    id: &str,
    payload: &Value,
) -> BTreeMap<(String, String), Option<String>> {
    let mut out = BTreeMap::new();
    let link = &archive["attempts"][id];
    if archive["schemaVersion"] != "passage-history-archive.v1"
        || !link.is_object()
        || link["snapshotHash"] != payload["snapshotHash"]
        || link["packageContentVersion"] != payload["packageContentVersion"]
    {
        return out;
    }
    let resolve = |ref_id: &Value| {
        let Some(key) =
            text(ref_id).filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        else {
            return &Value::Null;
        };
        let item = &archive["objects"][key];
        if item["type"] == "json" {
            &item["value"]
        } else {
            &Value::Null
        }
    };
    let read = |v: &'a Value| {
        if v.get("$historyRef").is_some() {
            resolve(&v["$historyRef"])
        } else {
            v
        }
    };
    let package = read(&resolve(&link["root"])["package"]);
    let manifest = read(&package["manifest"]);
    let checkpoint = read(&read(&manifest["extensions"])["homeworkSnapshot"]);
    if manifest["contentVersion"] != payload["packageContentVersion"]
        || checkpoint["snapshotHash"] != payload["snapshotHash"]
    {
        return out;
    }
    for slot in list(&read(&package["candidate"])["responseSlots"])
        .iter()
        .take(1000)
        .map(read)
    {
        let (Some(key), Some(n)) = (text(&slot["taskId"]), slot["displayNumber"].as_u64()) else {
            continue;
        };
        out.entry((key.into(), n.to_string()))
            .and_modify(|e| *e = None)
            .or_insert_with(|| text(&slot["responseSlotId"]).map(String::from));
    }
    out
}

fn submitted(row: &Value, id: &str, snapshot: &Value, archive: &Value) -> Option<Value> {
    let at = timestamp(&row["submittedAt"]).or_else(|| timestamp(&row["createdAt"]))?;
    let payload = &snapshot["payload"];
    let runtime = &payload["runtimeState"];
    let paired = snapshot["schemaVersion"] == SNAPSHOT
        && runtime["submitted"] == true
        && runtime["submissionId"] == id
        && text(&row["snapshotHash"]).is_some()
        && payload["snapshotHash"] == row["snapshotHash"]
        && (row["mode"].is_null() || payload["mode"] == row["mode"]);
    let runtime = if paired { runtime } else { &Value::Null };
    let overlay = &payload["annotationOverlay"];
    let ann = if paired
        && overlay["schemaVersion"] == "zyz-reading-attempt-annotation-overlay.v1"
        && overlay["submissionId"] == id
        && overlay["snapshotHash"] == payload["snapshotHash"]
        && overlay["packageContentVersion"] == payload["packageContentVersion"]
    {
        overlay
    } else {
        runtime
    };
    let slots = slots(archive, id, payload);
    let refs = list(&row["contentRefs"]);
    let parts = list(&row["passageResults"]);
    let outcomes = list(&row["questionOutcomes"]);
    let mut ids = Vec::new();
    for pid in list(&row["passageIds"])
        .iter()
        .chain(
            refs.iter()
                .chain(parts)
                .chain(outcomes)
                .map(|v| &v["passageId"]),
        )
        .filter_map(text)
    {
        if !ids.contains(&pid) {
            ids.push(pid);
        }
        if ids.len() == 3 {
            break;
        }
    }
    if ids.is_empty() {
        ids.push("");
    }
    let suite = ids.len() > 1 || row["mode"] == "mock";
    let base = format!("passage-backup:submitted:{id}");
    let mut entries = Vec::new();
    let mut assigned = BTreeSet::new();
    for (idx, pid) in ids.iter().enumerate() {
        let part = parts
            .iter()
            .find(|p| p["passageId"] == *pid)
            .unwrap_or(&Value::Null);
        let reference = refs
            .iter()
            .find(|p| p["passageId"] == *pid)
            .unwrap_or(&Value::Null);
        let n = part["part"].as_u64().unwrap_or(idx as u64 + 1);
        let mut questions = Vec::new();
        for q in outcomes.iter().filter(|q| {
            q["passageId"] == *pid || (q["passageId"].is_null() && (!suite || q["part"] == n))
        }) {
            let Some(num) = identity(q, &["questionNumber"]) else {
                continue;
            };
            let key = (
                text(&q["taskId"]).unwrap_or_default().to_owned(),
                num.clone(),
            );
            let slot = slots.get(&key).and_then(Option::as_deref).unwrap_or("");
            if !slot.is_empty() {
                assigned.insert(slot);
            }
            questions.push(
                json!({"number":num,"status":q["status"],"answer":runtime["answers"][slot],
                "marked":ann["questionFlags"][slot]==true || ann["reviewQuestionFlags"][slot]==true,
                "questionType":first_text([&q["taskLabel"],&q["questionType"]])}),
            );
        }
        let title = first_text([&reference["titleEn"], &reference["titleZh"]])
            .unwrap_or_else(|| pid.to_string());
        let notes: Vec<_> = list(&ann["notes"])
            .iter()
            .filter(|v| v["part"] == n)
            .collect();
        let duration = if suite {
            &part["elapsedSeconds"]
        } else {
            &row["elapsedSeconds"]
        };
        entries.push(json!({"id":if suite {format!("{base}:{}",idx+1)}else{base.clone()},
            "type":"reading","status":"completed","examId":pid,"title":title,"completedAt":iso(at),
            "duration":duration,"browseScore":score_fields(if suite {part}else{&row["score"]}),
            "passageImport":{"questions":questions},"notes":notes,"highlights":ann["highlights"][n.to_string()]}));
    }
    let mut record = if suite {
        json!({"type":"reading-suite","status":"completed","suiteEntries":entries})
    } else {
        entries.pop()?
    };
    let unpaired: Vec<_> = runtime["answers"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, answer)| !assigned.contains(key.as_str()) && text(answer).is_some())
        .take(1000)
        .map(|(key, answer)| json!({"responseId":key,"answer":answer}))
        .collect();
    if !unpaired.is_empty() {
        let target = if suite {
            &mut record["suiteEntries"][0]
        } else {
            &mut record
        };
        target["passageImport"]["unpairedAnswers"] = json!(unpaired);
    }
    Some(record)
}

pub(super) fn convert(root: &Value) -> DbResult<Records> {
    let container = root["schemaVersion"] == "passage-self-contained-backup.v1";
    let learning = if container { &root["learning"] } else { root };
    let backup = if learning["schemaVersion"] == "passage-recovery-transfer.v1" {
        &learning["backup"]
    } else {
        learning
    };
    let personal = backup["schemaVersion"] == "zyz-reading-personal-backup.v1"
        && backup["recordSchemaVersion"] == STUDENT
        && backup["attemptSnapshotSchemaVersion"] == SNAPSHOT
        && backup["attemptSnapshots"].is_array();
    if !backup["records"].is_array() || (!personal && root["schemaVersion"] != STUDENT) {
        return Err(invalid("PASSAGE 备份格式或版本不受支持"));
    }
    let fences = &backup["repairFences"];
    if backup.get("repairFences").is_some()
        && (fences["schemaVersion"] != "passage-repair-fences.v1"
            || !fences["attemptSessionIds"].is_array()
            || (fences.get("recordIds").is_some() && !fences["recordIds"].is_array()))
    {
        return Err(invalid("PASSAGE 删除保护信息无效"));
    }
    let blocked: BTreeSet<_> = list(&fences["attemptSessionIds"])
        .iter()
        .filter_map(text)
        .collect();
    let removed: BTreeSet<_> = list(&fences["recordIds"]).iter().filter_map(text).collect();
    let snapshots: BTreeMap<_, _> = list(&backup["attemptSnapshots"])
        .iter()
        .filter(|_| personal)
        .filter_map(|v| Some((text(&v["snapshotId"])?, v)))
        .collect();
    let mut items = BTreeMap::new();
    let rows = list(&backup["records"]);
    for row in rows {
        let Some(id) = text(&row["recordId"]) else {
            continue;
        };
        let key = format!("passage-backup:submitted:{id}");
        if row["type"] != "submitted"
            || id.trim() != id
            || items.contains_key(&key)
            || removed.contains(id)
            || [&row["sessionId"], &row["attemptId"]]
                .into_iter()
                .filter_map(text)
                .any(|v| blocked.contains(v))
        {
            continue;
        }
        let snapshot = snapshots.get(id).copied().unwrap_or(&Value::Null);
        if let Some(value) = submitted(row, id, snapshot, &root["historyArchive"]) {
            items.insert(key, value);
        }
    }
    let skipped = rows.len() - items.len();
    marks(&mut items, backup)?;
    Ok(Records {
        format: "PASSAGE",
        items,
        skipped,
    })
}
