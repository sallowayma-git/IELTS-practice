#[tokio::test]
async fn task1_data_ceiling_requires_authoritative_chart_facts() {
    let chart = "Cars: 20% in 2000, 40% in 2020.\nBuses: 60% in 2000, 45% in 2020.";
    for (facts, accuracy, expected_band) in [
        (None, "major_errors", 7.0),
        (Some(chart), "accurate", 7.0),
        (Some(chart), "minor_errors", 7.0),
        (Some(chart), "unknown", 7.0),
        (Some(chart), "major_errors", 5.0),
    ] {
        let mut prepared = long_essay();
        prepared.task_type = Some(WritingTaskType::Task1);
        prepared.chart_facts = facts.map(str::to_string);
        let mut reply: serde_json::Value =
            serde_json::from_str(&diagnosed_task1_reply([7.0; 4], true)).unwrap();
        reply["checks"]["dataAccuracy"] = accuracy.into();
        let reply = reply.to_string();
        let model = ScriptedModel::new(vec![Ok(reply.clone()), Ok(reply), Ok(review_json())]);

        let output = evaluate_language_model(&model, &prepared, &|| false)
            .await
            .unwrap();

        assert_eq!(criteria(&output.score), [expected_band, 7.0, 7.0, 7.0]);
        let diagnosis = output.diagnosis.unwrap();
        if expected_band == 5.0 {
            assert_eq!(diagnosis.ceilings, [DATA_INACCURATE.reason]);
            assert!(diagnosis.rationale.unwrap()["task_achievement"]
                .as_str()
                .unwrap()
                .contains(DATA_INACCURATE.reason));
        } else {
            assert!(diagnosis.ceilings.is_empty());
        }
        let requests = model.requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        let expected_message = match facts {
            Some(chart) => format!("Chart facts (authoritative; judge data accuracy only against these):\n{chart}"),
            None => "Chart facts: not provided. Do not judge data accuracy or invent figures; judge the overview only by internal consistency.".into(),
        };
        for request in requests.iter() {
            assert!(request.messages[1].content.contains(&expected_message));
        }
    }
}
