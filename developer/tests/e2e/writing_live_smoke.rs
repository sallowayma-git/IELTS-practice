//! Manual native smoke probe. Install under developer/tests/e2e and import it
//! as a #[cfg(test)] child of src-tauri/src/commands/writing.rs with #[path].
//! No test is run by default.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::Instant;

use async_trait::async_trait;
use ielts_application::{
    CompletionRequest, CompletionResponse, EvaluationBackend, EventSink, LanguageModel, ModelError,
    WritingEvaluationService,
};
use ielts_db::{
    ai_secret_ref_for_config, get_setting, list_ai_configs, open_connection, put_secret_ref,
    save_writing_draft, set_default_ai_config, submit_writing_attempt, upsert_ai_config,
    upsert_setting, DbOpenOptions, EvaluationEvent, PreparedEvaluation, StartEvaluationCommand,
    NS_AI,
};
use ielts_domain::domain::{Activity, AttemptMode, WritingTaskType};
use ielts_domain::dto::{SaveDraftCommand, SubmitAttemptCommand};
use serde::{Deserialize, Serialize};

use super::load_writing_runtime;
use crate::ai::{load_provider_config, AiRuntime};
use crate::app::application_store::ApplicationStore;
use crate::app::state::{test_support::test_paths, AppDb, AppPaths, AppVault};
use crate::commands::enrichment::BundledDictionaryState;

const CASES: [(&str, &str, WritingTaskType, bool); 4] = [
    (
        "task2-band6",
        "writing_task2_band6.json",
        WritingTaskType::Task2,
        false,
    ),
    (
        "task2-smoke",
        "writing_task2_smoke.json",
        WritingTaskType::Task2,
        false,
    ),
    (
        "task1-facts",
        "writing_task1_smoke.json",
        WritingTaskType::Task1,
        true,
    ),
    (
        "task1-no-facts",
        "writing_task1_smoke_no_facts.json",
        WritingTaskType::Task1,
        false,
    ),
];

