#[test]
fn writing_progress_throttles_sse_and_keeps_work_counts_independent() {
    let store = FakeWritingStore::fresh();
    let sink = RecordingSink::default();
    let prepared = prepared_evaluation(None);
    let reporter = ProgressReporter::new(&store, &sink, &prepared);
    reporter.record(ProgressChange::Stage(EvaluationStage::Scoring));
    reporter.record(ProgressChange::Receiving);
    reporter.record(ProgressChange::Receiving);
    reporter.record(ProgressChange::Settled);
    reporter.record(ProgressChange::Stage(EvaluationStage::Reviewing));
    reporter.record(ProgressChange::Receiving);
    reporter.record(ProgressChange::ReviewSettled);

    let events = sink.0.lock().unwrap();
    assert_eq!(events.len(), 6);
    assert_eq!(events[0].payload["activity"], "waiting");
    assert_eq!(events[1].payload["received"], 1);
    assert_eq!(events[1].payload["completed"], 0);
    assert_eq!(events[2].payload["activity"], "receiving");
    assert_eq!(events[2].payload["received"], 2);
    assert_eq!(events[2].payload["completed"], 1);
    assert_eq!(events[3].payload["activity"], "waiting");
    assert_eq!(events[3].payload["reviewCompleted"], 0);
    assert_eq!(events[4].payload["received"], 1);
    assert_eq!(events[5].payload["reviewCompleted"], 1);
    assert_eq!(events[5].payload["completed"], 2);
    assert!(events
        .iter()
        .all(|event| event.payload["total"] == events[0].payload["total"]));
}
