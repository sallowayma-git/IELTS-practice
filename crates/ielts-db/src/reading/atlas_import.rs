//! Atlas appData.js import boundary. Only project practice data. Settings,
//! browser storage and library configuration must never become EVO settings.
use super::*;

pub(super) struct Records {
    pub format: &'static str,
    pub items: BTreeMap<String, Value>,
    pub skipped: usize,
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| text(v)?.trim().parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.)
}

fn identity(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        text(&v[key])
            .map(str::to_owned)
            .or_else(|| v[key].as_i64().map(|n| n.to_string()))
    })
}

fn merge_answers(answers: &mut Map<String, Value>, value: &Value) {
    if let Some(map) = value.as_object() {
        answers.extend(map.clone());
    }
    for (index, item) in list(value).iter().enumerate() {
        let id = identity(item, &["questionId", "questionNumber", "id", "number"])
            .unwrap_or_else(|| (index + 1).to_string());
        if let Some(answer) = ["answer", "value", "userAnswer", "selectedAnswer"]
            .iter()
            .map(|k| &item[*k])
            .find(|v| !v.is_null())
        {
            answers.insert(id, answer.clone());
        }
    }
}

fn normalize(row: &Value) -> Value {
    let raw = &row["rawData"];
    let real = &row["realData"];
    let layers = [&raw["realData"], raw, real, row];
    let mut out = json!({});
    let mut answers = Map::new();
    for source in layers {
        for key in ["answerMap", "answerList", "answers"] {
            merge_answers(&mut answers, &source[key]);
        }
        for key in [
            "id",
            "recordId",
            "examId",
            "sessionId",
            "suiteEntrySessionId",
            "submissionId",
            "title",
            "examTitle",
            "metadata",
            "mode",
            "type",
            "examType",
            "dataSource",
            "source",
            "status",
            "graded",
            "gradable",
            "completedAt",
            "startTime",
            "startedAt",
            "endTime",
            "date",
            "timestamp",
            "correctAnswerMap",
            "answerComparison",
            "questionOrder",
            "markedQuestions",
            "notes",
            "noteText",
            "highlights",
            "suiteMode",
            "suiteEntrySummaries",
            "passageImport",
            "readingTiming",
        ] {
            if !source[key].is_null() {
                out[key] = source[key].clone();
            }
        }
    }
    out["answers"] = Value::Object(answers);
    if row["correctAnswers"].is_object() && out["correctAnswerMap"].is_null() {
        out["correctAnswerMap"] = row["correctAnswers"].clone();
    }
    let meta = out["metadata"].clone();
    out["type"] = json!(first_text([&out["type"], &out["examType"], &meta["type"]]));
    out["examId"] = json!(first_text([&out["examId"], &meta["examId"]]));
    out["title"] = json!(first_text([
        &out["title"],
        &out["examTitle"],
        &meta["examTitle"],
        &meta["title"]
    ]));
    if out["startTime"].is_null() {
        out["startTime"] = out["startedAt"].clone();
    }
    let score = &row["scoreInfo"];
    let old = &real["scoreInfo"];
    let duration = [row, score, old, real, raw].iter().find_map(|src| {
        [
            "duration",
            "durationSeconds",
            "duration_seconds",
            "elapsedSeconds",
            "elapsed_seconds",
            "timeSpent",
            "time_spent",
        ]
        .iter()
        .find_map(|k| number(&src[*k]))
    });
    if let Some(n) = duration {
        out["duration"] = json!(n);
    }
    let earned = [
        &row["correctAnswers"],
        &row["correctAnswersCount"],
        &score["correctAnswers"],
        &score["correct"],
        &old["correctAnswers"],
        &old["correct"],
    ]
    .into_iter()
    .find_map(number);
    let possible = [
        &row["totalQuestions"],
        &row["questionCount"],
        &score["totalQuestions"],
        &score["total"],
        &old["totalQuestions"],
        &old["total"],
    ]
    .into_iter()
    .find_map(number);
    if row["browseScore"].is_object() {
        out["browseScore"] = row["browseScore"].clone();
    } else if earned.is_some() || possible.is_some() {
        out["browseScore"] =
            json!({"earned":earned,"possible":possible.filter(|n| n.fract()==0.).map(|n|n as u64)});
    }
    match first_text([&out["status"], &meta["status"]]).as_deref() {
        Some("submitted") | None => out["status"] = json!("completed"),
        Some(status) => out["status"] = json!(status),
    }
    out
}

