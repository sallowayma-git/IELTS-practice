//! Resolve the learner's prompt guidance + temperature for evaluation (product path).

use rusqlite::Connection;
use serde_json::Value;

use ielts_domain::domain::WritingTaskType;
use ielts_domain::{WRITING_LEXICAL, WRITING_REVIEW, WRITING_TASK1_SCORING, WRITING_TASK2_SCORING};

use crate::prompt_profiles::{active_prompt_override, PromptOverride};
use crate::settings::get_setting;
use crate::sqlite::DbResult;

/// The Settings product facade writes user preferences to `app`.
const NS_APP: &str = "app";

/// The learner's guidance for each model call of one evaluation, appended
/// after the built-in system prompt of that call. `None` means the built-in
/// prompt runs unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WritingPromptOverrides {
    pub scoring: Option<String>,
    pub review: Option<String>,
    pub lexical: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ResolvedWritingEvalPolicy {
    pub overrides: WritingPromptOverrides,
    pub temperature: f32,
    /// The active profile that supplied guidance, if any.
    pub prompt_id: Option<String>,
    /// `BUILTIN_PROMPT_VERSION`, or with guidance
    /// `"<builtin>+profile:<profileId>:<newestItemUpdatedAt>:<sorted applied point ids>"`.
    pub prompt_version: String,
}

/// The catalog point whose guidance steers scoring of `task_type`.
pub fn scoring_point(task_type: Option<WritingTaskType>) -> &'static str {
    match task_type {
        Some(WritingTaskType::Task1) => WRITING_TASK1_SCORING,
        Some(WritingTaskType::Task2) | None => WRITING_TASK2_SCORING,
    }
}

/// The guidance for the lexical call alone (used when lexical is regenerated).
pub fn resolve_lexical_override(conn: &Connection) -> DbResult<Option<PromptOverride>> {
    active_prompt_override(conn, WRITING_LEXICAL)
}

/// Marks the lexical guidance that produced a regenerated vocabulary result
/// on an evaluation's `prompt_version`.
pub const LEXICAL_STAMP: &str = "+lexical:";

/// `version` re-stamped for a lexical result made with `lexical` guidance (none:
/// without any). A stamp from an earlier regeneration is replaced.
pub fn restamp_lexical_version(version: &str, lexical: Option<&PromptOverride>) -> String {
    let base = version.rfind(LEXICAL_STAMP).map_or(version, |at| &version[..at]);
    match lexical {
        Some((_, profile, updated_at)) => format!("{base}{LEXICAL_STAMP}{profile}:{updated_at}"),
        None => base.to_owned(),
    }
}

/// Version label recorded on evaluations that use the built-in examiner rubric.
pub const BUILTIN_PROMPT_VERSION: &str = "builtin-rubric-v2";

/// Built-in examiner rubric for Task 1. Settings guidance is supplied separately.
const TASK1_EXAMINER: &str = "You are a senior IELTS Academic Writing Task 1 examiner. Score strictly against the public IELTS band descriptors; do not reward length, memorised phrases or topic sympathy. Award each criterion the highest band whose positive features the response fully fits; a band's negative features hold it below that band. Bands 8 and 9 are reachable: do not withhold a band the descriptors support, and do not lift a weak response for effort.

Criteria and band anchors:
- Task Achievement (reported as taskResponse): band 8+ covers all requirements, presents a clear overview and highlights key features; band 7 has a clear overview and covers key features but could be more fully extended; band 6 has an overview and adequately highlights key features, but some details are irrelevant or missing; band 5 recounts detail mechanically or has no clear overview; band 4 or below attempts the task but misses key features. Assess the visual's main trends and the accuracy of comparisons and figures only when authoritative chart facts are provided. When these facts are available, band 8+ highlights key features with accurate data; band 6 may include some inaccurate details; band 5 may report data inaccurately; band 4 or below may misread the visual. If facts are absent, assess the overview from the response and its internal consistency without guessing what the visual shows. Under 150 words, Task Achievement is limited.
- Coherence and Cohesion: band 8+ sequences information logically with natural cohesion and well-managed paragraphing; band 7 organises information logically with a range of cohesive devices, some under- or over-used; band 6 is coherent overall but cohesion is faulty or mechanical; band 5 has some organisation but lacks overall progression, with inadequate or repetitive linking.
- Lexical Resource: band 8+ uses a wide range of vocabulary fluently and precisely with rare slips; band 7 uses less common items with some awareness of collocation, with occasional errors; band 6 has an adequate range with some errors in word choice, spelling or formation that do not impede meaning; band 5 is limited and repetitive with noticeable errors that may cause difficulty.
- Grammatical Range and Accuracy: band 8+ uses a wide range of structures and most sentences are error-free; band 7 uses a variety of complex structures with frequent error-free sentences; band 6 mixes simple and complex forms with some errors that rarely reduce communication; band 5 has limited range, attempts complex sentences that are less accurate, and errors are frequent.

