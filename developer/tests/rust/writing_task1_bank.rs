use super::*;

#[test]
fn detects_authoritative_chart_facts_and_supported_prompt_types() {
    assert_eq!(
        detect_chart_type(Some("A line graph."), Some("Table: commute\nMap")),
        ChartType::Table
    );
    assert_eq!(
        detect_chart_type(Some("These BAR CHARTS show the data."), None),
        ChartType::Bar
    );
    assert_eq!(
        detect_chart_type(Some("The pie chart shows sales."), None),
        ChartType::Pie
    );
    assert_eq!(
        detect_chart_type(Some("The maps show changes."), Some("Diagram: town")),
        ChartType::Map
    );
    assert_eq!(
        detect_chart_type(Some("The diagram shows the process."), None),
        ChartType::Process
    );
    assert_eq!(
        detect_chart_type(Some("A line graph and a bar chart."), None),
        ChartType::Mixed
    );
    assert_eq!(
        detect_chart_type(Some("A stable budget."), None),
        ChartType::Mixed
    );
}

#[test]
fn uses_exact_surface_forms_and_utf16_ranges() {
    let essay = "🧪 Sales rose  steadily. Buses accounted for 9%. Sales rose again.";
    let selected = select(essay, Some("Line graph"), None, None);
    assert_eq!(selected.group.chunks.len(), CHUNK_LIMIT);
    assert_eq!(selected.group.chunks[0].text, "rose steadily");
    assert_eq!(selected.group.chunks[0].used, Some((9, 23)));
    assert_eq!(selected.synonyms.len(), 2);
    assert_eq!(
        (selected.synonyms[0].start, selected.synonyms[0].end),
        (9, 13)
    );
    assert_eq!(selected.synonyms[0].alternatives[0], "increased");
    assert_eq!(selected.synonyms[1].term, "accounted for");
    assert_eq!(selected.synonyms[1].alternatives[0], "made up");
}

#[test]
fn projects_known_ecd_forms_but_skips_ambiguous_ones() {
    assert_eq!(inflection_of("p:rose/d:risen/i:rising", "risen"), Some("d"));
    assert_eq!(inflection_of("p:increased/d:increased", "increased"), None);
}

#[test]
fn uses_dictionary_forms_for_unauthored_inflections_without_mixing_tenses() {
    let dictionary = BundledDictionary::from_bundle_js(
        r#"const dictionary = { entries: [
            {"w":"rise","t":"上升","x":"p:rose/d:risen/i:rising"},
            {"w":"increase","t":"增加","x":"p:increased/d:increased"},
            {"w":"climb","t":"攀升","x":"p:climbed/d:climbed"},
            {"w":"grow","t":"增长","x":"p:grew/d:grown"}
        ] };"#,
    )
    .unwrap();
    let selection = select(
        "The total has risen.",
        Some("A line graph"),
        None,
        Some(&dictionary),
    );
    assert_eq!(selection.synonyms.len(), 1);
    assert_eq!(selection.synonyms[0].term, "risen");
    assert_eq!(
        selection.synonyms[0].alternatives,
        ["increased", "climbed", "grown"]
    );
}

#[test]
fn avoids_intransitive_synonyms_where_a_trend_verb_takes_an_object() {
    let synonyms = |essay| select(essay, Some("Line graph"), None, None).synonyms;
    assert!(synonyms("The new plant increased electricity output.").is_empty());
    assert!(synonyms("The reform decreased the cost of electricity.").is_empty());
    assert!(synonyms("The plant increased monthly output.").is_empty());

    let up = synonyms("Output increased from 20 to 30.");
    assert_eq!(up[0].term, "increased");
    assert!(up[0]
        .alternatives
        .iter()
        .any(|alternative| alternative == "rose"));

    let down = synonyms("Output decreased sharply.");
    assert_eq!(down[0].term, "decreased");
    assert!(down[0]
        .alternatives
        .iter()
        .any(|alternative| alternative == "fell"));

    let standalone = synonyms("Output increased.");
    assert_eq!(standalone[0].term, "increased");
}
