#[test]
fn gemini_and_pre_protocol_settings_restore_together() {
    use ielts_domain::dto::WireProtocol;
    let dir = tempdir().unwrap();
    let source = open_v2(dir.path().join("source.db"));
    let legacy: serde_json::Value = serde_json::from_str(include_str!(
        "../fixtures/legacy-provider-configs.json"
    )).unwrap();
    source.execute(
        "INSERT INTO settings(namespace,key,value_json,updated_at) VALUES ('ai','config:legacy-openai',?1,'2026-01-01T00:00:00Z')",
        [legacy["persistedBeforeProtocols"].to_string()],
    ).unwrap();
    let mut config = list_ai_configs(&source).unwrap().pop().unwrap();
    assert_eq!(config.protocol, WireProtocol::OpenAiChat);
    config.id = "native".into();
    config.provider = "gemini".into();
    config.protocol = WireProtocol::Gemini;
    config.default_model = "gemini-4-neon".into();
    config.base_url = "https://generativelanguage.googleapis.com/v1beta".into();
    upsert_ai_config(&source, &config).unwrap();
    let package = create_backup_package(&source, "gemini").unwrap();
    let target = open_v2(dir.path().join("target.db"));
    let report = import_backup(&target, &package, false).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    let configs = list_ai_configs(&target).unwrap();
    assert_eq!(configs.len(), 2);
    assert!(configs.contains(&config));
    assert!(configs.iter().any(|c| c.id == "legacy-openai" && c.protocol == WireProtocol::OpenAiChat));
}
