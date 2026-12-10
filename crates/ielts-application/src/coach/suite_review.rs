//! Whole-suite review: the host aggregates the learner's behaviour across all
//! three passages by question kind and reports facts only (counts, a confusion
//! matrix, blanks by position). Naming the habit behind them is the model's job,
//! and the facts stay private reasoning inputs (see `SUITE_CONTRACT`).
use super::review::{self, signal_privacy, Pace};
use serde_json::{json, Value};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// Appended to the suite review request controls, like `review::CONTRACT`.
pub(super) const SUITE_CONTRACT: &str = concat!(
    "Whole-suite review across three passages. Reply with the JSON object at once: the first character must be `{`, with no planning or analysis text before or after it. The \"answer\" value is plain text in the learner's language, at most 800 Chinese characters or 380 English words, short paragraphs, no tables. \
Speak like a human tutor: diagnose, locate, explain the meaning, give a takeaway. Never recite data. ",
    signal_privacy!(),
    "GOAL: find the learner's 1-3 recurring HABITS across the suite: thinking or strategy errors that repeat over several questions, strongest first. A habit is not a list of wrong questions. Use suiteSignals (byKind counts, confusions such as chosen label against correct label, answers changed and still wrong, pace per question kind, blanks by position, patterns) to find candidates. Back each habit with at least two questions, from different parts when possible; never guess from the score alone. \
For each habit: (a) name it in plain learner language, for example 把“文中没说”当成“文中说反了”; (b) explain WHY the habit produces the wrong answer, through ONE representative question: quote its statement and the exact passage sentence, put the learner's answer against the correct answer, and walk through the correct reasoning step; (c) give ONE concrete fix the learner can apply next time (a decision rule or a checklist step). \
Behaviour belongs to the diagnosis when the signals support it: changing answers and ending up wrong, rushing one question kind, running slow on one kind, blanks piling up at the end of a passage (frame that as time strategy, not as a skill gap). Say it in plain tutor phrases without numbers. \
EVIDENCE: suiteSignals.focus lists representative wrong questions with their part; their best passage chunks are in source.initialEvidence. Read statements and passage sentences with the tools (get_question_evidence, search_passage_evidence, read_passage_blocks). Every tool call names the part (1-3) and accepts whole-suite labels such as Q27. One tool call per round: fetch the statements of focus questions of one part in a single call. You MUST fetch what you need rather than say material is missing; never mention missing material or the limits of what is available. Refer to questions by Part and whole-suite label, never by raw question ID. \
Do not enumerate every wrong question and do not lead with the score. Blank answers are not a skill weakness unless they cluster in a pattern. Mention same-suite history only if it changes the diagnosis (for example, repeat practice makes the result less reliable). \
FINISH with ONE prioritized training plan (what to practise first, how, and how the learner will know the habit is fixed), then ONE 10-second yes/no self-check the learner can answer from memory, for the top habit only, then invite the learner to say if any diagnosis feels off. Output no confidence label of any kind (no 高/中/低, no 信心, no \"confidence\"); hedge through wording such as 我猜/可能/maybe. No teachingNotes."
);

const MAX_FOCUS: usize = 3;
const MAX_PATTERNS: usize = 5;
/// A pattern needs at least this many questions behind it.
const MIN_PATTERN: usize = 2;
/// Fewer wrong answers of one kind are noise, not a weak kind.
const MIN_WEAK_KIND: usize = 3;
const ANSWER_CLIP: usize = 60;

/// One part's retained answers and its whole-suite display labels.
pub(super) struct PartAnswers<'a> {
    pub answers: &'a [Value],
    pub display: &'a Value,
}

/// A representative wrong question: `part` is 0-based (the part tool's index).
pub(super) struct FocusRef {
    pub part: usize,
    pub id: String,
}

pub(super) struct SuiteReview {
    pub focus: Vec<FocusRef>,
    pub signals: Value,
}

#[derive(Default)]
struct KindStats {
    total: u64,
    correct: u64,
    wrong: u64,
    blank: u64,
    correct_changed: u64,
    wrong_changed: u64,
    rushed_wrong: u64,
    slow_wrong: u64,
    wrong_parts: BTreeSet<usize>,
    confusions: BTreeMap<String, u64>,
}

struct Wrong {
    part: usize,
    id: String,
    label: Value,
    kind: String,
    answer: Value,
    correct: Value,
    changed: bool,
    rushed: bool,
    slow: bool,
    confusion: Option<String>,
}

struct Pattern {
    measure: &'static str,
    kind: String,
    detail: String,
    members: Vec<usize>,
}

#[derive(Default)]
struct Tally {
    kinds: BTreeMap<String, KindStats>,
    wrongs: Vec<Wrong>,
    blanks: Vec<Value>,
    recorded: bool,
}

fn kind_of(answer: &Value) -> String {
    answer["questionKind"].as_str().unwrap_or("unknown").to_owned()
}

