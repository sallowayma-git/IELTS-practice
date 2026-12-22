//! Mapper tests on trimmed PDF2Test examples.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Mutex;

use async_trait::async_trait;
use ielts_domain::authored::{AuthoredActivity, AuthoredPaper, Block, Question, TaskType};
use serde_json::{json, Value};

use super::content::without_range_label;
use super::request::{question_ranges, Scope};
use super::pages::{answer_pages, holds_several_tests};
use super::{map, recognise, validate, ImportInput, ImportPage, JPEG_PREFIX};
use crate::{CompletionRequest, CompletionResponse, LanguageModel, ModelError};

const READING: &str = include_str!("prompts/reading-headings-features-summary.json");
const COMPLETION: &str = include_str!("prompts/reading-table-flowchart.json");

fn page(number: u32, text: &str, image: bool) -> ImportPage {
    let image = image.then(|| format!("{JPEG_PREFIX}AAAA"));
    ImportPage { number, text: text.into(), image }
}

fn input(activity: AuthoredActivity, pages: Vec<ImportPage>) -> ImportInput {
    let (import_id, file_name) = ("test-1".into(), "paper.pdf".into());
    ImportInput { import_id, activity, file_name, pages }
}

fn whole(activity: AuthoredActivity, reply: Value, pages: Vec<ImportPage>) -> Vec<AuthoredPaper> {
    map::papers(&[Scope::Whole(reply)], &input(activity, pages))
}

fn example(json: &str) -> Value {
    serde_json::from_str(json).expect("example json")
}

#[test]
fn headings_features_and_summary_map_to_the_authored_format() {
    let reply = json!({ "documents": [{ "document": example(READING) }] });
    let papers = whole(AuthoredActivity::Reading, reply, vec![page(1, "text", false)]);
    let paper = &papers[0];
    assert_eq!((paper.category.as_deref(), paper.start_number), (Some("P2"), 14));
    let headings = &paper.groups[0];
    assert_eq!(headings.task_type, TaskType::MatchingHeadings);
    assert!(headings.options.len() > 7);
    assert!(headings.instructions.starts_with("Reading Passage 2 has seven paragraphs"));
    let features = &paper.groups[1].instructions;
    assert!(features.starts_with("Look at the following statements (Questions 21-23)"));
    let passage = &paper.passage.as_ref().expect("passage").paragraphs;
    let first = passage.iter().find(|p| p.label.as_deref() == Some("A")).expect("A");
    assert!(first.text.starts_with("[[q14]] "));
    let summary = paper.groups.last().expect("summary");
    let text = serde_json::to_string(&summary.content).expect("content");
    assert!(text.contains("[[q24]]"));
}

#[test]
fn a_leading_question_range_is_dropped_from_the_instructions() {
    for (text, expected) in [
        ("Questions 14-20 Reading Passage 2 has", "Reading Passage 2 has"),
        ("Questions 14–20\nReading Passage 2 has", "Reading Passage 2 has"),
        ("Questions 14–20\n(Use each letter once.)", "(Use each letter once.)"),
        ("Questions 14–20", ""),
        ("Questions 1-4: Choose", "Choose"),
        ("QUESTIONS 21 and 22 Choose", "Choose"),
        ("question 5 Choose", "Choose"),
        ("**Questions 1-6** Complete", "Complete"),
        ("**Questions 1-6:** Complete", "Complete"),
        ("**Questions 1-6**\n**Complete** it", "**Complete** it"),
        ("**Questions 1-6 Complete the table.** Use", "**Complete the table.** Use"),
        ("Questions 1-6 **Complete** it", "**Complete** it"),
    ] {
        assert_eq!(without_range_label(text), expected, "{text}");
    }
    for text in [
        "Look at the following statements (Questions 21-23)",
        "Questions 1-6 are based on the map.",
        "**Questions 1-6** are based on the map.",
        "Questions 1-4, 6 and 7 use the map.",
        "Questions 1-6A Choose",
        "",
    ] {
        assert_eq!(without_range_label(text), text);
    }
}

#[test]
fn table_and_flowchart_keep_their_blanks() {
    let pages = vec![page(1, "text", false)];
    let papers = whole(AuthoredActivity::Reading, example(COMPLETION), pages);
    let groups = &papers[0].groups;
    let Block::Table { rows, header } = &groups[0].content[0] else { panic!("table") };
    assert!(*header);
    assert!(rows[1][1].contains("[[q1]]"));
    assert!(matches!(&groups[1].content[0], Block::Flow { steps } if steps[0].contains("[[q4]]")));
    assert_eq!(groups[0].questions[0].answer, ["nacre"]);
}

