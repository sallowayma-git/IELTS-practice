#!/usr/bin/env python3
"""Deterministic, standard-library-only conversion of the pinned reading pack.

Only the HTML vocabulary present in the audited inputs is supported. Unsupported
tags, missing controls/options, unmapped explanations and stale artifacts fail.
No HTML or JavaScript is executed or shipped as a rendering dependency.
"""
from __future__ import annotations

import argparse
from collections import Counter
from dataclasses import dataclass, field
import hashlib
from html.parser import HTMLParser
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
COVERAGE = json.loads((HERE / "coverage.json").read_text(encoding="utf-8"))
COMMIT = COVERAGE["sourceCommit"]
IDS = tuple(a["id"] for a in COVERAGE["assets"])
ENTRIES = {a["id"]: a for a in COVERAGE["assets"]}
OUTPUT = ROOT / "apps/android/app/src/main/assets/reading/pack.json"
ALLOWED = {"div", "p", "h1", "h2", "h3", "h4", "h5", "h6", "span", "strong", "em", "b", "i", "u", "br", "input", "label", "select", "option", "ul", "ol", "li"}
ALLOWED |= {"table", "caption", "thead", "tbody", "tr", "th", "td"}
BLOCKS = {"div", "p", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li"}
VOID = {"input", "br"}


@dataclass(eq=False)
class Node:
    tag: str
    attrs: dict[str, str] = field(default_factory=dict)
    children: list[Node | str] = field(default_factory=list)
    parent: Node | None = None

    def walk(self):
        yield self
        for child in self.children:
            if isinstance(child, Node):
                yield from child.walk()

    def has_class(self, name):
        return name in self.attrs.get("class", "").split()


class TreeParser(HTMLParser):
    def __init__(self, html):
        super().__init__(convert_charrefs=True)
        self.root = Node("root")
        self.stack = [self.root]
        self.feed(html)
        self.close()
        if len(self.stack) != 1:
            raise ValueError(f"Unclosed HTML nodes: {[n.tag for n in self.stack]}")

    def handle_starttag(self, tag, attrs):
        if tag not in ALLOWED:
            raise ValueError(f"Unsupported HTML tag: {tag}")
        node = Node(tag, dict(attrs), parent=self.stack[-1])
        self.stack[-1].children.append(node)
        if tag not in VOID:
            self.stack.append(node)

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag not in VOID:
            self.handle_endtag(tag)

    def handle_endtag(self, tag):
        if tag in VOID:
            return
        if self.stack[-1].tag != tag:
            raise ValueError(f"Mismatched HTML closing tag: {tag}, expected {self.stack[-1].tag}")
        self.stack.pop()

    def handle_data(self, data):
        self.stack[-1].children.append(data)


def plain(node, skip=frozenset()):
    if isinstance(node, str):
        return node
    if node in skip or node.tag in {"input", "select"}:
        return ""
    return " ".join(plain(c, skip) for c in node.children)


def clean(text):
    return re.sub(r"\s+", " ", text).strip()


def table_rows(table):
    """Accept only audited rectangular tables, never flatten unknown layouts."""
    rows = []

    def children(node, allowed):
        result = []
        for child in node.children:
            if isinstance(child, str):
                if child.strip():
                    raise ValueError("Text outside table cells")
            elif child.tag not in allowed:
                raise ValueError(f"Unsupported table structure: {child.tag}")
            else:
                result.append(child)
        return result

    for child in children(table, {"caption", "thead", "tbody", "tr"}):
        if child.tag == "caption":
            continue
        rows.extend([child] if child.tag == "tr" else children(child, {"tr"}))
    cells = [children(row, {"th", "td"}) for row in rows]
    if len(cells) < 2 or not cells[0] or any(len(row) != len(cells[0]) for row in cells):
        raise ValueError("Non-rectangular or empty table")
    if any(c.tag != "th" for c in cells[0]):
        raise ValueError("Missing table column headers")
    if sum(n.tag == "caption" for n in table.walk()) > 1:
        raise ValueError("Ambiguous table caption")
    for row in cells:
        for cell in row:
            if any(cell.attrs.get(key, "1") != "1" for key in ("rowspan", "colspan")):
                raise ValueError("Merged table cells are unsupported")
            if any(n.tag == "table" for n in cell.walk()):
                raise ValueError("Nested tables are unsupported")
    if any(n.tag in {"input", "select"} for cell in cells[0] for n in cell.walk()):
        raise ValueError("Controls in table headers")
    return cells


def matrix_questions(table, question_ids):
    rows = table_rows(table)
    headers = [clean(plain(cell)) for cell in rows[0]]
    if headers[0] or any(not re.fullmatch(r"[A-Z]", h) for h in headers[1:]) or len(set(headers)) != len(headers):
        raise ValueError("Invalid radio matrix headers")
    result = {}
    for row in rows[1:]:
        if any(n.tag in {"input", "select"} for n in row[0].walk()):
            raise ValueError("Control in matrix prompt")
        prompt = clean(plain(row[0]))
        qid = None
        for header, cell in zip(headers[1:], row[1:]):
            controls = [n for n in cell.walk() if n.tag in {"input", "select"}]
            if len(controls) != 1 or clean(plain(cell)):
                raise ValueError("Invalid radio matrix cell")
            control = controls[0]
            name = control.attrs.get("name")
            if control.tag != "input" or control.attrs.get("type") != "radio" or control.attrs.get("value") != header:
                raise ValueError("Radio matrix option/header mismatch")
            if name not in question_ids or (qid is not None and qid != name):
                raise ValueError("Radio matrix question mismatch")
            qid = name
        if not prompt or qid in result:
            raise ValueError("Empty or duplicate radio matrix prompt")
        result[qid] = (prompt, [choice(h, h) for h in headers[1:]])
    if list(result) != question_ids:
        raise ValueError("Incomplete or reordered radio matrix")
    return result


def content_blocks(root, display, skip=frozenset()):
    result = []

    def inline(node, bold=False, italic=False):
        if isinstance(node, str):
            return [(c, bold, italic) for c in node]
        if node in skip:
            return []
        if node.tag in {"input", "select"} or node.has_class("match-dropzone"):
            qid = node.attrs.get("name") or node.attrs.get("data-question")
            if node.tag == "input" and node.attrs.get("type") in {"radio", "checkbox"}:
                return []
            if qid not in display:
                raise ValueError(f"Unmapped blank: {qid}")
            return [(c, True, False) for c in f" 〔{display[qid]}〕 "]
        if node.tag == "br":
            return [(" ", bold, italic)]
        bold = bold or node.tag in {"strong", "b"}
        italic = italic or node.tag in {"em", "i"}
        return [v for c in node.children for v in inline(c, bold, italic)]

    def emit(nodes, kind):
        chars = [v for n in nodes for v in inline(n)]
        normalized = []
        for c, b, i in chars:
            if c == "\n" and kind == "table_row":
                while normalized and normalized[-1][0] == " ":
                    normalized.pop()
                normalized.append((c, False, False))
            elif c.isspace():
                if normalized and normalized[-1][0] != " ":
                    normalized.append((" ", b, i))
            else:
                normalized.append((c, b, i))
        while normalized and normalized[-1][0] == " ":
            normalized.pop()
        text = "".join(c for c, _, _ in normalized)
        if not text:
            return
        replacements = {
            "Drag a heading from the list and drop it onto the correct paragraph's answer box on the left.": "Select a heading for each paragraph below.",
            "Choose the correct answer and move it into the gap.": "Select the correct answer for each numbered gap below.",
        }
        # Interaction hints have no content anchors; replace the entire block so
        # emphasis offsets remain valid after a length-changing adaptation.
        if any(old in text for old in replacements):
            for old, new in replacements.items():
                text = text.replace(old, new)
            result.append({"kind": kind, "text": text, "spans": []})
            return
        spans = []
        offset = 0
        for c, b, i in normalized:
            width = len(c.encode("utf-16-le")) // 2
            if b or i:
                if spans and spans[-1]["end"] == offset and spans[-1]["bold"] == b and spans[-1]["italic"] == i:
                    spans[-1]["end"] += width
                else:
                    spans.append({"start": offset, "end": offset + width, "bold": b, "italic": i})
            offset += width
        result.append({"kind": kind, "text": text, "spans": spans})

    def visit(node):
        if node in skip:
            return
        if node.tag == "table":
            rows = table_rows(node)
            headers = [clean(plain(cell)) for cell in rows[0]]
            if any(not h for h in headers) or len(set(headers)) != len(headers):
                raise ValueError("Empty or duplicate text table headers")
            for caption in (n for n in node.walk() if n.tag == "caption"):
                emit(caption.children, "heading")
            for row in rows[1:]:
                fields = []
                for index, (header, cell) in enumerate(zip(headers, row)):
                    if index:
                        fields.append("\n")
                    fields.extend([Node("strong", {}, [header]), ": ", *cell.children])
                emit(fields, "table_row")
            return
        pending = []
        for child in node.children:
            if isinstance(child, Node) and child in skip:
                continue
            if isinstance(child, Node) and child.tag in BLOCKS | {"table"} and not child.has_class("match-dropzone"):
                emit(pending, "heading" if node.tag.startswith("h") else "paragraph")
                pending = []
                visit(child)
            else:
                pending.append(child)
        emit(pending, "heading" if node.tag.startswith("h") else "paragraph")

    visit(root)
    return result


def choice(value, label):
    label = re.sub(r"^" + re.escape(value) + r"[.)]?\s+", "", clean(label))
    return {"value": value, "label": label or value}


def find_anchor(root, qid):
    return next((n for n in root.walk() if n.attrs.get("id") == f"{qid}-anchor"), None)


def explanation_map(payload):
    result = {}
    reverse = {v: k for k, v in payload["questionDisplayMap"].items()}
    for section in payload["reviewExplanations"].get("questionExplanations", []):
        for item in section.get("items", []):
            qid = item.get("questionId") or reverse.get(str(item.get("questionNumber")))
            if qid not in payload["questionOrder"]:
                raise ValueError(f"Unmapped explanation: {item}")
            if "questionNumber" in item and str(item["questionNumber"]) != payload["questionDisplayMap"][qid]:
                raise ValueError(f"Conflicting explanation number: {qid}")
            if qid in result or not item.get("text", "").strip():
                raise ValueError(f"Duplicate or empty explanation: {qid}")
            result[qid] = item["text"]
    return result


def validate_source(payload, entry):
    ids = payload["questionOrder"]
    display = payload["questionDisplayMap"]
    if payload["examId"] != entry["id"] or payload["schemaVersion"] != "ReadingExamSourceV1":
        raise ValueError("Unexpected source identity or schema")
    if len(ids) != entry["questionCount"] or len(set(ids)) != len(ids) or set(ids) != set(payload["answerKey"]) or set(ids) != set(display):
        raise ValueError("Incomplete or duplicate question/answer/display mapping")
    if len(set(display.values())) != len(display) or any(not str(v).isdigit() for v in display.values()):
        raise ValueError("Duplicate or invalid display number")
    if any(not a or (isinstance(a, list) and any(not v for v in a)) for a in payload["answerKey"].values()):
        raise ValueError("Empty answer definition")
    if any(payload["meta"][key] != entry[key] for key in ("category", "frequency")):
        raise ValueError("Source metadata differs from coverage")
    groups = payload["questionGroups"]
    if len(groups) != len(entry["groups"]) or len({g["groupId"] for g in groups}) != len(groups):
        raise ValueError("Incomplete or duplicate group mapping")
    for group, expected in zip(groups, entry["groups"]):
        actual = (group["groupId"], group["kind"], group["questionIds"], [display[q] for q in group["questionIds"]])
        if actual != (expected["id"], expected["sourceKind"], expected["questionIds"], expected["displayNumbers"]):
            raise ValueError("Group coverage mismatch")
    if [q for g in groups for q in g["questionIds"]] != ids:
        raise ValueError("Incomplete or reordered question mapping")


def convert_asset(exam_id):
    raw = (HERE / "upstream" / f"{exam_id}.json").read_bytes()
    entry = ENTRIES[exam_id]
    if hashlib.sha256(raw).hexdigest() != entry["sha256"]:
        raise ValueError(f"Source hash mismatch: {exam_id}")
    payload = json.loads(raw)
    validate_source(payload, entry)
    display = payload["questionDisplayMap"]
    passage_html = "\n".join(b["html"] for b in payload["passage"]["blocks"])
    # Four pinned legacy payloads include their former host's closing section
    # and empty divider. Strip only this exact audited suffix, not arbitrary HTML.
    passage_html = re.sub(r'<div class="empty-space"></div>\s*</section>\s*<div id="divider"></div>\s*$', '', passage_html)
    passage_tree = TreeParser(passage_html).root
    passage_skip = {n for n in passage_tree.walk() if n.has_class("paragraph-dropzone")}
    explanations = explanation_map(payload)
    groups = []
    for group, coverage in zip(payload["questionGroups"], entry["groups"]):
        tree = TreeParser(group["bodyHtml"]).root
        nodes = list(tree.walk())
        tables = [n for n in nodes if n.tag == "table"]
        matrix = {}
        if coverage["structure"] in {"radio_matrix", "text_table"}:
            if len(tables) != 1:
                raise ValueError("Expected one audited table")
            table_rows(tables[0])
            if coverage["structure"] == "radio_matrix":
                matrix = matrix_questions(tables[0], group["questionIds"])
            elif any(n.tag == "select" or n.attrs.get("type", "text") != "text" for n in tables[0].walk() if n.tag in {"input", "select"}):
                raise ValueError("Unexpected control in text table")
        elif tables:
            raise ValueError("Table outside audited coverage")
        pools = {n for n in nodes if n.has_class("options-pool") or n.has_class("headings-pool")}
        options = []
        for pool in pools:
            drag_options = [n for n in pool.walk() if "data-option" in n.attrs or "data-heading" in n.attrs]
            if drag_options:
                options.extend(choice(n.attrs.get("data-option", n.attrs.get("data-heading")), plain(n)) for n in drag_options)
            else:
                for n in pool.walk():
                    if n.tag == "p":
                        match = re.fullmatch(r"([A-Z])\.\s*(.+)", clean(plain(n)))
                        if not match:
                            raise ValueError(f"Unknown option bank entry: {plain(n)}")
                        options.append(choice(match[1], match[2]))
        shared = group["kind"] == "multi_choice"
        inputs = [n for n in nodes if n.tag == "input"]
        if shared:
            if not inputs or any(n.attrs.get("type") != "checkbox" for n in inputs):
                raise ValueError("Only audited shared checkbox banks are supported")
            options = [choice(n.attrs["value"], plain(n.parent)) for n in inputs]
        if len({o["value"] for o in options}) != len(options):
            raise ValueError("Duplicate options")
        skip = set(pools)
        if matrix:
            skip.update(tables)
        if shared:
            skip.update(n.parent for n in inputs)
        questions = []
        for qid in group["questionIds"]:
            controls = [n for n in nodes if n.attrs.get("name") == qid or n.attrs.get("data-question") == qid]
            anchor = find_anchor(tree, qid)
            if anchor is None and controls:
                parent = controls[0].parent
                while parent is not None:
                    if any(parent.has_class(c) for c in ("question-item", "question-row", "mc-question-item", "match-question-item")):
                        anchor = parent
                        break
                    parent = parent.parent
            correct = payload["answerKey"][qid]
            prompt = f"第 {display[qid]} 空"
            qoptions = options
            control = "text"
            if matrix:
                prompt, qoptions = matrix[qid]
                control = "choice"
            elif shared:
                control = "shared_choice"
                prompt = f"Questions {'–'.join(display[i] for i in group['questionIds'])}"
            elif controls and controls[0].attrs.get("type") == "radio":
                if anchor is None:
                    raise ValueError(f"Missing prompt anchor: {qid}")
                labels = {n.parent for n in controls}
                prompt = clean(plain(anchor, labels))
                qoptions = [choice(n.attrs["value"], plain(n.parent)) for n in controls]
                control = "choice"
                skip.add(anchor)
            elif options:
                control = "choice"
                if anchor is not None:
                    prompt = clean(plain(anchor))
                    skip.add(anchor)
                elif any("data-heading" in n.attrs for n in nodes):
                    paragraphs = [n for n in passage_tree.walk() if n.attrs.get("data-question") == qid and "data-paragraph" in n.attrs]
                    if len(paragraphs) != 1 or not paragraphs[0].attrs["data-paragraph"]:
                        raise ValueError(f"Missing or ambiguous paragraph for heading question: {qid}")
                    label = paragraphs[0].attrs["data-paragraph"]
                    prompt = f"Choose the heading for Paragraph {label}."
            elif not controls:
                raise ValueError(f"No native control for {exam_id}/{qid}")
            if control == "choice" and not qoptions:
                raise ValueError(f"Missing options: {qid}")
            if len({o["value"] for o in qoptions}) != len(qoptions):
                raise ValueError(f"Duplicate question options: {qid}")
            if qoptions and any(str(a) not in {o['value'] for o in qoptions} for a in (correct if isinstance(correct, list) else [correct])):
                raise ValueError(f"Answer outside option bank: {qid}")
            questions.append({
                "id": qid, "displayNumber": display[qid], "prompt": prompt,
                "control": control, "options": qoptions if not shared else [],
                "correctAnswers": correct if isinstance(correct, list) else [correct],
                "matchMode": "alternatives" if isinstance(correct, list) else "single",
                "weight": 1.0, "explanation": explanations.get(qid, ""),
            })
        blocks = content_blocks(tree, display, skip)
        if coverage["structure"] in {"text_gaps", "text_table", "word_bank"}:
            text = " ".join(b["text"] for b in blocks)
            for qid in group["questionIds"]:
                if text.count(f"〔{display[qid]}〕") != 1:
                    raise ValueError(f"Missing or duplicate gap: {exam_id}/{qid}")
        groups.append({
            "id": group["groupId"], "kind": group["kind"],
            "blocks": blocks, "questions": questions,
            "options": options if shared else [], "selectionLimit": len(questions) if shared else 1,
            "allowOptionReuse": group.get("allowOptionReuse", True), "sharedSelection": shared,
        })
    question_ids = [q["id"] for g in groups for q in g["questions"]]
    if question_ids != payload["questionOrder"] or set(question_ids) != set(payload["answerKey"]):
        raise ValueError("Incomplete or reordered question mapping")
    if set(explanations) != set(question_ids):
        raise ValueError(f"Incomplete explanation mapping: {set(question_ids) - set(explanations)}")
    return {
        "schemaVersion": 1, "id": exam_id, "title": payload["meta"]["title"],
        "category": payload["meta"]["category"], "frequency": payload["meta"]["frequency"],
        "source": {"commit": COMMIT, "path": entry["sourcePath"], "sha256": hashlib.sha256(raw).hexdigest()},
        "passage": content_blocks(passage_tree, display, passage_skip), "groups": groups,
    }


def encoded(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode("utf-8")


def build_pack():
    if COVERAGE["schemaVersion"] != 1 or len(ENTRIES) != len(IDS) or len(IDS) != COVERAGE["expectedPassages"]:
        raise ValueError("Invalid coverage manifest")
    assets = [convert_asset(i) for i in IDS]
    count = sum(len(g["questions"]) for a in assets for g in a["groups"])
    if count != COVERAGE["expectedQuestions"] or Counter(a["category"] for a in assets) != COVERAGE["categoryCounts"]:
        raise ValueError("Pack coverage totals differ from the approved matrix")
    return {"schemaVersion": 1, "sourceCommit": COMMIT, "assets": assets}


def build_sets(pack):
    catalog = json.loads((HERE / "sets.json").read_text(encoding="utf-8"))
    assets = {a["id"]: a for a in pack["assets"]}
    if catalog["schemaVersion"] != 1 or [s["id"] for s in catalog["sets"]] != [f"practice-set-{i:02}" for i in range(1, 5)]:
        raise ValueError("Invalid fixed set inventory")
    used = []
    for entry in catalog["sets"]:
        ids = entry["assetIds"]
        if len(ids) != 3 or len(set(ids)) != 3 or entry["sourceCommit"] != COMMIT:
            raise ValueError("Invalid three-passage set")
        passages = [assets[i] for i in ids]
        if [a["category"] for a in passages] != ["P1", "P2", "P3"]:
            raise ValueError("Incorrect passage order")
        questions = [[q for g in a["groups"] for q in g["questions"]] for a in passages]
        if [len(q) for q in questions] != [13, 13, 14] or [q["displayNumber"] for qs in questions for q in qs] != list(map(str, range(1, 41))):
            raise ValueError("Set must cover positions 1 through 40 exactly once")
        if entry["assetSha256"] != {a["id"]: a["source"]["sha256"] for a in passages}:
            raise ValueError("Set provenance differs from pinned source")
        for qs in questions:
            if len({q["id"] for q in qs}) != len(qs) or any(q["weight"] != 1 or not q["correctAnswers"] or not q["explanation"] for q in qs):
                raise ValueError("Incomplete set scoring mapping")
        used.extend(ids)
    if len(used) != 12 or set(used) != set(assets):
        raise ValueError("Fixed sets must use all twelve independent passages once")
    return catalog


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Verify generated content without changing files")
    args = parser.parse_args()
    pack = build_pack()
    data = encoded(pack)
    catalog = build_sets(pack)
    for output, contents in [(OUTPUT, data), (OUTPUT.with_name("sets.json"), encoded(catalog))]:
        if args.check:
            if not output.exists() or output.read_bytes() != contents:
                raise SystemExit(f"Reading content is missing or stale: {output}; run convert_reading.py")
        else:
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_bytes(contents)
    count = sum(len(g["questions"]) for a in pack["assets"] for g in a["groups"])
    print(f"Reading pack verified: {len(pack['assets'])} passages, {count} questions, SHA256 {hashlib.sha256(data).hexdigest()}")
    print("Fixed reading sets verified: 4 sets, 3 passages and 40 scored positions per set")


if __name__ == "__main__":
    main()