/// First number of a display label ("27", "27–28"); unlabeled questions sort last.
fn label_number(display: &Value, id: &str) -> u64 {
    display[id]
        .as_str()
        .and_then(|label| label.split(|c: char| !c.is_ascii_digit()).find(|n| !n.is_empty()))
        .and_then(|n| n.parse().ok())
        .unwrap_or(u64::MAX)
}

/// The label family of a True/False/Not Given or Yes/No/Not Given answer.
fn verdict(value: &Value) -> Option<&'static str> {
    let raw = value.as_str()?.to_uppercase().replace('_', " ");
    match raw.split_whitespace().collect::<Vec<_>>().join(" ").as_str() {
        "TRUE" => Some("TRUE"),
        "FALSE" => Some("FALSE"),
        "YES" => Some("YES"),
        "NO" => Some("NO"),
        "NOT GIVEN" | "NOTGIVEN" | "NG" => Some("NOT GIVEN"),
        _ => None,
    }
}

/// `chosen→correct` for a wrong verdict-style answer; anything else is `None`.
fn confusion_key(chosen: &Value, correct: &Value) -> Option<String> {
    let (chosen, correct) = (verdict(chosen)?, verdict(correct)?);
    (chosen != correct).then(|| format!("{chosen}→{correct}"))
}

fn clip(value: &Value) -> Value {
    match value {
        Value::String(text) if text.chars().count() > ANSWER_CLIP => {
            Value::String(text.chars().take(ANSWER_CLIP).collect::<String>() + "…")
        }
        other => other.clone(),
    }
}

impl Tally {
    fn add_part(&mut self, index: usize, part: &PartAnswers, answered: &impl Fn(&Value) -> bool) {
        let pace = review::pace(part.answers, answered);
        self.recorded |= pace.recorded;
        let mut ordered: Vec<&Value> = part.answers.iter().collect();
        ordered.sort_by_key(|a| label_number(part.display, a["questionId"].as_str().unwrap_or("")));
        let tail_start = ordered.len() - ordered.len().div_ceil(3);
        let (mut blank, mut blank_tail) = (0u64, 0u64);
        for (rank, a) in ordered.iter().enumerate() {
            if answered(&a["answer"]) {
                self.add_answered(index, part, a, &pace);
                continue;
            }
            self.kinds.entry(kind_of(a)).or_default().blank += 1;
            blank += 1;
            blank_tail += u64::from(rank >= tail_start);
        }
        if blank > 0 {
            self.blanks.push(json!({"part": index + 1, "blank": blank, "inLastThird": blank_tail,
                "questions": ordered.len(), "clusteredAtEnd": blank >= 2 && blank_tail * 3 >= blank * 2}));
        }
    }

    fn add_answered(&mut self, index: usize, part: &PartAnswers, a: &Value, pace: &Pace) {
        // Edits, rushing and slowness are only meaningful where timing was recorded.
        let flags = if pace.recorded { review::answer_flags(a, pace) } else { Vec::new() };
        let changed = flags.contains(&"changed");
        let stats = self.kinds.entry(kind_of(a)).or_default();
        stats.total += 1;
        if a["isCorrect"] == true {
            stats.correct += 1;
            stats.correct_changed += u64::from(changed);
        }
        if a["isCorrect"] != false {
            return;
        }
        let (rushed, slow) = (flags.contains(&"rushed"), flags.contains(&"slow"));
        let confusion = confusion_key(&a["answer"], &a["correctAnswer"]);
        stats.wrong += 1;
        stats.wrong_changed += u64::from(changed);
        stats.rushed_wrong += u64::from(rushed);
        stats.slow_wrong += u64::from(slow);
        stats.wrong_parts.insert(index);
        if let Some(key) = &confusion {
            *stats.confusions.entry(key.clone()).or_default() += 1;
        }
        let id = a["questionId"].as_str().unwrap_or("").to_owned();
        self.wrongs.push(Wrong {
            part: index,
            label: part.display[id.as_str()].clone(),
            kind: kind_of(a),
            answer: clip(&a["answer"]),
            correct: clip(&a["correctAnswer"]),
            id,
            changed,
            rushed,
            slow,
            confusion,
        });
    }

    fn members(&self, kind: &str, keep: impl Fn(&Wrong) -> bool) -> Vec<usize> {
        (0..self.wrongs.len()).filter(|&i| self.wrongs[i].kind == kind && keep(&self.wrongs[i])).collect()
    }

    fn spread(&self, pattern: &Pattern) -> usize {
        pattern.members.iter().map(|&i| self.wrongs[i].part).collect::<BTreeSet<_>>().len()
    }

