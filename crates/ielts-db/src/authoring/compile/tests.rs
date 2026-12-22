use std::collections::BTreeMap;

use dom_query::Document;
use serde_json::{json, Map, Value};

use ielts_domain::authored::AuthoredPaper;

use super::{compile, problems};
use crate::listening::assets::{validate_exam_source, ListeningExamSourceV1};
use crate::reading::assets::{load_answer_key, load_controls, load_kinds};
use crate::reading::scoring::{align_checkbox_answers, score_attempt};

const PIXEL: &str = "data:image/png;base64,iVBORw0KGgo=";

fn abc() -> Value {
    json!([{"label":"A","text":"one"},{"label":"B","text":"two"},{"label":"C","text":"three"}])
}

fn paper(activity: &str, groups: Value) -> AuthoredPaper {
    let file = format!("{}.mp3", "a".repeat(64));
    serde_json::from_value(json!({
        "schemaVersion": 1,
        "activity": activity,
        "title": "My paper",
        "passage": {"paragraphs": [{"label": "A", "text": "First."}, {"label": "B", "text": "Second."}]},
        "audio": {"file": file, "name": "talk.mp3"},
        "groups": groups,
        "images": {"map": PIXEL}
    }))
    .unwrap()
}

/// One valid group of the type, with its correct and a wrong response.
fn sample(task: &str) -> (Value, Value, Value) {
    let mut group = json!({"id": "g", "taskType": task, "questions": []});
    let question = |answer: Value| json!({"id": "x", "prompt": "Question text", "answer": answer});
    let (right, wrong) = match task {
        "true_false_not_given" => ("NOT GIVEN", "TRUE"),
        "yes_no_not_given" => ("YES", "NO"),
        "single_choice" | "matching_information" | "matching_features"
        | "matching_sentence_endings" | "classification" => {
            group["options"] = abc();
            ("B", "C")
        }
        _ => ("silk", "cotton"),
    };
    group["questions"] = json!([question(json!([right]))]);
    if matches!(task, "diagram_label_completion" | "plan_map_label_completion") {
        group["content"] = json!([{"type": "image", "imageId": "map", "alt": "plan"}]);
    }
    (group, json!({"q1": right}), json!({"q1": wrong}))
}

const PLAIN_TYPES: [&str; 16] = [
    "single_choice",
    "true_false_not_given",
    "yes_no_not_given",
    "matching_information",
    "matching_features",
    "matching_sentence_endings",
    "classification",
    "sentence_completion",
    "summary_completion",
    "note_completion",
    "table_completion",
    "form_completion",
    "flowchart_completion",
    "diagram_label_completion",
    "plan_map_label_completion",
    "short_answer",
];

fn reading_score(payload: &Value, answers: &Value) -> (f64, f64) {
    let key = load_answer_key(payload);
    let mut user: Map<String, Value> = answers.as_object().unwrap().clone();
    align_checkbox_answers(payload, &key, &mut user);
    let (summary, _) = score_attempt(&key, &user, &load_controls(payload), &load_kinds(payload));
    (summary.correct, summary.total)
}

/// The key of a payload the listening submit path accepts. Scoring it is tested
/// through that path in `tests/authored_listening_scoring.rs`.
fn listening_key(payload: &Value) -> Value {
    let source: ListeningExamSourceV1 = serde_json::from_value(payload.clone()).unwrap();
    validate_exam_source(&source).unwrap();
    payload["answerKey"].clone()
}