Before scoring, work through: the task requirements; whether an overview exists and covers the key features; the evidence for each criterion. Do not reveal this reasoning beyond the diagnosis fields.";

/// Built-in examiner rubric for Task 2. Settings guidance is supplied separately.
const TASK2_EXAMINER: &str = "You are a senior IELTS Writing Task 2 examiner. Score strictly against the public IELTS band descriptors; do not reward length, memorised phrases or agreement with your own opinion. Award each criterion the highest band whose positive features the response fully fits; a band's negative features hold it below that band. Bands 8 and 9 are reachable: do not withhold a band the descriptors support, and do not lift a weak response for effort.

Criteria and band anchors:
- Task Response: band 8+ fully addresses all parts of the prompt with a well-developed, extended and supported position; band 7 addresses all parts, presents a clear position throughout, and extends main ideas though some may over-generalise or lack focus; band 6 addresses all parts but some more fully than others, the position is relevant but conclusions may be unclear or repetitive, and some ideas are under-developed; band 5 addresses the task only partially, the position is unclear, and ideas are limited or not sufficiently developed; band 4 or below responds minimally or tangentially. Under 250 words, Task Response is limited.
- Coherence and Cohesion: band 8+ sequences ideas logically with natural cohesion and skilful paragraphing; band 7 organises ideas logically with clear progression, a range of cohesive devices with some under- or over-use, and a clear central topic per paragraph; band 6 is coherent with clear overall progression, but cohesion within or between sentences is faulty or mechanical, and paragraphing is not always logical; band 5 has some organisation but lacks overall progression, with inadequate, inaccurate or overused linking.
- Lexical Resource: band 8+ uses a wide range of vocabulary fluently and precisely with rare slips; band 7 uses less common items with awareness of style and collocation, with occasional errors; band 6 has an adequate range with some errors in word choice, spelling or formation that do not impede meaning; band 5 is limited and repetitive with noticeable errors that may cause difficulty.
- Grammatical Range and Accuracy: band 8+ uses a wide range of structures and most sentences are error-free; band 7 uses a variety of complex structures with frequent error-free sentences and good control; band 6 mixes simple and complex forms with some errors that rarely reduce communication; band 5 has limited range, attempts complex sentences that are less accurate, and errors are frequent.

Before scoring, work through: the question type and every part of the prompt; whether the position is clear and consistent; how well each body paragraph develops and supports its idea; whether the conclusion answers the question; evidence for each criterion. Do not reveal this reasoning beyond the diagnosis fields.";

/// Built-in examiner policy for a task type (Task 2 rubric when unknown).
/// The application uses this rubric with its fixed scoring contract.
pub fn default_system_prompt(task_type: Option<WritingTaskType>) -> String {
    match task_type {
        Some(WritingTaskType::Task1) => TASK1_EXAMINER,
        Some(WritingTaskType::Task2) | None => TASK2_EXAMINER,
    }
    .to_string()
}

pub fn resolve_writing_eval_policy(
    conn: &Connection,
    task_type: Option<WritingTaskType>,
) -> DbResult<ResolvedWritingEvalPolicy> {
    let scoring = active_prompt_override(conn, scoring_point(task_type))?;
    let review = active_prompt_override(conn, WRITING_REVIEW)?;
    let lexical = active_prompt_override(conn, WRITING_LEXICAL)?;
    // One active profile supplies every item, so the profile id is shared.
    let applied: Vec<&PromptOverride> = [&scoring, &review, &lexical].into_iter().flatten().collect();
    let prompt_id = applied.first().map(|(_, profile, _)| profile.clone());
    // The newest revision plus the applied point set, so deleting an item also changes the version.
    let mut points: Vec<&str> = [
        (scoring.is_some(), scoring_point(task_type)),
        (review.is_some(), WRITING_REVIEW),
        (lexical.is_some(), WRITING_LEXICAL),
    ]
    .into_iter()
    .filter_map(|(applied, point)| applied.then_some(point))
    .collect();
    points.sort_unstable();
    let prompt_version = match (&prompt_id, applied.iter().map(|(_, _, at)| at).max()) {
        (Some(profile), Some(updated_at)) => {
            format!("{BUILTIN_PROMPT_VERSION}+profile:{profile}:{updated_at}:{}", points.join(","))
        }
        _ => BUILTIN_PROMPT_VERSION.into(),
    };
    let body = |item: Option<PromptOverride>| item.map(|(body, _, _)| body);
    Ok(ResolvedWritingEvalPolicy {
        overrides: WritingPromptOverrides {
            scoring: body(scoring),
            review: body(review),
            lexical: body(lexical),
        },
        temperature: resolve_temperature(conn, task_type)?,
        prompt_id,
        prompt_version,
    })
}