    /// Every measure that has at least `MIN_PATTERN` questions behind it, the
    /// widest first. These are counts, not conclusions.
    fn patterns(&self) -> Vec<Pattern> {
        let mut found = Vec::new();
        for (kind, stats) in &self.kinds {
            for key in stats.confusions.keys() {
                let members = self.members(kind, |w| w.confusion.as_deref() == Some(key.as_str()));
                found.push(Pattern { measure: "confusedAs", kind: kind.clone(), detail: key.clone(), members });
            }
            let measures: [(&'static str, fn(&Wrong) -> bool); 3] = [
                ("changedThenWrong", |w| w.changed),
                ("rushedWrong", |w| w.rushed),
                ("slowWrong", |w| w.slow),
            ];
            for (measure, keep) in measures {
                found.push(Pattern { measure, kind: kind.clone(), detail: String::new(), members: self.members(kind, keep) });
            }
            if stats.wrong >= MIN_WEAK_KIND as u64 && stats.wrong_parts.len() >= 2 {
                found.push(Pattern { measure: "wrongAcrossParts", kind: kind.clone(), detail: String::new(), members: self.members(kind, |_| true) });
            }
        }
        found.retain(|p| p.members.len() >= MIN_PATTERN);
        // "Wrong across parts" restates what the specific measures split up: always after them.
        found.sort_by_key(|p| (p.measure == "wrongAcrossParts", Reverse(p.members.len()), Reverse(self.spread(p))));
        found
    }

    /// Adds members to `picked`, a new part before a second question of a part.
    fn take_spread(&self, members: &[usize], picked: &mut Vec<usize>) {
        for pass in 0..2 {
            for &m in members {
                let taken_part = picked.iter().any(|&p| self.wrongs[p].part == self.wrongs[m].part);
                if picked.len() < MAX_FOCUS && !picked.contains(&m) && (pass == 1 || !taken_part) {
                    picked.push(m);
                }
            }
        }
    }

    /// Up to `MAX_FOCUS` wrong questions: the strongest pattern's first, topped
    /// up by the next patterns, then by any other wrong answer.
    fn pick_focus(&self, patterns: &[Pattern]) -> Vec<usize> {
        let mut picked = Vec::new();
        for pattern in patterns {
            self.take_spread(&pattern.members, &mut picked);
        }
        self.take_spread(&(0..self.wrongs.len()).collect::<Vec<_>>(), &mut picked);
        picked
    }

    fn kind_json(stats: &KindStats) -> Value {
        json!({"total": stats.total + stats.blank, "correct": stats.correct, "wrong": stats.wrong, "blank": stats.blank,
            "correctAfterChange": stats.correct_changed, "wrongAfterChange": stats.wrong_changed,
            "rushedWrong": stats.rushed_wrong, "slowWrong": stats.slow_wrong,
            "wrongInParts": stats.wrong_parts.iter().map(|p| p + 1).collect::<Vec<_>>(),
            "confusions": stats.confusions})
    }

    fn pattern_json(&self, pattern: &Pattern) -> Value {
        let parts: BTreeSet<usize> = pattern.members.iter().map(|&i| self.wrongs[i].part + 1).collect();
        let labels: Vec<&Value> = pattern.members.iter().map(|&i| &self.wrongs[i].label).collect();
        json!({"questionKind": pattern.kind, "measure": pattern.measure, "detail": pattern.detail,
            "count": pattern.members.len(), "parts": parts, "labels": labels})
    }

    fn focus_json(&self, picked: &[usize]) -> Vec<Value> {
        picked
            .iter()
            .map(|&i| {
                let w = &self.wrongs[i];
                json!({"part": w.part + 1, "questionId": w.id, "label": w.label, "questionKind": w.kind,
                    "learnerAnswer": w.answer, "correctAnswer": w.correct})
            })
            .collect()
    }
}

/// Aggregates the facts of a whole suite. `focus` and `signals["focus"]` name
/// the same representative wrong questions.
pub(super) fn analyse(parts: &[PartAnswers], answered: impl Fn(&Value) -> bool) -> SuiteReview {
    let mut tally = Tally::default();
    for (index, part) in parts.iter().enumerate() {
        tally.add_part(index, part, &answered);
    }
    let patterns = tally.patterns();
    let picked = tally.pick_focus(&patterns);
    let by_kind: BTreeMap<&String, Value> = tally.kinds.iter().map(|(k, s)| (k, Tally::kind_json(s))).collect();
    let signals = json!({
        "behaviorRecorded": tally.recorded,
        "byKind": by_kind,
        "blanksByPart": tally.blanks,
        "patterns": patterns.iter().take(MAX_PATTERNS).map(|p| tally.pattern_json(p)).collect::<Vec<_>>(),
        "patternMeaning": {
            "confusedAs": "wrong answers where the chosen label was a different True/False/Not Given or Yes/No/Not Given label than the correct one (detail: chosen→correct)",
            "changedThenWrong": "answers edited at least once and still wrong",
            "rushedWrong": "wrong answers given much faster than this learner's own median",
            "slowWrong": "wrong answers that took far longer than this learner's own median",
            "wrongAcrossParts": "one question kind wrong at least three times, in at least two parts",
        },
        "focus": tally.focus_json(&picked),
    });
    let focus = picked.iter().map(|&i| FocusRef { part: tally.wrongs[i].part, id: tally.wrongs[i].id.clone() }).collect();
    SuiteReview { focus, signals }
}

#[cfg(test)]
#[path = "../../../../developer/tests/rust/coach_suite_review.rs"]
mod tests;