#[test]
fn choose_two_is_one_question_and_missing_answers_stay_empty() {
    let reply = json!({
        "taskGroups": [{
            "taskType": "multiple_choice",
            "optionBank": { "options": [{ "label": "A" }, { "label": "B" }, { "label": "C" }] },
            "responseGroups": [{ "slotIds": ["q11", "q12"], "assignment": "unordered_set" }]
        }, {
            "taskType": "something_new",
            "responseGroups": [{ "slotIds": ["q13"] }]
        }],
        "answerKey": {
            "q11": { "kind": "option", "labels": ["A"] },
            "q12": { "kind": "option", "labels": ["C"] },
            "q13": { "kind": "unresolved" }
        }
    });
    let papers = whole(AuthoredActivity::Listening, reply, vec![page(1, "text", false)]);
    let groups = &papers[0].groups;
    assert_eq!(groups[0].questions.len(), 1);
    assert_eq!(groups[0].questions[0].points, 2);
    assert_eq!(groups[0].questions[0].answer, ["A", "C"]);
    assert_eq!(groups[0].section, 2);
    assert_eq!(groups[1].task_type, TaskType::ShortAnswer);
    assert!(groups[1].questions[0].answer.is_empty());
}

#[test]
fn a_map_group_gets_the_page_picture_only_when_there_is_one() {
    let reply = json!({ "taskGroups": [{
        "taskType": "plan_map_label_completion",
        "responseGroups": [{ "slotIds": ["q15"] }]
    }]});
    let text = "Questions 15-16 Label the map below.";
    let with = whole(AuthoredActivity::Listening, reply.clone(), vec![page(2, text, true)]);
    assert!(with[0].images.contains_key("page2"));
    assert!(matches!(with[0].groups[0].content[0], Block::Image { .. }));
    let without = whole(AuthoredActivity::Listening, reply, vec![page(2, text, false)]);
    assert!(without[0].images.is_empty() && without[0].groups[0].content.is_empty());
}

#[test]
fn a_skipped_number_becomes_an_empty_question() {
    let reply = json!({ "taskGroups": [
        { "taskType": "short_answer", "responseGroups": [{ "slotIds": ["q1", "q3"] }] },
        { "taskType": "short_answer", "responseGroups": [{ "slotIds": ["q6"] }] }
    ]});
    let papers = whole(AuthoredActivity::Listening, reply, vec![page(1, "text", false)]);
    let ids: Vec<Vec<&str>> = papers[0]
        .groups
        .iter()
        .map(|group| group.questions.iter().map(|question| question.id.as_str()).collect())
        .collect();
    assert_eq!(ids, [vec!["q1", "q2", "q3"], vec!["q4", "q5"], vec!["q6"]]);
    assert!(papers[0].groups[1].questions.iter().all(|question| question.answer.is_empty()));
}

#[test]
fn an_empty_reply_gives_no_paper() {
    let pages = vec![page(1, "text", false)];
    assert!(whole(AuthoredActivity::Reading, json!({ "documents": [] }), pages).is_empty());
}

#[test]
fn split_ranges_drop_the_overview_and_fill_gaps() {
    let text = "Spend 20 minutes on Questions 1–13.\nQuestions 1-5\nQuestions 9 and 13";
    let page = page(1, text, false);
    assert_eq!(question_ranges(&[&page], &BTreeSet::new()), [(1, 5), (6, 8), (9, 13)]);
}

#[test]
fn input_over_ipc_is_checked() {
    let mut bad = input(AuthoredActivity::Reading, vec![page(1, "", false)]);
    assert_eq!(validate(&bad).expect_err("empty").code, "import.unreadable");
    bad.pages[0].image = Some("data:image/png;base64,AAAA".into());
    assert_eq!(validate(&bad).expect_err("png").code, "import.invalid_input");
}

fn questions(paper: &AuthoredPaper) -> Vec<&Question> {
    paper.groups.iter().flat_map(|group| &group.questions).collect()
}

fn ids(paper: &AuthoredPaper) -> Vec<&str> {
    questions(paper).into_iter().map(|question| question.id.as_str()).collect()
}

fn numbered(range: std::ops::RangeInclusive<u32>) -> Vec<String> {
    range.map(|number| format!("q{number}")).collect()
}

fn short_answers(slots: &[&str]) -> Value {
    json!({ "taskType": "short_answer", "responseGroups": [{ "slotIds": slots }] })
}