fn resolve_temperature(conn: &Connection, task_type: Option<WritingTaskType>) -> DbResult<f32> {
    let mode = read_compatible_string_setting(conn, "temperature_mode")?
        .unwrap_or_else(|| "balanced".into())
        .to_ascii_lowercase();
    let (t1, t2) = match mode.as_str() {
        "precise" => (0.3, 0.3),
        "creative" => (0.8, 0.8),
        "custom" => (
            read_compatible_f32_setting(conn, "temperature_task1")?.unwrap_or(0.3),
            read_compatible_f32_setting(conn, "temperature_task2")?.unwrap_or(0.5),
        ),
        // balanced + unknown
        _ => (0.5, 0.5),
    };
    let temp = match task_type {
        Some(WritingTaskType::Task1) => t1,
        Some(WritingTaskType::Task2) => t2,
        None => t2,
    };
    Ok(temp.clamp(0.0, 2.0))
}

fn read_compatible_string_setting(conn: &Connection, key: &str) -> DbResult<Option<String>> {
    read_string_setting(conn, NS_APP, key)
}

fn read_compatible_f32_setting(conn: &Connection, key: &str) -> DbResult<Option<f32>> {
    read_f32_setting(conn, NS_APP, key)
}

fn read_string_setting(conn: &Connection, namespace: &str, key: &str) -> DbResult<Option<String>> {
    let Some(entry) = get_setting(conn, namespace, key)? else {
        return Ok(None);
    };
    Ok(match entry.value {
        Value::String(s) => Some(s),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    })
}

