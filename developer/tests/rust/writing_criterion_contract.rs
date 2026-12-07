use std::collections::{BTreeMap, BTreeSet};

use crate::dto::{Criterion, WritingIssueKind};

#[test]
fn writing_criterion_projection_matches_rust_for_every_generated_wire_key() {
    let js = include_str!("../../../apps/writing-vue/src/modules/writing/criterion-map.js");
    let export = js
        .split_once("WRITING_ISSUE_CRITERIA = Object.freeze(")
        .and_then(|(_, projection)| projection.split_once("})"))
        .expect("criterion module must export a frozen JSON-compatible object");
    let projection = format!("{}}}", export.0);
    let mapping: BTreeMap<String, Option<Criterion>> = serde_json::from_str(&projection).unwrap();
    let types = include_str!("../../../apps/writing-vue/src/types/generated/WritingIssueKind.ts");
    let keys = types
        .split_once("export type WritingIssueKind =")
        .unwrap()
        .1
        .split('"')
        .skip(1)
        .step_by(2)
        .collect::<BTreeSet<_>>();
    assert_eq!(mapping.keys().map(String::as_str).collect::<BTreeSet<_>>(), keys);
    for (wire_key, criterion) in mapping {
        let kind: WritingIssueKind = serde_json::from_value(serde_json::Value::String(wire_key.clone())).unwrap();
        assert_eq!(criterion, kind.criterion(), "{wire_key}");
    }
}