#[test]
fn an_overview_and_a_single_question_heading_are_covered() {
    let ranges = |text: &str| {
        let page = page(1, text, false);
        question_ranges(&[&page], &BTreeSet::new())
    };
    let text = "Questions 1-13\nQuestions 1-5\nQuestions 6-12\nQuestion 13";
    assert_eq!(ranges(text), [(1, 5), (6, 12), (13, 13)]);
    assert_eq!(ranges("Questions 1-13\r\nQuestions 4-6"), [(1, 3), (4, 6), (7, 13)]);
    assert_eq!(ranges("Question 4 Choose the correct letter."), [(4, 4)]);
    assert!(ranges("The question 4 of us asked.\nQuestion 5 was harder.").is_empty());
}

#[test]
fn lost_head_and_tail_questions_become_placeholders() {
    let reply = json!({ "taskGroups": [short_answers(&["q3", "q4"])] });
    let text = "Questions 1-6\nWrite ONE WORD.";
    let papers = whole(AuthoredActivity::Listening, reply, vec![page(1, text, false)]);
    assert_eq!(papers[0].start_number, 1);
    assert_eq!(ids(&papers[0]), numbered(1..=6));
    let last = questions(&papers[0])[5];
    assert!(last.prompt.is_empty() && last.answer.is_empty());
}

#[test]
fn one_reading_without_page_metadata_keeps_disjoint_printed_headings() {
    let reply = json!({ "documents": [{ "document": { "taskGroups": [
        short_answers(&["q2", "q3", "q4", "q5"])
    ] } }] });
    let pages = vec![page(1, "Question 1\nQuestions 2–5\nQuestion 6", false)];
    let papers = whole(AuthoredActivity::Reading, reply, pages);
    assert_eq!(ids(&papers[0]), numbered(1..=6));
}

#[test]
fn a_missing_manifest_article_cancels_the_whole_import() {
    let first = Scope::Parts {
        replies: vec![json!({ "taskGroups": [short_answers(&["q1"])] })],
        manifest: Some(json!({ "sourcePages": [1] })),
        several: false,
    };
    let second = Scope::Parts {
        replies: vec![json!({ "documents": [] })],
        manifest: Some(json!({ "sourcePages": [2] })),
        several: false,
    };
    let pages = vec![page(1, "Question 1", false), page(2, "Question 2", false)];
    assert!(map::papers(&[first, second], &input(AuthoredActivity::Reading, pages)).is_empty());
}

#[test]
fn pictures_are_scoped_to_the_article_and_exclude_declared_answer_pages() {
    let group = json!({
        "taskType": "diagram_label_completion", "displayRange": { "start": 1, "end": 1 }
    });
    let entry = |number| json!({ "sourcePages": [number], "document": { "taskGroups": [group] } });
    let pages = vec![page(1, "Question 1", true), page(2, "Question 1", true)];
    let reply = json!({ "documents": [entry(1), entry(2)] });
    let papers = whole(AuthoredActivity::Reading, reply, pages);
    assert!(papers[0].images.contains_key("page1"));
    assert!(papers[1].images.contains_key("page2"));

    let mut scan = entry(2);
    scan["document"]["taskGroups"][0]["sourceVisual"] = json!({ "page": 2 });
    let pages = vec![page(1, "", true), page(2, "", true)];
    for from_manifest in [false, true] {
        let mut reply = scan.clone();
        let mut manifest = json!({ "sourcePages": [1, 2] });
        if from_manifest {
            manifest["answerPages"] = json!([2]);
        } else {
            reply["answerPages"] = json!([2]);
        }
        let scope = Scope::Parts { replies: vec![reply], manifest: Some(manifest), several: false };
        let papers = map::papers(&[scope], &input(AuthoredActivity::Reading, pages.clone()));
        assert!(papers[0].images.is_empty());
    }
}

#[test]
fn declared_numbers_count_and_examples_do_not() {
    let reply = json!({
        "parts": [{ "partId": "part-1", "expectedQuestionNumbers": [1, 2, 3, 4] }],
        "taskGroups": [short_answers(&["q1", "q2"])],
        "answerSlots": { "q1": { "questionNumber": 1, "participation": "example" } }
    });
    let papers = whole(AuthoredActivity::Listening, reply, vec![page(1, "text", false)]);
    assert_eq!(ids(&papers[0]), numbered(2..=4));
}

#[test]
fn each_paper_only_takes_numbers_from_its_own_pages() {
    let entry = |pages: &[u32], slot: &str| {
        json!({ "sourcePages": pages, "document": { "taskGroups": [short_answers(&[slot])] } })
    };
    let reply = json!({ "documents": [entry(&[1], "q1"), entry(&[2], "q14"), entry(&[3], "q1")] });
    let pages = vec![
        page(1, "Questions 1-2", false),
        page(2, "Questions 14-15", false),
        page(3, "Questions 1-3", false),
    ];
    let papers = whole(AuthoredActivity::Reading, reply, pages);
    assert_eq!(ids(&papers[0]), numbered(1..=2));
    assert_eq!(ids(&papers[1]), numbered(14..=15));
    assert_eq!(ids(&papers[2]), numbered(1..=3));
}