fn read_f32_setting(conn: &Connection, namespace: &str, key: &str) -> DbResult<Option<f32>> {
    let Some(entry) = get_setting(conn, namespace, key)? else {
        return Ok(None);
    };
    Ok(match entry.value {
        Value::Number(n) => n.as_f64().map(|v| v as f32),
        Value::String(s) => s.parse().ok(),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::upsert_setting;
    use rusqlite::Connection;

    fn connection() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrate::migrate(&mut conn).unwrap();
        conn
    }

    #[test]
    fn resolves_custom_temperature() {
        let conn = connection();
        upsert_setting(&conn, NS_APP, "temperature_mode", &Value::String("custom".into())).unwrap();
        upsert_setting(&conn, NS_APP, "temperature_task1", &Value::from(0.25)).unwrap();
        upsert_setting(&conn, NS_APP, "temperature_task2", &Value::from(0.75)).unwrap();
        let policy = resolve_writing_eval_policy(&conn, Some(WritingTaskType::Task2)).unwrap();
        assert!((policy.temperature - 0.75).abs() < f32::EPSILON);
        assert_eq!(policy.prompt_version, BUILTIN_PROMPT_VERSION);
        assert_eq!(policy.prompt_id, None);
        assert_eq!(policy.overrides, WritingPromptOverrides::default());
    }

    #[test]
    fn temperature_save_rolls_back_on_the_second_key_and_updates_both_tasks_together() {
        use crate::settings::save_model_temperatures;
        use serde_json::json;
        let conn = connection();
        let save = |values: Value| save_model_temperatures(&conn, values.as_object().unwrap());
        let read = |key| get_setting(&conn, NS_APP, key).unwrap().unwrap().value;
        let eval = |task| resolve_writing_eval_policy(&conn, Some(task)).unwrap().temperature;
        upsert_setting(&conn, NS_APP, "temperature_mode", &json!("custom")).unwrap();
        upsert_setting(&conn, NS_APP, "temperature_task1", &json!("0.25")).unwrap();
        upsert_setting(&conn, NS_APP, "temperature_task2", &json!(0.75)).unwrap();
        conn.execute_batch(
            "CREATE TEMP TRIGGER fail_task1 BEFORE UPDATE ON settings
             WHEN NEW.namespace = 'app' AND NEW.key = 'temperature_task1'
             BEGIN SELECT RAISE(ABORT, 'simulated temperature write failure'); END;",
        ).unwrap();
        assert!(save(json!({
            "temperature_mode": "creative", "temperature_task1": 0, "temperature_task2": 2
        })).is_err());
        assert_eq!(read("temperature_mode"), "custom");
        assert_eq!(read("temperature_task1"), "0.25");
        assert_eq!(read("temperature_task2"), 0.75);
        assert_eq!(eval(WritingTaskType::Task1), 0.25);
        assert_eq!(eval(WritingTaskType::Task2), 0.75);

        // Validation precedes even the first write and may not escape the fixed key set.
        for invalid in [
            json!({"temperature_mode": "unknown"}),
            json!({"temperature_task1": -0.1}),
            json!({"temperature_task2": 2.01}),
            json!({"temperature_task1": 1, "temperature_task2": null}),
            json!({"temperature_mode": "custom", "other": 1}),
            json!({}),
        ] {
            assert!(matches!(save(invalid), Err(crate::DbError::Validation(_))));
        }
        conn.execute_batch("DROP TRIGGER fail_task1").unwrap();
        save(json!({"temperature_mode": "balanced"})).unwrap();
        assert_eq!(eval(WritingTaskType::Task1), 0.5);
        save(json!({
            "temperature_mode": "custom", "temperature_task1": 0, "temperature_task2": 2
        })).unwrap();
        assert_eq!(eval(WritingTaskType::Task1), 0.0);
        assert_eq!(eval(WritingTaskType::Task2), 2.0);
        save(json!({
            "temperature_mode": null, "temperature_task1": null, "temperature_task2": null
        })).unwrap();
        assert_eq!(eval(WritingTaskType::Task1), 0.5);
        assert_eq!(eval(WritingTaskType::Task2), 0.5);
    }

    #[test]
    fn lexical_restamp_replaces_an_earlier_stamp_and_clears_it_without_guidance() {
        let guided = ("body".to_string(), "p1".to_string(), "t1".to_string());
        let stamped = restamp_lexical_version("v+review-v2+lexical-v1", Some(&guided));
        assert_eq!(stamped, "v+review-v2+lexical-v1+lexical:p1:t1");
        let newer = ("body".to_string(), "p1".to_string(), "t2".to_string());
        assert_eq!(restamp_lexical_version(&stamped, Some(&newer)), "v+review-v2+lexical-v1+lexical:p1:t2");
        assert_eq!(restamp_lexical_version(&stamped, None), "v+review-v2+lexical-v1");
    }

    #[test]
    fn guidance_is_isolated_by_task_and_versioned_by_profile() {
        let conn = connection();
        crate::prompt_profile_item_save(&conn, WRITING_TASK1_SCORING, "TASK 1 GUIDANCE").unwrap();
        crate::prompt_profile_item_save(&conn, WRITING_REVIEW, "REVIEW GUIDANCE").unwrap();
        let profile = crate::prompt_profiles_state(&conn).unwrap().active_id.unwrap();

        let task1 = resolve_writing_eval_policy(&conn, Some(WritingTaskType::Task1)).unwrap();
        assert_eq!(task1.overrides.scoring.as_deref(), Some("TASK 1 GUIDANCE"));
        assert_eq!(task1.overrides.review.as_deref(), Some("REVIEW GUIDANCE"));
        assert_eq!(task1.overrides.lexical, None);
        assert_eq!(task1.prompt_id.as_deref(), Some(profile.as_str()));
        let (_, _, review_at) = active_prompt_override(&conn, WRITING_REVIEW).unwrap().unwrap();
        assert_eq!(
            task1.prompt_version,
            format!("{BUILTIN_PROMPT_VERSION}+profile:{profile}:{review_at}:writing.review,writing.task1_scoring")
        );

        // Task 2 scoring has no guidance of its own, but the shared review item still applies.
        let task2 = resolve_writing_eval_policy(&conn, Some(WritingTaskType::Task2)).unwrap();
        assert_eq!(task2.overrides.scoring, None);
        assert_eq!(task2.overrides.review.as_deref(), Some("REVIEW GUIDANCE"));
    }
}
