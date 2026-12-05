use super::*;

fn candidate(text: &str) -> Chunk {
    Chunk {
        text: text.to_owned(),
        gloss: "释义".to_owned(),
        example: format!("Communities can {text} through local services."),
        example_zh: "例句翻译。".to_owned(),
    }
}

fn theme(key: &str, category: &str, phrases: &[&str]) -> Theme {
    Theme {
        key: key.to_owned(),
        category: category.to_owned(),
        label_zh: "主题".to_owned(),
        label_en: key.to_owned(),
        chunks: phrases.iter().map(|phrase| candidate(phrase)).collect(),
    }
}

#[test]
fn matches_possessive_and_dictionary_inflection_at_original_utf16_offsets() {
    let dictionary = BundledDictionary::from_bundle_js(
        r#"const DATA = { entries: [{"w":"broaden","t":"拓宽","x":"3:broadens"}] };"#,
    )
    .unwrap();
    let mut lemmas = Lemmas {
        dictionary: Some(&dictionary),
        cache: HashMap::new(),
    };
    let phrase = lemmas.phrase("broaden one’s horizons");
    let original = "🧭 Travel broadens\n their horizons.";
    let essay = Essay::new(original, &mut lemmas);
    let range = essay.locate(&phrase).unwrap();
    assert_eq!(
        (range.0, range.1),
        (
            10,
            u32::try_from(original.encode_utf16().count() - 1).unwrap()
        )
    );
    let taken = original
        .encode_utf16()
        .skip(range.0 as usize)
        .take((range.1 - range.0) as usize)
        .collect::<Vec<_>>();
    assert_eq!(
        String::from_utf16(&taken).unwrap(),
        "broadens\n their horizons"
    );

    let wrapped = "Broaden\r\n their horizons";
    assert_eq!(
        Essay::new(wrapped, &mut lemmas).locate(&phrase),
        Some((0, wrapped.len() as u32))
    );

    for text in [
        "rebroaden their horizons",
        "broaden. Their horizons",
        "broaden! Their horizons",
        "broaden? Their horizons",
        "broaden, their horizons",
        "broaden\n\n their horizons",
        "broaden\r\n \t\r\n their horizons",
        "broaden\u{2029}their horizons",
        "broaden the horizons",
    ] {
        assert_eq!(
            Essay::new(text, &mut lemmas).locate(&phrase),
            None,
            "{text}"
        );
    }
}

#[test]
fn category_beats_one_hit_and_unknown_ai_merges_after_used_without_duplicates() {
    let bank = TopicBank {
        version: 1,
        themes: vec![
            theme(
                "individual_hit",
                "education",
                &["collect local feedback", "share teaching resources"],
            ),
            theme(
                "category_first",
                "CULTURE",
                &[
                    "restore old buildings",
                    "preserve cultural heritage",
                    "protect cultural sites",
                ],
            ),
            theme(
                "same_category",
                "culture",
                &["restore large paintings", "open local galleries"],
            ),
            theme(
                "other",
                "society",
                &["promote social equality", "expand neighbourhood services"],
            ),
        ],
    };
    let drafts = vec![
        AiTopic {
            key: "unknown".to_owned(),
            chunks: vec![
                candidate("  PRESERVE   cultural heritage "),
                candidate("share teaching resources"),
                candidate("fund specialist training"),
                candidate("stage seasonal performances"),
                candidate("publish accessible guides"),
                candidate("host open workshops"),
            ],
        },
        AiTopic {
            key: "other".to_owned(),
            chunks: vec![candidate("support vulnerable neighbours")],
        },
        AiTopic {
            key: "individual_hit".to_owned(),
            chunks: vec![candidate("offer subsidised tuition")],
        },
    ];
    let groups = bank.groups(
        "Councils restore old buildings and collect local feedback.",
        Some("culture"),
        None,
        drafts,
    );
    assert_eq!(
        groups
            .iter()
            .map(|group| group.key.as_str())
            .collect::<Vec<_>>(),
        ["category_first", "same_category", "individual_hit", "other"]
    );
    assert_eq!(
        groups[0]
            .chunks
            .iter()
            .map(|chunk| chunk.text.as_str())
            .collect::<Vec<_>>(),
        [
            "restore old buildings",
            "fund specialist training",
            "stage seasonal performances",
            "publish accessible guides",
            "preserve cultural heritage",
            "protect cultural sites",
        ]
    );
    assert_eq!(groups[0].chunks[0].origin, ChunkOrigin::Bank);
    assert!(groups[0].chunks[0].used.is_some());
    assert_eq!(groups[0].chunks[1].origin, ChunkOrigin::Ai);
    assert_eq!(groups[0].chunks[1].used, None);
    assert!(groups[2]
        .chunks
        .iter()
        .all(|chunk| chunk.origin == ChunkOrigin::Bank));
    assert_eq!(groups[3].chunks[0].origin, ChunkOrigin::Ai);

    let category_ranked = bank.groups(
        "Councils collect local feedback.",
        Some("culture"),
        None,
        Vec::new(),
    );
    assert_eq!(category_ranked[0].key, "category_first");
    assert_eq!(category_ranked[1].key, "same_category");
}

#[test]
fn bundled_fallback_preserves_bank_order_and_has_no_ai_output() {
    let bank = bundled_bank().unwrap();
    let first_keys = bank
        .available_themes()
        .map(|(key, _)| key)
        .take(2)
        .collect::<Vec<_>>();
    let output = run_bank_only("No overlap!", None, None);
    assert_eq!(output.source, LexicalSource::BankOnly);
    assert!(output.synonyms.is_empty());
    assert!(output.upgrades.is_empty());
    assert_eq!(
        output
            .topics
            .iter()
            .map(|group| group.key.as_str())
            .collect::<Vec<_>>(),
        first_keys
    );
    assert!(output
        .topics
        .iter()
        .all(|group| group.chunks.len() == MAX_CHUNKS));
}