#[test]
fn a_fuller_copy_replaces_a_partial_one_that_came_first() {
    let reply = |prompt: &str, answer: Value| {
        let node = json!({ "type": "paragraph", "children": [{ "type": "text", "text": prompt }] });
        json!({
            "taskGroups": [{
                "taskType": "short_answer",
                "responseGroups": [{ "slotIds": ["q1"], "prompt": [node] }]
            }],
            "answerKey": { "q1": answer }
        })
    };
    let partial = reply("Where is", json!({ "kind": "unresolved" }));
    let full = reply("Where is the farm?", json!({ "kind": "text", "values": ["north"] }));
    let scope = Scope::Parts { replies: vec![partial, full], manifest: None, several: false };
    let input = input(AuthoredActivity::Listening, vec![page(1, "text", false)]);
    let papers = map::papers(&[scope], &input);
    let found = questions(&papers[0]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].prompt, "Where is the farm?");
    assert_eq!(found[0].answer, ["north"]);
}

#[test]
fn a_scan_among_text_pages_is_an_answer_page_and_never_a_picture() {
    let prose = "word ".repeat(60);
    let pages = vec![page(1, &prose, true), page(2, &prose, true), page(3, "", true)];
    assert_eq!(answer_pages(&pages).into_iter().collect::<Vec<_>>(), [3]);
    assert!(answer_pages(&[page(1, "", true), page(2, "", true)]).is_empty());
    let reply = json!({ "taskGroups": [{
        "taskType": "diagram_label_completion",
        "sourceVisual": { "page": 3 },
        "responseGroups": [{ "slotIds": ["q1"] }]
    }]});
    let papers = whole(AuthoredActivity::Listening, reply, pages);
    assert!(papers[0].images.is_empty() && papers[0].groups[0].content.is_empty());
}

#[test]
fn answers_name_an_option_as_printed_or_are_left_empty() {
    let options = json!([{ "label": "(A)." }, { "label": "B" }]);
    let roman = json!([{ "label": "iv" }, { "label": "v" }]);
    let choice = |slot: &str| json!({ "slotIds": [slot], "options": options });
    let reply = json!({
        "taskGroups": [
            { "taskType": "single_choice", "responseGroups": [choice("q1"), choice("q2")] },
            { "taskType": "true_false_not_given", "responseGroups": [{ "slotIds": ["q3", "q4"] }] },
            { "taskType": "matching_features", "optionBank": { "options": roman },
              "responseGroups": [{ "slotIds": ["q5"] }] }
        ],
        "answerKey": {
            "q1": { "labels": ["a"] },
            "q2": { "labels": ["D"] },
            "q3": { "labels": ["T"] },
            "q4": { "labels": ["ng"] },
            "q5": { "labels": ["(IV)"] }
        }
    });
    let papers = whole(AuthoredActivity::Listening, reply, vec![page(1, "text", false)]);
    let found = questions(&papers[0]);
    assert_eq!(found[0].options[0].label, "A");
    let answers: Vec<Vec<&str>> = found
        .iter()
        .map(|question| question.answer.iter().map(String::as_str).collect())
        .collect();
    let expected: [&[&str]; 5] = [&["A"], &[], &["TRUE"], &["NOT GIVEN"], &["iv"]];
    assert_eq!(answers, expected);
}

/// Accepts at most `fits` pages; answers one question per page it was given.
struct PageModel {
    fits: usize,
    failure: ModelError,
    seen: Mutex<Vec<Vec<u32>>>,
}

