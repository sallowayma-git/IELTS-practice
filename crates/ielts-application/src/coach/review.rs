//! Whole-attempt review: the host computes facts (what was answered, how long it
//! took, how often it was edited) and the model turns them into cause guesses.
//! The host never writes a hypothesis. The facts are private reasoning inputs for
//! the model; the learner-facing reply must never expose them (see `CONTRACT`).
use serde_json::{json, Value};

/// The rule every review shares: signals are private reasoning inputs, never
/// learner-facing facts. One definition, so the single-attempt and suite
/// contracts cannot drift apart.
macro_rules! signal_privacy {
    () => {
        "The signals (seconds, visits, changes, marked, flags, behaviorRecorded, and every count or matrix the host supplies) are private inputs for your own reasoning. Never quote a number of seconds, visits, edits or counts, never name a field or flag, never write \"记录显示\" or \"the record shows\", and never say what the data can or cannot prove. Only when a signal genuinely supports a guess, turn it into one plain tutor phrase without numbers (e.g. 这题你几乎没停留就作答了 / 这题你来回看了好几次); otherwise leave behaviour out entirely. If behaviorRecorded is false, diagnose from answers and passage only. `changes` counts edits, not their direction. "
    };
}
pub(super) use signal_privacy;

/// Appended to the review request controls (the volatile final turn), never to
/// the system prompt, so the cacheable prefix stays byte-stable.
pub(super) const CONTRACT: &str = concat!(
    "Whole-attempt review. Reply with the JSON object at once: the first character must be `{`, with no planning or analysis text before or after it. The \"answer\" value is plain text in the learner's language, at most 450 Chinese characters or 220 English words, no tables. \
Speak like a human tutor: diagnose, locate, explain the meaning, give a takeaway. Never recite data. ",
    signal_privacy!(),
    "(1) One line on what kind of attempt it was (pace, blanks); you may mention the score in half a sentence, but do not lead with it. \
(2) Make 1-3 cause guesses, strongest first; use the signals silently to decide which guess is strongest, and never guess from the score alone. Output no confidence label of any kind (no 高/中/低, no 信心, no \"confidence\"); hedge through wording such as 我猜/可能/maybe. Each guess names its question labels, starts with 我猜/My guess, and its evidence is the learner's answer against the official answer plus a short passage quote for focus questions. \
(3) Add one 10-second yes/no self-check the learner can answer from memory, for the top guess only. \
(4) End with ONE concrete training action for the top guess and invite the learner to say if the guess was wrong. \
Each focus question's best passage chunk is already in source.initialEvidence: write from it and call no tool unless a focus question has no usable chunk. If there is still no passage text for a focus question, never mention missing material or the limits of what is available; just tell the learner briefly where in the passage to look and what to check, as a tutor would. \
Blank answers are not a weakness: mention their count once. No teachingNotes."
);

/// Seconds a question must take to count as slow / rushed, relative to the
/// learner's own median on this attempt, never an absolute pace.
const SLOW_FLOOR_SECONDS: u64 = 20;
const MAX_ROWS: usize = 20;
const MAX_FOCUS: usize = 3;
const ANSWER_CLIP: usize = 80;

pub(super) struct Review {
    pub focus: Vec<String>,
    pub signals: Value,
}

struct Row {
    id: String,
    label: Value,
    kind: String,
    answer: Value,
    correct: Value,
    seconds: u64,
    changes: u64,
    visits: u64,
    marked: bool,
    flags: Vec<&'static str>,
}

fn clip(value: &Value) -> Value {
    match value {
        Value::String(text) if text.chars().count() > ANSWER_CLIP => {
            Value::String(text.chars().take(ANSWER_CLIP).collect::<String>() + "…")
        }
        other => other.clone(),
    }
}

fn median(mut values: Vec<u64>) -> u64 {
    values.sort_unstable();
    values.get(values.len() / 2).copied().unwrap_or(0)
}

/// The learner's own pace on one attempt: the median seconds of answered
/// questions, and whether timing was recorded at all.
pub(super) struct Pace {
    pub median: u64,
    pub recorded: bool,
}