/// Every question id has a control the pages can find.
fn assert_answerable(payload: &Value) {
    let mut html: String = payload["questionGroups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|group| group["bodyHtml"].as_str().unwrap())
        .collect();
    html.push_str(payload["passage"]["blocks"][0]["html"].as_str().unwrap_or(""));
    assert!(!html.contains("data-answer"), "{html}");
    assert!(!html.contains("[["), "{html}");
    let document = Document::from(html.as_str());
    for id in payload["questionOrder"].as_array().unwrap() {
        let id = id.as_str().unwrap();
        let direct = format!(r#"[name="{id}"], [data-question="{id}"]"#);
        let compound = format!(r#"[name^="{id}-"], [name*="-{id}-"], [name$="-{id}"]"#);
        assert!(
            document.select(&direct).length() + document.select(&compound).length() > 0,
            "{id}: {html}"
        );
    }
}

#[test]
fn every_plain_type_scores_in_reading_and_listening() {
    for task in PLAIN_TYPES {
        for activity in ["reading", "listening"] {
            let (group, right, wrong) = sample(task);
            let paper = paper(activity, json!([group]));
            if activity == "listening" && task.ends_with("not_given") {
                assert_eq!(problems(&paper)[0].code, "task_type_unsupported");
                continue;
            }
            assert_eq!(problems(&paper), vec![], "{activity} {task}");
            let payload = compile(&paper, "user-x-v1").unwrap();
            assert_answerable(&payload);
            if activity == "listening" {
                assert_eq!(listening_key(&payload), right, "{task}");
                continue;
            }
            assert_eq!(reading_score(&payload, &right), (1.0, 1.0), "{task}");
            assert_eq!(reading_score(&payload, &wrong), (0.0, 1.0), "{task}");
        }
    }
}

fn two_multiple_choice() -> Value {
    json!([{"id": "g", "taskType": "multiple_choice", "options": abc(), "questions": [
        {"id": "a", "prompt": "Choose TWO", "points": 2, "answer": ["C", "A"]},
        {"id": "b", "prompt": "Choose TWO", "points": 2, "answer": ["B", "C"]}
    ]}])
}

#[test]
fn multiple_choice_takes_consecutive_ids_and_its_own_group() {
    let payload = compile(&paper("reading", two_multiple_choice()), "user-x-v1").unwrap();
    assert_answerable(&payload);
    assert_eq!(payload["answerKey"], json!({"q1": "A", "q2": "C", "q3": "B", "q4": "C"}));
    assert_eq!(payload["questionGroups"][1]["questionIds"], json!(["q3", "q4"]));
    let body = payload["questionGroups"][0]["bodyHtml"].as_str().unwrap();
    assert!(body.contains(r#"type="checkbox" name="q1-q2""#));
    let right = json!({"q1": "A", "q2": "C", "q3": "B", "q4": "C"});
    assert_eq!(reading_score(&payload, &right), (4.0, 4.0));
    let swapped = json!({"q1": "B", "q2": "C", "q3": "A", "q4": "C"});
    assert_eq!(reading_score(&payload, &swapped), (2.0, 4.0));
    let listening = compile(&paper("listening", two_multiple_choice()), "user-x-v1").unwrap();
    assert_eq!(listening_key(&listening), right);
}

#[test]
fn matching_headings_puts_the_box_on_the_marked_paragraph() {
    let mut paper = paper(
        "reading",
        json!([{"id": "g", "taskType": "matching_headings",
            "options": [{"label": "i", "text": "Start"}, {"label": "ii", "text": "End"}],
            "questions": [{"id": "h", "answer": ["ii"]}]}]),
    );
    assert_eq!(problems(&paper)[0].code, "blank_missing");
    paper.passage.as_mut().unwrap().paragraphs[1].text = "[[h]] Second.".into();
    assert_eq!(problems(&paper), vec![]);
    let payload = compile(&paper, "user-x-v1").unwrap();
    assert_answerable(&payload);
    let html = payload["passage"]["blocks"][0]["html"].as_str().unwrap();
    assert!(html.contains(r#"data-paragraph="B" data-question="q1""#), "{html}");
    assert!(html.contains("<p><strong>B</strong> Second.</p>"), "{html}");
    assert_eq!(reading_score(&payload, &json!({"q1": "ii"})), (1.0, 1.0));
    assert_eq!(reading_score(&payload, &json!({"q1": "i"})), (0.0, 1.0));
}

#[test]
fn blanks_in_content_keep_group_order_numbers() {
    let group = json!({"id": "g", "taskType": "table_completion", "content": [
        {"type": "table", "header": true, "rows": [["Name", "Use"], ["[[b]]", "[[a]]"]]}
    ], "questions": [
        {"id": "a", "answer": ["dye"]},
        {"id": "b", "answer": ["silk", "raw silk"]}
    ]});
    let mut paper = paper("reading", json!([group]));
    paper.start_number = 14;
    let payload = compile(&paper, "user-x-v1").unwrap();
    assert_answerable(&payload);
    assert_eq!(payload["questionOrder"], json!(["q14", "q15"]));
    assert_eq!(payload["questionDisplayMap"]["q15"], "15");
    assert_eq!(reading_score(&payload, &json!({"q14": "dye", "q15": "raw silk"})), (2.0, 2.0));
}

#[test]
fn learner_text_is_escaped_and_only_known_markup_applies() {
    let hostile = r#"<img src=x onerror=a()> "q" **bold** *it* **open [[nobody]]"#;
    // An unknown blank stays literal where no blank is expected.
    let prompt = r#"<img src=x> "q""#;
    let mut paper = paper(
        "reading",
        json!([{"id": "g", "taskType": "single_choice", "instructions": hostile,
            "questions": [{"id": "a", "prompt": prompt, "answer": ["A\"><b>"],
                "options": [{"label": "A\"><b>", "text": hostile}, {"label": "B", "text": "b"}]}]}]),
    );
    paper.title = hostile.into();
    paper.passage.as_mut().unwrap().paragraphs[0].text = "<script>x</script>".into();
    let payload = compile(&paper, "user-x-v1").unwrap();
    let body = payload["questionGroups"][0]["bodyHtml"].as_str().unwrap();
    let passage = payload["passage"]["blocks"][0]["html"].as_str().unwrap();
    for html in [body, passage] {
        assert!(!html.contains("<img") && !html.contains("<script"), "{html}");
        assert!(!html.contains("<b>"), "{html}");
    }
    assert!(body.contains("<strong>bold</strong> <em>it</em> **open [[nobody]]"), "{body}");
}

#[test]
fn problems_name_what_blocks_publishing() {
    let mut broken = paper(
        "reading",
        json!([
            {"id": "g", "taskType": "single_choice", "options": [{"label": "A"}, {"label": "a"}],
             "questions": [{"id": "a", "answer": ["Z"]}]},
            {"id": "g", "taskType": "multiple_choice", "options": abc(),
             "questions": [{"id": "a", "prompt": "p", "points": 2, "answer": ["A"]}]},
            {"id": "h", "taskType": "plan_map_label_completion",
             "content": [{"type": "text", "text": "[[zz]]"}], "questions": []}
        ]),
    );
    broken.title = " ".into();
    broken.images = BTreeMap::from([("map".into(), "data:image/svg+xml;base64,AA==".into())]);
    let codes: Vec<String> = problems(&broken).into_iter().map(|p| p.code).collect();
    for code in [
        "title_missing",
        "image_invalid",
        "id_duplicate",
        "option_label_duplicate",
        "prompt_missing",
        "answer_unknown_option",
        "answer_count",
        "questions_missing",
        "blank_unknown",
        "image_missing",
    ] {
        assert!(codes.iter().any(|found| found == code), "{code}: {codes:?}");
    }
    assert!(compile(&broken, "user-x-v1").is_err());
}

#[test]
fn labels_marking_reads_as_one_answer_cannot_share_a_list() {
    let with = |labels: &[&str]| {
        let options: Vec<Value> =
            labels.iter().map(|label| json!({"label": label, "text": "x"})).collect();
        paper("reading", json!([{"id": "g", "taskType": "matching_features", "options": options,
            "questions": [{"id": "a", "prompt": "p", "answer": ["A"]}]}]))
    };
    let letters = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N"];
    assert_eq!(codes_at(&with(&letters[..13])), vec![]);
    let ambiguous = found("option_label_ambiguous", "groups.0.options.13.label");
    assert_eq!(codes_at(&with(&letters)), ambiguous);
    // The same letter twice, or none, is still its own problem.
    let duplicate = found("option_label_duplicate", "groups.0.options.2.label");
    for repeated in [["A", "F", "f"], ["A", "ii", "II"], ["A", "ii", "II."]] {
        assert_eq!(codes_at(&with(&repeated)), duplicate, "{repeated:?}");
    }
    let missing = found("option_label_missing", "groups.0.options.1.label");
    assert_eq!(codes_at(&with(&["A", " "])), missing);
}

#[test]
fn a_typed_answer_is_reported_once_there_is_a_word_list() {
    let (mut group, ..) = sample("summary_completion");
    group["options"] = abc();
    let reported = found("answer_unknown_option", "groups.0.questions.0.answer");
    assert_eq!(codes_at(&paper("reading", json!([group]))), reported);
}

fn codes_at(paper: &AuthoredPaper) -> Vec<(String, String)> {
    problems(paper).into_iter().map(|p| (p.code, p.path)).collect()
}

fn found(code: &str, path: &str) -> Vec<(String, String)> {
    vec![(code.into(), path.into())]
}

fn body(paper: &AuthoredPaper) -> String {
    let payload = compile(paper, "user-x-v1").unwrap();
    payload["questionGroups"][0]["bodyHtml"].as_str().unwrap().into()
}

#[test]
fn a_prompt_the_page_would_hide_blocks_publishing() {
    let group = json!({"id": "g", "taskType": "note_completion",
        "content": [{"type": "text", "text": "Made of [[a]]"}],
        "questions": [{"id": "a", "prompt": "Material", "answer": ["silk"]}]});
    let paper = paper("reading", json!([group]));
    assert_eq!(codes_at(&paper), found("prompt_hidden", "groups.0.questions.0.prompt"));
}

#[test]
fn questions_keep_their_order_around_own_blanks() {
    let questions = json!([
        {"id": "a", "prompt": "First", "answer": ["A"]},
        {"id": "b", "prompt": "Second [[b]]", "answer": ["B"]},
        {"id": "c", "prompt": "Third", "answer": ["C"]},
        {"id": "d", "prompt": "Fourth", "answer": ["A"]}
    ]);
    let group = json!({"id": "g", "taskType": "matching_features", "options": abc(),
        "allowReuse": true, "questions": questions});
    for activity in ["reading", "listening"] {
        let html = body(&paper(activity, json!([group.clone()])));
        let at: Vec<usize> = (1..=4)
            .map(|n| html.find(&format!("<strong>{n}</strong>")).unwrap())
            .collect();
        assert!(at.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        if activity == "listening" {
            // Question 1 alone, then 3 and 4 together.
            assert_eq!(html.matches(r#"<table class="matching-table">"#).count(), 2, "{html}");
        }
    }
}

/// Two questions with the answer A; `blank` puts the second one in its prompt.
fn twice(task: &str, blank: [bool; 2]) -> Value {
    let question = |id: &str, blank: bool| {
        let prompt = if blank { format!("Text [[{id}]]") } else { "Text".into() };
        json!({"id": id, "prompt": prompt, "answer": ["A"]})
    };
    json!([{"id": "g", "taskType": task, "options": abc(),
        "questions": [question("a", blank[0]), question("b", blank[1])]}])
}

#[test]
fn a_reused_answer_is_refused_where_a_drag_box_takes_it() {
    let reused = found("answer_reused", "groups.0.questions.1.answer");
    for (task, blank) in [
        ("matching_information", [true, true]),
        ("matching_information", [true, false]),
        ("matching_information", [false, true]),
        ("matching_features", [false, false]),
        ("summary_completion", [true, false]),
    ] {
        let reading = paper("reading", twice(task, blank));
        assert_eq!(codes_at(&reading), reused, "{task} {blank:?}");
        // The listening page has no drag and drop.
        let listening = paper("listening", twice(task, blank));
        assert_eq!(codes_at(&listening), vec![], "{task} {blank:?}");
    }
    // A radio table takes the same letter in any number of rows.
    let table = paper("reading", twice("matching_information", [false, false]));
    assert_eq!(codes_at(&table), vec![]);
}

#[test]
fn a_labelling_group_needs_its_picture() {
    for task in ["diagram_label_completion", "plan_map_label_completion"] {
        let (mut group, ..) = sample(task);
        group["content"] = json!([{"type": "text", "text": "Label it."}]);
        let paper = paper("reading", json!([group]));
        assert_eq!(codes_at(&paper), found("image_missing", "groups.0.content"), "{task}");
    }
}