#[async_trait]
impl LanguageModel for PageModel {
    async fn complete(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, ModelError> {
        let pages: Vec<u32> = request.messages[1]
            .images
            .iter()
            .filter_map(|image| image.label.split(' ').nth(1)?.parse().ok())
            .collect();
        self.seen.lock().unwrap().push(pages.clone());
        if pages.len() > self.fits {
            return Err(self.failure.clone());
        }
        let slots: Vec<String> = pages.iter().map(|page| format!("q{page}")).collect();
        let slots: Vec<&str> = slots.iter().map(String::as_str).collect();
        Ok(CompletionResponse {
            content: json!({ "taskGroups": [short_answers(&slots)] }).to_string(),
            model: "fake".into(),
            latency_ms: 1,
            usage: None,
            provider_request_id: None,
        })
    }
}

fn scans(count: u32) -> ImportInput {
    let pages = (1..=count).map(|number| page(number, "", true)).collect();
    input(AuthoredActivity::Listening, pages)
}

fn page_model(fits: usize, failure: ModelError) -> PageModel {
    PageModel { fits, failure, seen: Mutex::new(Vec::new()) }
}

#[tokio::test]
async fn scanned_pages_are_split_until_they_fit() {
    let too_big = ModelError::provider_context_exceeded("too long", 400);
    for failure in [too_big, ModelError::output_truncated()] {
        let model = page_model(2, failure);
        let papers = recognise(&model, &scans(4), &mut |_, _| {}).await.expect("papers");
        assert_eq!(ids(&papers[0]), numbered(1..=4));
        let seen = model.seen.into_inner().unwrap();
        let expected: [&[u32]; 5] = [&[1, 2, 3, 4], &[1, 2], &[2, 3, 4], &[2, 3], &[3, 4]];
        assert_eq!(seen, expected);
    }
}

#[tokio::test]
async fn overlapping_scans_do_not_request_the_same_single_page_twice() {
    let model = page_model(1, ModelError::provider_context_exceeded("too long", 400));
    let papers = recognise(&model, &scans(3), &mut |_, _| {}).await.unwrap();
    assert_eq!(ids(&papers[0]), numbered(1..=3));
    let seen = model.seen.into_inner().unwrap();
    let expected: [&[u32]; 6] = [&[1, 2, 3], &[1, 2], &[1], &[2], &[2, 3], &[3]];
    assert_eq!(seen, expected);
}

#[tokio::test]
async fn a_page_that_cannot_fit_stops_the_import_without_repeating_a_request() {
    let too_big = ModelError::provider_context_exceeded("too long", 400);
    let cases = [
        (too_big, "import.too_large"),
        (ModelError::output_truncated(), "import.answer_too_short"),
    ];
    for (failure, code) in cases {
        let model = page_model(0, failure);
        let error = recognise(&model, &scans(2), &mut |_, _| {}).await.expect_err("too big");
        assert_eq!(error.code, code);
        assert_eq!(model.seen.into_inner().unwrap(), [vec![1, 2], vec![1]]);
    }
}

#[tokio::test]
async fn a_pdf_with_two_listening_tests_is_refused_before_any_request() {
    let restarted = ["Questions 31-40", "Questions 1-10\nComplete\nthe form below."];
    let labelled = ["TEST 1\nQuestions 1-10", "TEST 2\nQuestions 1-10"];
    for texts in [restarted, labelled] {
        let pages = vec![page(1, texts[0], false), page(2, texts[1], false)];
        let model = page_model(9, ModelError::output_truncated());
        let input = input(AuthoredActivity::Listening, pages);
        let error = recognise(&model, &input, &mut |_, _| {}).await.expect_err("two tests");
        assert_eq!(error.code, "import.several_tests");
        assert!(model.seen.into_inner().unwrap().is_empty());
    }
}

fn texts(texts: &[&str]) -> Vec<ImportPage> {
    (1..).zip(texts).map(|(number, text)| page(number, text, false)).collect()
}

#[test]
fn one_listening_test_is_not_refused_for_what_follows_its_questions() {
    for after in [
        "Section 1\nYou will hear a man call. First look at questions 1 to 5.",
        "AUDIOSCRIPTS\nSection 1 Questions 1-10\nComplete the form as you listen.",
        "Tape script\nTRANSCRIPT\nQuestions 1-10 Choose the correct answer.",
        "Section 1 Questions 1-10\nMAN: So I complete the form and choose two rooms?",
        "Listening Answer Sheet\nQuestions 1-10",
        "参考答案\nQuestions 1-10\nWrite NO MORE THAN TWO WORDS",
        "Listening Test 1 Answers\nQuestions 1-10 (ONE WORD each)",
        "Answers – Listening\nQuestions 1-10 (ONE WORD each)",
        "READING PASSAGE 1\nQuestions 1-13\nComplete the notes below.",
        "SECTION 1 Questions 1-14\nRead the\ntext below and answer Questions 1-7.\nComplete the notes.",
        "答案\nQuestions 1-10 (ONE WORD each)",
        "听力答案\nQuestions 1-10 (ONE WORD each)",
        "答案解析\nQuestions 1-10 (ONE WORD each)",
        "Answers and explanations\nQuestions 1-10 (ONE WORD each)",
        "Listening Answer\nQuestions 1-10 (ONE WORD each)",
        "KEY\nQuestions 1-10 (ONE WORD each)",
        "Solutions\nQuestions 1-10 (ONE WORD each)",
    ] {
        let pages = texts(&["TEST 1\nQuestions 1-10\nComplete the form.", "Questions 31-40", after]);
        assert!(!holds_several_tests(&pages), "{after}");
    }
    // The pages after a script's title no longer repeat it.
    let script = ["Questions 31-40", "Audioscript", "Questions 1-10\nComplete the form below."];
    assert!(!holds_several_tests(&texts(&script)));
}

#[test]
fn two_listening_tests_without_headings_are_told_by_their_question_pages() {
    let first = "SECTION 1 Questions 1-10\nComplete the form below.\nWrite ONE WORD ONLY.";
    let last = "SECTION 4 Questions 31-40\nComplete the notes below.";
    let key = "Answer key\nQuestions 1-10";
    assert!(holds_several_tests(&texts(&[first, last, first, last])));
    assert!(holds_several_tests(&texts(&[first, last, key, first, last, key])));
    assert!(!holds_several_tests(&texts(&[first, last, key])));
}

#[test]
fn an_overview_of_all_parts_does_not_end_the_test() {
    let overview = "Part 1 Questions 1-10\nPart 2 Questions 11-20\nPart 4 Questions 31-40";
    let first = "Questions 1-10\nComplete the form below.";
    let last = "Questions 31-40\nComplete the notes below.";
    assert!(!holds_several_tests(&texts(&[overview, first, last])));
    assert!(holds_several_tests(&texts(&[overview, first, last, first, last])));
}

#[test]
fn a_line_that_only_mentions_answers_is_not_a_title() {
    for line in [
        "请把答案写在答题纸上",
        "选择正确答案",
        "Write your answers in boxes 1-10",
        "Answers: 14 ...... 15 ......",
        "Answers: 14 ____ 15 ____",
        "Answer",
        "Key",
        "Questions 11-15\nKEY\nQuestions 16-20",
        "Problems\nSolutions\nQuestions 36-40",
        "Question 1\n答案：B",
        "Question 1\n答案:",
        "Question 1\n参考答案：B",
        "答案见第10页",
        "参考答案见第10页",
    ] {
        assert!(answer_pages(&texts(&[line])).is_empty(), "{line}");
    }
}

#[test]
fn short_titles_count_at_the_top_of_a_page() {
    for title in ["\nKEY", "Solutions", "答案：", "Questions 31-40\n参考答案：", "Questions 1-5\n听力答案详解"] {
        assert_eq!(answer_pages(&texts(&[title])).len(), 1, "{title}");
    }
}

/// The last questions and the start of the key share page 2.
fn key_below_the_questions() -> Vec<ImportPage> {
    texts(&["Questions 1-30", "Questions 31-40\nListening Answers:\nQuestions 41-50"])
}

#[test]
fn questions_above_an_answer_title_still_count() {
    let pages = key_below_the_questions();
    let answers = answer_pages(&pages);
    assert_eq!(answers, BTreeSet::from([2]));
    let all: Vec<&ImportPage> = pages.iter().collect();
    assert_eq!(question_ranges(&all, &answers), [(1, 30), (31, 40)]);
    // A page the reply calls an answer page, without a title, asks for nothing.
    assert_eq!(question_ranges(&all, &BTreeSet::from([1, 2])), [(31, 40)]);
    let slots = numbered(1..=30);
    let slots: Vec<&str> = slots.iter().map(String::as_str).collect();
    let reply = json!({ "taskGroups": [short_answers(&slots)] });
    let papers = whole(AuthoredActivity::Listening, reply, pages);
    assert_eq!(ids(&papers[0]), numbered(1..=40));
}

/// Gives the prepared replies in order and keeps what it was asked.
struct ScriptedModel {
    replies: Mutex<VecDeque<Result<Value, ModelError>>>,
    asked: Mutex<Vec<String>>,
    /// How many pictures each request carried.
    pictures: Mutex<Vec<usize>>,
}

#[async_trait]
impl LanguageModel for ScriptedModel {
    async fn complete(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, ModelError> {
        self.asked.lock().unwrap().push(request.messages[1].content.clone());
        self.pictures.lock().unwrap().push(request.messages[1].images.len());
        let reply = self.replies.lock().unwrap().pop_front().expect("one request too many")?;
        Ok(CompletionResponse {
            content: reply.to_string(),
            model: "fake".into(),
            latency_ms: 1,
            usage: None,
            provider_request_id: None,
        })
    }
}

fn scripted(replies: Vec<Result<Value, ModelError>>) -> ScriptedModel {
    let (asked, pictures) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()));
    ScriptedModel { replies: Mutex::new(replies.into()), asked, pictures }
}