/// Sub-second medians are timer noise, not a pace worth reasoning about.
pub(super) fn pace(answers: &[Value], answered: impl Fn(&Value) -> bool) -> Pace {
    let timed: Vec<u64> = answers
        .iter()
        .filter(|a| answered(&a["answer"]) && a["elapsedMs"].as_u64().unwrap_or(0) > 0)
        .map(seconds_of)
        .collect();
    let median = median(timed);
    Pace { median, recorded: median >= 1 }
}

fn seconds_of(a: &Value) -> u64 {
    a["elapsedMs"].as_u64().unwrap_or(0) / 1000
}

/// Behaviour flags of one answer, relative to the learner's own median.
pub(super) fn answer_flags(a: &Value, pace: &Pace) -> Vec<&'static str> {
    let seconds = seconds_of(a);
    let mut flags = Vec::new();
    if pace.recorded {
        if seconds >= SLOW_FLOOR_SECONDS && seconds >= pace.median * 2 {
            flags.push("slow");
        }
        if pace.median >= 5 && seconds * 5 <= pace.median * 2 {
            flags.push("rushed");
        }
    }
    if a["changeCount"].as_u64().unwrap_or(0) >= 1 {
        flags.push("changed");
    }
    if a["visitCount"].as_u64().unwrap_or(0) >= 3 {
        flags.push("revisited");
    }
    if a["marked"].as_bool().unwrap_or(false) {
        flags.push("marked");
    }
    flags
}

/// Up to `MAX_FOCUS` wrong questions: the most flagged first, one per question
/// kind before a second of any kind, so the guesses cover different skills.
fn pick_focus(rows: &[Row]) -> Vec<String> {
    let mut order: Vec<&Row> = rows.iter().collect();
    order.sort_by_key(|row| std::cmp::Reverse(row.flags.len()));
    let mut picked: Vec<&Row> = Vec::new();
    for row in &order {
        if picked.len() < MAX_FOCUS && !picked.iter().any(|p| p.kind == row.kind) {
            picked.push(row);
        }
    }
    for row in &order {
        if picked.len() < MAX_FOCUS && !picked.iter().any(|p| p.id == row.id) {
            picked.push(row);
        }
    }
    picked.into_iter().map(|row| row.id.clone()).collect()
}

pub(super) fn analyse(answers: &[Value], display: &Value, answered: impl Fn(&Value) -> bool) -> Review {
    let pace = pace(answers, &answered);
    let (median, recorded) = (pace.median, pace.recorded);
    let mut rows: Vec<Row> = answers
        .iter()
        .filter(|a| answered(&a["answer"]) && a["isCorrect"] == false)
        .map(|a| {
            let id = a["questionId"].as_str().unwrap_or("").to_owned();
            Row {
                label: display[id.as_str()].clone(),
                kind: a["questionKind"].as_str().unwrap_or("unknown").to_owned(),
                answer: clip(&a["answer"]),
                correct: clip(&a["correctAnswer"]),
                seconds: seconds_of(a),
                changes: a["changeCount"].as_u64().unwrap_or(0),
                visits: a["visitCount"].as_u64().unwrap_or(0),
                marked: a["marked"].as_bool().unwrap_or(false),
                flags: answer_flags(a, &pace),
                id,
            }
        })
        .collect();
    let focus = pick_focus(&rows);
    let wrong_count = rows.len();
    rows.truncate(MAX_ROWS);
    let table: Vec<Value> = rows
        .iter()
        .map(|row| {
            if recorded {
                json!([row.label, row.kind, row.answer, row.correct, row.seconds, row.changes, row.visits, row.marked, row.flags])
            } else {
                json!([row.label, row.kind, row.answer, row.correct])
            }
        })
        .collect();
    let columns = if recorded {
        json!(["label", "kind", "answer", "correctAnswer", "seconds", "changes", "visits", "marked", "flags"])
    } else {
        json!(["label", "kind", "answer", "correctAnswer"])
    };
    Review {
        focus,
        signals: json!({
            "behaviorRecorded": recorded,
            "medianSecondsPerAnsweredQuestion": median,
            "flagMeaning": {"slow": "at least 20s and twice this attempt's median", "rushed": "at most 40% of the median", "changed": "answer edited at least once", "revisited": "opened 3+ times", "marked": "learner marked it"},
            "wrongAnsweredCount": wrong_count,
            "wrongAnswersColumns": columns,
            "wrongAnswers": table,
        }),
    }
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/coach_review.rs"]
mod tests;