#[derive(Deserialize)]
struct Fixture {
    prompt: String,
    essay: String,
    chart_facts: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct VaultMetadata {
    version: u32,
    entries: HashMap<String, VaultReference>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct VaultReference {
    ref_id: String,
    updated_at: String,
}

struct DiscardEvents;

impl EventSink for DiscardEvents {
    fn emit(&self, _: EvaluationEvent) {}
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Score,
    Review,
    Lexical,
}

impl Phase {
    fn from_request(request: &CompletionRequest) -> Self {
        let system = request
            .messages
            .first()
            .expect("Writing completion always has a system message");
        let text = &system.content;
        if text.starts_with("You build vocabulary study cards") {
            Self::Lexical
        } else if text.starts_with("You are an IELTS writing tutor.") {
            Self::Review
        } else if text.contains("Output contract (overrides any format instructions above):") {
            Self::Score
        } else {
            panic!("Unexpected Writing completion phase; request was not sent");
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CallTiming {
    phase: Phase,
    offset_micros: u128,
    duration_micros: u128,
    success: bool,
}

impl CallTiming {
    fn overlaps(&self, other: &Self) -> bool {
        self.offset_micros < other.offset_micros + other.duration_micros
            && other.offset_micros < self.offset_micros + self.duration_micros
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReviewAnchors {
    suggested: usize,
    located: usize,
}

fn review_anchors(response: &str, essay: &str) -> Option<ReviewAnchors> {
    let response = response.trim();
    let json = response
        .strip_prefix("```json")
        .or_else(|| response.strip_prefix("```"))
        .and_then(|fenced| fenced.trim().strip_suffix("```"))
        .unwrap_or(response);
    let reply: serde_json::Value = serde_json::from_str(json).ok()?;
    let rows = reply.get("feedback")?.get("annotations")?.as_array()?;
    let located = rows
        .iter()
        .filter(|row| {
            let Some(quote) = row.get("quote").and_then(|quote| quote.as_str()) else {
                return false;
            };
            let occurrence = match row.get("occurrence") {
                None | Some(serde_json::Value::Null) => 1,
                Some(value) => match value.as_u64().and_then(|value| usize::try_from(value).ok()) {
                    Some(value) => value,
                    None => return false,
                },
            };
            ielts_application::writing_anchor::locate(essay, quote, occurrence).is_some()
        })
        .count();
    Some(ReviewAnchors {
        suggested: rows.len(),
        located,
    })
}

struct CallTrace {
    started: Instant,
    calls: Mutex<Vec<CallTiming>>,
    access_rejected: AtomicBool,
    chart_prompt_mismatch: AtomicBool,
    review_anchors: Mutex<Option<ReviewAnchors>>,
}

impl CallTrace {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            calls: Mutex::new(Vec::new()),
            access_rejected: AtomicBool::new(false),
            chart_prompt_mismatch: AtomicBool::new(false),
            review_anchors: Mutex::new(None),
        }
    }

    fn write_report(&self, path: &Path) -> bool {
        let mut calls = self.calls.lock().expect("read Writing call timings");
        calls.sort_by_key(|call| call.offset_micros);
        let count = |phase| calls.iter().filter(|call| call.phase == phase).count();
        let (score, review, lexical) = (
            count(Phase::Score),
            count(Phase::Review),
            count(Phase::Lexical),
        );
        let score_lexical_overlap =
            calls
                .iter()
                .filter(|call| call.phase == Phase::Score)
                .any(|sample| {
                    calls
                        .iter()
                        .any(|call| call.phase == Phase::Lexical && sample.overlaps(call))
                });
        let budgets_met = (2..=3).contains(&score) && review == 1 && lexical == 1;
        let report = serde_json::json!({
            "scoreCount": score,
            "reviewCount": review,
            "lexicalCount": lexical,
            "scoreLexicalOverlap": score_lexical_overlap,
            "budgetsMet": budgets_met,
            "accessRejected": self.access_rejected.load(Ordering::Acquire),
            "calls": &*calls,
            "chartPromptMatches": !self.chart_prompt_mismatch.load(Ordering::Acquire),
            "reviewAnchors": &*self.review_anchors.lock().expect("read anchor counts"),
        });
        write_json(path, &report);
        budgets_met && score_lexical_overlap && !self.chart_prompt_mismatch.load(Ordering::Acquire)
    }
}

struct TimedWritingModel {
    runtime: AiRuntime,
    trace: Arc<CallTrace>,
    task_type: Option<WritingTaskType>,
    chart_facts: Option<String>,
    essay: String,
}

#[async_trait]
impl LanguageModel for TimedWritingModel {
    async fn complete(&self, request: CompletionRequest) -> Result<CompletionResponse, ModelError> {
        let phase = Phase::from_request(&request);
        if self.trace.access_rejected.load(Ordering::Acquire) {
            return Err(ModelError::new(
                "Writing provider access was already rejected",
                false,
            ));
        }
        if self.task_type == Some(WritingTaskType::Task1) {
            let user = request
                .messages
                .get(1)
                .map(|message| message.content.as_str())
                .unwrap_or("");
            let chart_matches = match &self.chart_facts {
                Some(facts) => user.contains(facts),
                None if phase == Phase::Lexical => !user.contains("\nChart facts:"),
                None => user.contains("Chart facts: not provided. Do not judge data accuracy"),
            };
            if !chart_matches {
                self.trace
                    .chart_prompt_mismatch
                    .store(true, Ordering::Release);
                return Err(ModelError::new(
                    "Writing chart data did not match the fixture",
                    false,
                ));
            }
        }
        let start = Instant::now();
        let result = self.runtime.complete(request).await;
        let duration_micros = start.elapsed().as_micros();
        if phase == Phase::Review {
            *self
                .trace
                .review_anchors
                .lock()
                .expect("store anchor counts") = result
                .as_ref()
                .ok()
                .and_then(|reply| review_anchors(&reply.content, &self.essay));
        }
        if result.as_ref().is_err_and(|error| {
            matches!(error.status, Some(401 | 402 | 403 | 404))
                || (error.status == Some(429) && !error.retryable)
        }) {
            self.trace.access_rejected.store(true, Ordering::Release);
        }
        self.trace
            .calls
            .lock()
            .expect("store Writing call timing")
            .push(CallTiming {
                phase,
                offset_micros: start.duration_since(self.trace.started).as_micros(),
                duration_micros,
                success: result.is_ok(),
            });
        result
    }

    fn identity(&self) -> (&str, &str) {
        self.runtime.identity()
    }
}

fn write_json(path: &Path, data: &impl Serialize) {
    let file = File::create(path).expect("create a local Writing report");
    serde_json::to_writer_pretty(file, data).expect("write the Writing report");
}

#[tokio::test]
#[ignore = "uses the default installed Writing AI config and incurs provider usage"]
async fn writing_live_smoke() {
    assert_eq!(
        std::env::var("IELTS_WRITING_LIVE_PROBE").as_deref().ok(),
        Some("1"),
        "To authorize the four live evaluations, set IELTS_WRITING_LIVE_PROBE=1."
    );

    let tauri = Path::new(env!("CARGO_MANIFEST_DIR"));
    let e2e = tauri.join("../developer/tests/e2e");
    let dictionary_state =
        BundledDictionaryState::new(tauri.join("../assets/wordlists/ecdict_reading.bundle.js"));
    let dictionary = dictionary_state
        .get()
        .expect("load the committed bundled ECDICT");
    let fixtures = read_fixtures(&e2e.join("fixtures"));
    let sandbox = tempfile::tempdir().expect("create a private temporary test directory");
    let paths = test_paths(sandbox.path());
    let db = AppDb::open(&paths).expect("initialize the sandbox database");
    copy_default_provider(&AppPaths::discover(), &paths, &db);

    let vault = AppVault::open(&paths).expect("open sandbox metadata");
    let config = load_provider_config(&db, &vault).unwrap_or_else(|_| {
        panic!("the default profile has no readable local Writing AI credential")
    });
    let store = ApplicationStore::new(&db);
    let events = DiscardEvents;
    let mut prepared = Vec::with_capacity(CASES.len());
    for ((name, _, task, _), fixture) in CASES.into_iter().zip(fixtures) {
        let cmd = seed_attempt(&db, name, task, &fixture);
        let outcome =
            WritingEvaluationService::start(&store, &cmd, &config.provider, &config.model, &events)
                .unwrap_or_else(|_| panic!("{name}: could not prepare evaluation"));
        let pending = outcome
            .pending
            .expect("fresh sandbox must have pending work");
        assert_snapshot(name, &pending, &fixture, task);
        prepared.push((name, pending));
    }

    let report_dir = e2e
        .join("reports")
        .join(format!("writing-live-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&report_dir).expect("create an isolated report directory");
    println!("Writing live reports: {}", report_dir.display());

    let mut timing_failures = Vec::new();
    let mut partial_results = Vec::new();
    for (name, pending) in prepared {
        let runtime = load_writing_runtime(&db, &vault, config.clone())
            .unwrap_or_else(|_| panic!("{name}: cannot initialize the default Writing runtime"));
        let trace = Arc::new(CallTrace::new());
        let model = TimedWritingModel {
            runtime,
            trace: Arc::clone(&trace),
            task_type: pending.task_type,
            chart_facts: pending.chart_facts.clone(),
            essay: pending.essay.clone(),
        };
        let result = WritingEvaluationService::execute(
            &store,
            pending,
            EvaluationBackend::Language(model),
            Some(dictionary),
            &events,
        )
        .await;
        if !trace.write_report(&report_dir.join(format!("{name}-calls.json"))) {
            timing_failures.push(name);
        }

        let result =
            result.unwrap_or_else(|_| panic!("{name}: production evaluation could not finish"));
        // Keep the canonical evaluation and omit raw provider error text.
        let mut evaluation = result.evaluation;
        evaluation.error = None;
        if let Some(degradation) = &mut evaluation.degradation {
            degradation.reason = "The Writing evaluation returned a degraded result.".into();
        }
        write_json(&report_dir.join(format!("{name}.json")), &evaluation);

        assert!(
            !trace.access_rejected.load(Ordering::Acquire),
            "{name}: provider access rejected; remaining cases were skipped"
        );
        assert!(
            evaluation.score.is_some(),
            "{name}: scoring failed; remaining cases were skipped"
        );
        if evaluation.degradation.is_some()
            || evaluation.feedback.is_none()
            || evaluation.lexical.is_none()
        {
            partial_results.push(name);
        }
    }
    assert!(
        timing_failures.is_empty() && partial_results.is_empty(),
        "All four reports captured. Timing/budget failures: {timing_failures:?}; partial results: {partial_results:?}"
    );
}

fn read_fixtures(dir: &Path) -> Vec<Fixture> {
    let fixtures: Vec<Fixture> = CASES
        .iter()
        .map(|(name, filename, _, facts_expected)| {
            let file = File::open(dir.join(filename))
                .unwrap_or_else(|_| panic!("{name}: unable to read the fixed fixture"));
            let fixture: Fixture = serde_json::from_reader(BufReader::new(file))
                .unwrap_or_else(|_| panic!("{name}: invalid fixture JSON"));
            assert!(
                !fixture.prompt.is_empty() && !fixture.essay.is_empty(),
                "{name}: empty input"
            );
            assert_eq!(
                fixture
                    .chart_facts
                    .as_deref()
                    .is_some_and(|facts| !facts.trim().is_empty()),
                *facts_expected,
                "{name}: chart facts do not match the scenario"
            );
            fixture
        })
        .collect();
    assert_eq!(fixtures[2].essay, fixtures[3].essay);
    assert_eq!(fixtures[2].prompt, fixtures[3].prompt);
    fixtures
}

fn copy_default_provider(source: &AppPaths, target: &AppPaths, db: &AppDb) {
    let conn = open_connection(&DbOpenOptions::read_only(source.v2_db_path()))
        .unwrap_or_else(|_| panic!("unable to open the installed profile database read-only"));
    let snapshot = conn
        .unchecked_transaction()
        .expect("open read-only settings snapshot");
    let config = list_ai_configs(&snapshot)
        .unwrap_or_else(|_| panic!("unable to read installed AI settings"))
        .into_iter()
        .find(|config| config.is_default && config.is_enabled && config.has_secret)
        .expect("the installed profile must have an enabled default AI provider");
    let reference = ai_secret_ref_for_config(&snapshot, &config.id)
        .unwrap_or_else(|_| panic!("unable to read installed AI credential reference"))
        .expect("the default provider needs an OS credential reference");
    let timeout = get_setting(&snapshot, NS_AI, "timeoutSeconds")
        .unwrap_or_else(|_| panic!("unable to read installed AI timeout"))
        .and_then(|entry| entry.value.as_u64());
    drop(snapshot);
    drop(conn);

    let file = File::open(source.vault_path())
        .unwrap_or_else(|_| panic!("unable to read the installed vault metadata"));
    let metadata: VaultMetadata = serde_json::from_reader(BufReader::new(file))
        .unwrap_or_else(|_| panic!("the installed vault must use metadata-only entries"));
    assert_eq!(
        metadata.version, 2,
        "only version-2 vault metadata is supported"
    );
    let mut entries = metadata.entries;
    let entry = entries
        .remove_entry(&reference.name)
        .filter(|(_, entry)| entry.ref_id == reference.ref_id)
        .expect("the installed vault and SQLite must agree on the default reference");

    let target_vault: PathBuf = target.vault_path();
    fs::create_dir_all(target_vault.parent().expect("sandbox vault parent"))
        .expect("create sandbox metadata directory");
    let target_metadata = VaultMetadata {
        version: 2,
        entries: HashMap::from([entry]),
    };
    let file = File::create(target_vault).expect("create sandbox metadata file");
    serde_json::to_writer(file, &target_metadata).expect("write filtered sandbox metadata");

    db.with_conn(|conn| {
        upsert_ai_config(conn, &config)?;
        put_secret_ref(conn, &reference.name, &reference.ref_id)?;
        if let Some(timeout) = timeout {
            upsert_setting(
                conn,
                NS_AI,
                "timeoutSeconds",
                &serde_json::Value::from(timeout),
            )?;
        }
        set_default_ai_config(conn, Some(&config))
    })
    .unwrap_or_else(|_| panic!("cannot seed the sandbox with the default provider settings"));
}

fn seed_attempt(
    db: &AppDb,
    name: &str,
    task: WritingTaskType,
    fixture: &Fixture,
) -> StartEvaluationCommand {
    let attempt_id = format!("writing-live-{name}");
    db.with_conn(|conn| {
        save_writing_draft(
            conn,
            &SaveDraftCommand {
                duration_ms: None,
                attempt_id: attempt_id.clone(),
                idempotency_key: format!("{attempt_id}-draft"),
                activity: Activity::Writing,
                mode: AttemptMode::Freeform,
                asset_id: None,
                content_text: Some(fixture.essay.clone()),
                prompt_snapshot: Some(fixture.prompt.clone()),
                chart_facts: fixture.chart_facts.clone(),
                task_type: Some(task),
            },
        )?;
        submit_writing_attempt(
            conn,
            &SubmitAttemptCommand {
                attempt_id: attempt_id.clone(),
                idempotency_key: format!("{attempt_id}-submit"),
            },
        )
    })
    .unwrap_or_else(|_| panic!("{name}: could not save and submit the fixture"));
    StartEvaluationCommand {
        attempt_id: attempt_id.clone(),
        idempotency_key: format!("{attempt_id}-evaluate"),
        task_type: None,
        retry_of: None,
    }
}

fn assert_snapshot(
    name: &str,
    pending: &PreparedEvaluation,
    fixture: &Fixture,
    task: WritingTaskType,
) {
    assert_eq!(
        pending.essay, fixture.essay,
        "{name}: essay changed before scoring"
    );
    assert_eq!(
        pending.prompt.as_deref(),
        Some(fixture.prompt.as_str()),
        "{name}: the snapshotted prompt changed"
    );
    assert_eq!(
        pending.chart_facts, fixture.chart_facts,
        "{name}: chart facts changed"
    );
    assert_eq!(pending.task_type, Some(task), "{name}: task type changed");
}