#[tokio::test]
async fn a_split_paper_asks_for_the_questions_above_the_answer_title() {
    let model = scripted(vec![
        Err(ModelError::output_truncated()),
        Ok(json!({ "taskGroups": [short_answers(&["q1"])] })),
        Ok(json!({ "taskGroups": [short_answers(&["q31"])] })),
    ]);
    let input = input(AuthoredActivity::Listening, key_below_the_questions());
    let papers = recognise(&model, &input, &mut |_, _| {}).await.expect("papers");
    assert_eq!(ids(&papers[0]), numbered(1..=40));
    let asked = model.asked.into_inner().unwrap();
    assert!(asked[1].contains("ONLY questions 1-30") && asked[2].contains("ONLY questions 31-40"));
}

#[tokio::test]
async fn a_source_page_that_also_holds_answers_keeps_its_questions() {
    let part = |slot: &str| Ok(json!({ "taskGroups": [short_answers(&[slot])] }));
    let article = json!({ "sourcePages": [1, 2], "answerPages": [2, 3], "title": "An article" });
    let model = scripted(vec![
        Err(ModelError::output_truncated()),
        Ok(json!({ "documents": [article] })),
        part("q1"),
        part("q1"),
        part("q7"),
    ]);
    let pages = texts(&["Questions 1-6", "Questions 7-13\n1 B 2 C", "Questions 14-26\n14 A"]);
    let input = input(AuthoredActivity::Reading, pages);
    recognise(&model, &input, &mut |_, _| {}).await.expect("papers");
    let asked = model.asked.into_inner().unwrap();
    assert_eq!(asked.len(), 5);
    assert!(asked[3].contains("ONLY questions 1-6") && asked[4].contains("ONLY questions 7-13"));
}