fn join(row: &Value, annotations: &Value) -> Value {
    let mut data = normalize(row);
    for key in ["markedQuestions", "notes", "noteText", "highlights"] {
        if !annotations[key].is_null() {
            data[key] = annotations[key].clone();
        }
    }
    data
}

fn insert(items: &mut BTreeMap<String, Value>, id: String, row: &Value, annotations: &Value) {
    let mut data = join(row, annotations);
    if let Some(entries) = row["suiteEntries"].as_array() {
        data["suiteEntries"] = Value::Array(
            entries
                .iter()
                .map(|entry| {
                    let key =
                        first_text([&entry["examId"], &entry["metadata"]["examId"], &entry["id"]])
                            .unwrap_or_default();
                    join(entry, &annotations["suiteEntries"][&key])
                })
                .collect(),
        );
    }
    items.insert(id, data);
}

fn v2(snapshot: &Value) -> DbResult<Records> {
    validate_snapshot(snapshot)?;
    let [summaries, details, annotations] = STORES.map(|store| record_layer(snapshot, store));
    let (summaries, details, annotations) = (summaries?, details?, annotations?);
    if summaries.keys().ne(details.keys()) || summaries.keys().ne(annotations.keys()) {
        return Err(invalid("Atlas 练习记录的三层编号必须完全对应"));
    }
    let mut items = BTreeMap::new();
    for (id, summary) in summaries {
        let mut row = object(details[id])?.clone();
        row.extend(object(summary)?.clone());
        insert(&mut items, id.into(), &Value::Object(row), annotations[id]);
    }
    Ok(Records {
        format: "Atlas V2",
        items,
        skipped: 0,
    })
}

fn legacy(root: &Value) -> DbResult<Records> {
    let data = &root["data"];
    let first = |choices: &[&Value]| {
        choices
            .iter()
            .position(|v| list(v).iter().any(Value::is_object))
    };
    let top = [
        &root["practice_records"],
        &root["practiceRecords"],
        &root["records"],
    ];
    let nested = [
        &data["practice_records"],
        &data["practiceRecords"],
        &data["practice_records"]["data"],
        &data["practiceRecords"]["data"],
    ];
    let sources = [
        Some(root),
        first(&top).map(|i| top[i]),
        first(&nested).map(|i| nested[i]),
        Some(&data["exam_system_practice_records"]["data"]),
        Some(&root["exam_system_practice_records"]["data"]),
    ];
    let mut items = BTreeMap::new();
    let mut skipped = 0;
    for row in sources.into_iter().flatten().flat_map(list) {
        if !row.is_object() {
            skipped += 1;
            continue;
        }
        let id = identity(row, &["id", "recordId", "sessionId"])
            .unwrap_or_else(|| format!("legacy-{}", hex::encode(Sha256::digest(row.to_string()))));
        if items.contains_key(&id) {
            skipped += 1;
            continue;
        }
        insert(&mut items, id, row, &Value::Null);
    }
    if items.is_empty() {
        return Err(invalid("未识别到 Atlas 练习记录或 EVO 备份"));
    }
    Ok(Records {
        format: "Atlas V1",
        items,
        skipped,
    })
}

pub(super) fn parse(payload: &str) -> DbResult<Records> {
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(invalid("Atlas 文件超过 64 MiB，请分批导出练习记录"));
    }
    let root: Value = serde_json::from_str(payload.trim_start_matches('\u{feff}'))
        .map_err(|_| invalid("无法读取练习记录 JSON"))?;
    if root.get("manifest").is_some() {
        return Err(invalid("请从设置中恢复 EVO 备份"));
    }
    if root.get("format").is_some() || root.get("entities").is_some() {
        return v2(&root);
    }
    if root["data"]["format"] == "ielts-atlas-data-v2" {
        if root.get("checksum").is_some() && root["checksum"] != root["data"]["checksum"] {
            return Err(invalid("Atlas 备份外层校验和不匹配"));
        }
        return v2(&root["data"]);
    }
    if text(&root["schemaVersion"])
        .is_some_and(|s| s.starts_with("passage-") || s.starts_with("zyz-reading-"))
    {
        return passage::convert(&root);
    }
    legacy(&root)
}

