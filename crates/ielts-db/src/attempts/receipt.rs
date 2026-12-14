//! Completed answers are immutable. Keep only the response fields which
//! cannot be read from them, including original order and submit-time start.
use crate::sqlite::{DbError, DbResult};
use ielts_domain::dto::AttemptRecord;
use rusqlite::Connection;
use serde_json::{json, Value};

pub(crate) fn encode(attempt: &AttemptRecord, mut evidence: Value) -> String {
    evidence["receiptV1"] = json!({
        "startedAt": attempt.started_at,
        "order": attempt.answers.iter().map(|a| &a.question_id).collect::<Vec<_>>(),
    });
    evidence.to_string()
}

pub(crate) fn decode<T: serde::de::DeserializeOwned>(
    conn: &Connection,
    id: &str,
    raw: &str,
) -> DbResult<T> {
    let invalid = || DbError::Validation("invalid practice receipt".into());
    let mut value: Value = serde_json::from_str(raw).map_err(|_| invalid())?;
    if let Some(reference) = value.get("receiptV1") {
        let mut attempt = crate::history::load_attempt(conn, id)?;
        if attempt.status != ielts_domain::AttemptStatus::Completed {
            return Err(invalid());
        }
        attempt.started_at = reference["startedAt"].as_str().ok_or_else(invalid)?.into();
        attempt.annotations.clear();
        let mut answers: std::collections::HashMap<_, _> = attempt
            .answers
            .into_iter()
            .map(|a| (a.question_id.clone(), a))
            .collect();
        attempt.answers = reference["order"]
            .as_array()
            .ok_or_else(invalid)?
            .iter()
            .map(|key| {
                answers
                    .remove(key.as_str().ok_or_else(invalid)?)
                    .ok_or_else(invalid)
            })
            .collect::<DbResult<_>>()?;
        if !answers.is_empty() {
            return Err(invalid());
        }
        value["attempt"] = json!(attempt);
        value["idempotentReplay"] = Value::Bool(false);
    }
    serde_json::from_value(value).map_err(|e| DbError::Message(format!("practice receipt: {e}")))
}