#[tokio::test]
async fn a_source_page_with_answers_goes_with_every_part_once() {
    let part = |slot: &str| Ok(json!({ "taskGroups": [short_answers(&[slot])] }));
    let article = json!({ "sourcePages": [1, 2, 3, 4], "answerPages": [4], "title": "An article" });
    let model = scripted(vec![
        Err(ModelError::output_truncated()),
        Ok(json!({ "documents": [article] })),
        Err(ModelError::output_truncated()),
        part("q1"),
        part("q2"),
        part("q3"),
    ]);
    let mut input = scans(4);
    input.activity = AuthoredActivity::Reading;
    recognise(&model, &input, &mut |_, _| {}).await.expect("papers");
    let sent = |asked: &String| -> Vec<u32> {
        let pages = asked.split("=== PAGE ").skip(1);
        pages.filter_map(|page| page.split(' ').next()?.parse().ok()).collect()
    };
    let asked: Vec<Vec<u32>> = model.asked.into_inner().unwrap().iter().map(sent).collect();
    let expected: [&[u32]; 4] = [&[1, 2, 4], &[1, 4], &[2, 4], &[2, 3, 4]];
    assert_eq!(asked[2..], expected);
}

#[tokio::test]
async fn an_article_without_a_document_stops_the_requests() {
    for empty in [json!({ "documents": [] }), json!({ "documents": [{ "document": {} }] })] {
        let article = |page: u32| json!({ "sourcePages": [page], "title": "An article" });
        let manifest = json!({ "documents": [article(1), article(2), article(3)] });
        let model = scripted(vec![Err(ModelError::output_truncated()), Ok(manifest), Ok(empty)]);
        let pages = texts(&["Questions 1-13", "Questions 14-26", "Questions 27-40"]);
        let input = input(AuthoredActivity::Reading, pages);
        let error = recognise(&model, &input, &mut |_, _| {}).await.expect_err("no document");
        assert_eq!(error.code, "import.nothing_found");
        assert_eq!(model.asked.into_inner().unwrap().len(), 3);
    }
}

#[test]
fn a_whole_reply_may_hold_empty_entries_but_not_an_empty_paper() {
    let with = |other: Value| {
        let good = json!({ "document": example(READING) });
        let reply = json!({ "documents": [other, good] });
        whole(AuthoredActivity::Reading, reply, vec![page(1, "text", false)])
    };
    let cover = json!({ "sourcePages": [9], "document": { "meta": { "language": "en" } } });
    let papers = with(cover);
    assert_eq!(papers.len(), 1);
    assert_eq!(papers[0].start_number, 14);
    for lost in [
        json!({ "document": { "meta": { "title": "The lost article" } } }),
        json!({ "document": { "meta": { "category": "P1" } } }),
        json!({ "title": "The lost article", "sourcePages": [1] }),
    ] {
        assert!(with(lost).is_empty());
    }
}

