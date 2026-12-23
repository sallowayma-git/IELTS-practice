//! IeltsAuthoringIRV2 content nodes -> the authored format's text and blocks.
//! Unknown node types keep their text.

use std::collections::BTreeMap;

use ielts_domain::authored::Block;
use regex::Regex;
use serde_json::Value;

/// Model slot id -> question id.
pub(super) type Blanks = BTreeMap<String, String>;

const CHILD_KEYS: [&str; 6] = ["children", "items", "rows", "cells", "steps", "content"];

pub(super) fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

pub(super) fn kind(node: &Value) -> &str {
    node["type"].as_str().unwrap_or("")
}

fn children(node: &Value) -> &Value {
    CHILD_KEYS
        .iter()
        .map(|key| &node[*key])
        .find(|value| value.is_array())
        .unwrap_or(&Value::Null)
}

pub(super) fn node_text(node: &Value, blanks: &Blanks) -> String {
    match node {
        Value::String(text) => text.clone(),
        Value::Array(_) => join(node, blanks),
        _ => match (kind(node), node["text"].as_str()) {
            ("answer_slot", _) => blank(node, blanks),
            ("hard_break", _) => "\n".into(),
            (_, Some(text)) => marked(text, &node["marks"]),
            _ => join(children(node), blanks),
        },
    }
}

fn blank(node: &Value, blanks: &Blanks) -> String {
    node["slotId"]
        .as_str()
        .and_then(|slot| blanks.get(slot))
        .map(|question| format!("[[{question}]]"))
        .unwrap_or_else(|| "______".into())
}

fn join(nodes: &Value, blanks: &Blanks) -> String {
    let mut out = String::new();
    for node in items(nodes) {
        let text = node_text(node, blanks);
        let block = matches!(
            kind(node),
            "paragraph" | "heading" | "list_item" | "table_row" | "table_cell" | "flow_step"
        );
        if block && !out.is_empty() && !text.is_empty() {
            out.push(' ');
        }
        out.push_str(&text);
    }
    out
}

fn marked(text: &str, marks: &Value) -> String {
    let core = text.trim();
    if core.is_empty() {
        return text.to_string();
    }
    let has = |name: &str| items(marks).any(|mark| mark == name);
    let mut wrapped = core.to_string();
    if has("italic") {
        wrapped = format!("*{wrapped}*");
    }
    if has("bold") {
        wrapped = format!("**{wrapped}**");
    }
    text.replacen(core, &wrapped, 1)
}

/// One line per top-level node.
pub(super) fn lines(nodes: &Value, blanks: &Blanks) -> String {
    items(nodes)
        .map(|node| node_text(node, blanks).trim().to_string())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Drops a leading "Questions 14-20": the exam page prints its own heading.
/// Text that goes on in lower case ("Questions 1-6 are based on") needs it.
pub(super) fn without_range_label(text: &str) -> String {
    let Ok(label) = Regex::new(
        r"(?i)^(\*{0,3})questions?\s+\d{1,3}(?:\s*(?:-|–|—|to|and|&)\s*\d{1,3})?\b[:.]?(\*{0,3})[:.]?",
    ) else {
        return text.to_string();
    };
    let Some(hit) = label.captures(text) else {
        return text.to_string();
    };
    // Bold around the label alone goes with it; bold that runs on is kept.
    let markup = match (&hit[1], &hit[2]) {
        (open, close) if open == close => "",
        (open, "") => open,
        _ => return text.to_string(),
    };
    let rest = &text[hit[0].len()..];
    let alone = rest.trim_start_matches([' ', '\t']).starts_with('\n');
    let body = rest.trim_start();
    let is_label = match body.trim_start_matches('*').chars().next() {
        Some(next) => !next.is_lowercase() && (alone || next.is_alphabetic()),
        None => true,
    };
    if is_label {
        format!("{markup}{body}")
    } else {
        text.to_string()
    }
}

pub(super) fn contains_slot(node: &Value) -> bool {
    match node {
        Value::Array(nodes) => nodes.iter().any(contains_slot),
        Value::Object(map) => kind(node) == "answer_slot" || map.values().any(contains_slot),
        _ => false,
    }
}

pub(super) fn has_picture(node: &Value) -> bool {
    match node {
        Value::Array(nodes) => nodes.iter().any(has_picture),
        Value::Object(map) => {
            matches!(kind(node), "figure" | "image" | "diagram") || map.values().any(has_picture)
        }
        _ => false,
    }
}

/// Pictures are left out; the caller attaches the page image.
pub(super) fn blocks(nodes: &Value, blanks: &Blanks) -> Vec<Block> {
    items(nodes).filter_map(|node| block(node, blanks)).collect()
}

fn block(node: &Value, blanks: &Blanks) -> Option<Block> {
    match kind(node) {
        "figure" | "image" | "diagram" => None,
        "bullet_list" | "ordered_list" => {
            let mut out = Vec::new();
            list_items(node, blanks, "", &mut out);
            (!out.is_empty()).then_some(Block::List { items: out })
        }
        "table" => table(node, blanks),
        "flowchart" => {
            let steps: Vec<String> =
                items(&node["steps"]).map(|step| node_text(step, blanks)).collect();
            (!steps.is_empty()).then_some(Block::Flow { steps })
        }
        other => {
            let text = node_text(node, blanks).trim().to_string();
            if text.is_empty() {
                return None;
            }
            Some(if other == "heading" { Block::Heading { text } } else { Block::Text { text } })
        }
    }
}

fn list_items(list: &Value, blanks: &Blanks, indent: &str, out: &mut Vec<String>) {
    for item in items(children(list)) {
        let (nested, own): (Vec<&Value>, Vec<&Value>) = items(children(item))
            .partition(|child| matches!(kind(child), "bullet_list" | "ordered_list"));
        let text: String = own.iter().map(|child| node_text(child, blanks)).collect();
        if !text.trim().is_empty() {
            out.push(format!("{indent}{}", text.trim()));
        }
        for inner in nested {
            list_items(inner, blanks, "– ", out);
        }
    }
}

/// Merged cells become empty cells, so columns stay aligned.
fn table(node: &Value, blanks: &Blanks) -> Option<Block> {
    let span = |cell: &Value, key: &str| cell[key].as_u64().unwrap_or(1).clamp(1, 30) as usize;
    let mut covered: Vec<usize> = Vec::new();
    let mut rows = Vec::new();
    for row in items(&node["rows"]) {
        let mut cells = Vec::new();
        for cell in items(&row["cells"]) {
            skip_covered(&mut covered, &mut cells);
            let column = cells.len();
            cells.push(node_text(cell, blanks).trim().to_string());
            cells.resize(column + span(cell, "colSpan"), String::new());
            covered.resize(covered.len().max(cells.len()), 0);
            covered[column..cells.len()].fill(span(cell, "rowSpan") - 1);
        }
        skip_covered(&mut covered, &mut cells);
        rows.push(cells);
    }
    let header = items(&node["rows"][0]["cells"])
        .any(|cell| matches!(cell["headerScope"].as_str(), Some("column" | "both")));
    (!rows.is_empty()).then_some(Block::Table { rows, header })
}

fn skip_covered(covered: &mut [usize], cells: &mut Vec<String>) {
    while let Some(left) = covered.get_mut(cells.len()).filter(|left| **left > 0) {
        *left -= 1;
        cells.push(String::new());
    }
}