#[path = "passage_import.rs"]
mod passage;

/// Preserve original answers and marks without binding an unverifiable test
/// to a local paper or grading it against a newer answer key.
pub(super) fn historical(
    origin: &Origin,
    summary: &Value,
    detail: &Value,
) -> Result<AttemptRecord, ZyzImportStatus> {
    use ZyzImportStatus::UnsupportedRecord;
    let mut answers = question_map(&detail["answers"]).ok_or(UnsupportedRecord)?;
    let mut comparisons = question_map(&detail["answerComparison"]).ok_or(UnsupportedRecord)?;
    for q in list(&detail["passageImport"]["questions"]) {
        let Some(n) = identity(q, &["number"]) else {
            continue;
        };
        let id = normalize_question_id(&n);
        let correct = match q["status"].as_str() {
            Some("correct") => Some(true),
            Some("incorrect" | "unanswered") => Some(false),
            _ => None,
        };
        comparisons.insert(id,json!({"userAnswer":q["answer"],"isCorrect":correct,"marked":q["marked"],"questionType":q["questionType"]}));
    }
    for (id, row) in &comparisons {
        answers
            .entry(id.clone())
            .or_insert_with(|| row["userAnswer"].clone());
    }
    let mut rows = Vec::new();
    for (id, answer) in answers {
        let row = comparisons.get(&id).unwrap_or(&Value::Null);
        let graded = summary["graded"] != false
            && summary["gradable"] != false
            && row
                .get("userAnswer")
                .is_none_or(|v| same_recorded_answer(&answer, v));
        rows.push(AttemptAnswer {
            question_id: id,
            answer,
            is_correct: if graded {
                row["isCorrect"].as_bool()
            } else {
                None
            },
            weight: 1.,
            question_kind: text(&row["questionType"]).map(String::from),
            change_count: 0,
            visit_count: 0,
            elapsed_ms: 0,
            marked: row["marked"] == true,
            answered_at: None,
        });
    }
    let mut attempt = build_attempt(&origin.record_id, summary, None, rows)?;
    if attempt.answers.is_empty()
        && attempt.score_value.is_none()
        && !detail["passageImport"].is_object()
    {
        return Err(UnsupportedRecord);
    }
    let mut extra = Vec::new();
    for value in list(&detail["passageImport"]["unpairedAnswers"]) {
        if let (Some(id), Some(answer)) = (text(&value["responseId"]), text(&value["answer"])) {
            extra.push(format!("{id} · {answer}"));
        }
    }
    if !extra.is_empty() {
        attempt.content_text = Some(extra.join("\n"));
    }
    Ok(attempt)
}

pub(super) fn add_annotations(attempt: &mut AttemptRecord, detail: &Value) {
    let marked = &detail["markedQuestions"];
    for row in &mut attempt.answers {
        row.marked |= list(marked).iter().any(|v| {
            normalize_question_id(
                &v.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string()),
            ) == row.question_id
        }) || marked[&row.question_id] == true;
    }
    let mut lines = Vec::new();
    if let Some(msg) = text(&detail["noteText"]) {
        lines.push(msg.to_owned());
    }
    for note in list(&detail["notes"])
        .iter()
        .chain(list(&detail["highlights"]))
    {
        let quote = first_text([&note["quote"], &note["text"]]);
        let body = first_text([note, &note["body"], &note["noteText"]]);
        if let (Some(asset), Some(quote)) = (&attempt.asset_id, &quote) {
            attempt.annotations.push(AttemptAnnotationDto {
                id: format!("{}:atlas:{}", attempt.id, attempt.annotations.len()),
                attempt_id: Some(attempt.id.clone()),
                asset_id: asset.clone(),
                scope: if note["scope"] == "groups" {
                    "questions"
                } else {
                    "passage"
                }
                .into(),
                question_id: None,
                kind: "highlight".into(),
                anchor: json!({"text":quote,"occurrence":note["occurrence"].as_u64().unwrap_or(0)}),
                note_text: body,
            });
        } else {
            lines.extend(quote);
            lines.extend(body);
        }
    }
    if !lines.is_empty() {
        if let Some(s) = attempt.content_text.take() {
            lines.push(s);
        }
        attempt.content_text = Some(lines.join("\n"));
    }
}