/// The runtime itself repeats failed connections, 429 and 5xx.
#[tokio::test]
async fn only_a_broken_stream_is_requested_again() {
    let cases = [
        (ModelError::classed("stream ended early", true, "stream_error"), 2),
        (ModelError::classed("malformed event", false, "stream_error"), 1),
        (ModelError::classed("connection reset", true, "transport"), 1),
        (ModelError::http_status("overloaded", true, 503), 1),
    ];
    for (failure, requests) in cases {
        let model = page_model(0, failure);
        let error = recognise(&model, &scans(2), &mut |_, _| {}).await.expect_err("offline");
        assert_eq!(error.code, "import.ai_failed");
        assert_eq!(model.seen.into_inner().unwrap().len(), requests);
    }
}

#[tokio::test]
async fn oversized_pictures_split_the_pages_and_refused_pictures_do_not() {
    let large = ModelError::http_status("image exceeds the size limit", false, 400);
    let model = page_model(1, large);
    let papers = recognise(&model, &scans(2), &mut |_, _| {}).await.expect("papers");
    assert_eq!(ids(&papers[0]), numbered(1..=2));
    let refused = ModelError::http_status("image input is not supported", false, 422);
    let model = page_model(0, refused);
    let error = recognise(&model, &scans(2), &mut |_, _| {}).await.expect_err("no images");
    assert_eq!(error.code, "import.no_images_support");
}

fn no_pictures() -> ModelError {
    ModelError::http_status("image input is not supported", false, 400)
}

/// Pages with a picture and a readable text layer.
fn pictured() -> ImportInput {
    let prose = "word ".repeat(60);
    let first = page(1, &format!("Questions 1-2\n{prose}"), true);
    let second = page(2, &format!("Questions 3-4\nLabel the map below.\n{prose}"), true);
    input(AuthoredActivity::Listening, vec![first, second])
}

#[tokio::test]
async fn refused_pictures_of_readable_pages_are_left_out_of_the_rest_of_the_import() {
    let map = json!({
        "taskType": "plan_map_label_completion",
        "responseGroups": [{ "slotIds": ["q3", "q4"] }]
    });
    let model = scripted(vec![
        Err(no_pictures()),
        Err(ModelError::output_truncated()),
        Ok(json!({ "taskGroups": [short_answers(&["q1", "q2"])] })),
        Ok(json!({ "taskGroups": [map] })),
    ]);
    let papers = recognise(&model, &pictured(), &mut |_, _| {}).await.expect("papers");
    assert_eq!(ids(&papers[0]), numbered(1..=4));
    assert!(papers[0].images.contains_key("page2"), "the learner still sees the map");
    assert_eq!(model.pictures.into_inner().unwrap(), [2, 0, 0, 0]);
    assert!(!model.asked.into_inner().unwrap()[1].contains("(image)"));
}

#[tokio::test]
async fn a_gateway_that_wants_plain_text_refuses_pictures() {
    let wants_text = || ModelError::http_status("messages[1].content must be a string", false, 400);
    let reply = json!({ "taskGroups": [short_answers(&["q1"])] });
    let model = scripted(vec![Err(wants_text()), Ok(reply)]);
    recognise(&model, &pictured(), &mut |_, _| {}).await.expect("papers");
    assert_eq!(model.pictures.into_inner().unwrap(), [2, 0]);
    let model = scripted(vec![Err(wants_text())]);
    let error = recognise(&model, &scans(2), &mut |_, _| {}).await.expect_err("scans");
    assert_eq!(error.code, "import.no_images_support");
}

#[tokio::test]
async fn a_scan_still_needs_a_model_that_takes_pictures() {
    let mut input = pictured();
    input.pages.push(page(3, "", true));
    let model = scripted(vec![Err(no_pictures())]);
    let error = recognise(&model, &input, &mut |_, _| {}).await.expect_err("a scan");
    assert_eq!(error.code, "import.no_images_support");
}

#[tokio::test]
async fn a_request_is_repeated_once_for_the_stream_and_once_without_pictures() {
    let broken = || ModelError::classed("stream ended early", true, "stream_error");
    let model = scripted(vec![Err(broken()), Err(no_pictures()), Err(broken())]);
    let error = recognise(&model, &pictured(), &mut |_, _| {}).await.expect_err("offline");
    assert_eq!(error.code, "import.ai_failed");
    assert_eq!(model.pictures.into_inner().unwrap(), [2, 2, 0]);
}
