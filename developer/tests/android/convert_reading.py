#!/usr/bin/env python3
"""Deterministic, standard-library-only conversion of the pinned six-passage pack.

Only the HTML vocabulary present in the audited inputs is supported. Unsupported
tags, missing controls/options, unmapped explanations and stale artifacts fail.
No HTML or JavaScript is executed or shipped as a rendering dependency.
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import hashlib
from html.parser import HTMLParser
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent
COMMIT = "ca4f15bd497aa5deb17316b5e580ffe456582a87"
IDS = ("p1-high-01", "p1-high-24", "p2-high-09", "p2-high-235", "p3-high-229", "p3-low-44")
OUTPUT = ROOT / "apps/android/app/src/main/assets/reading/pack.json"
ALLOWED = {"div", "p", "h1", "h2", "h3", "h4", "h5", "h6", "span", "strong", "em", "b", "i", "u", "br", "input", "label", "select", "option", "ul", "ol", "li"}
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
            if c.isspace():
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
        pending = []
        for child in node.children:
            if isinstance(child, Node) and child in skip:
                continue
            if isinstance(child, Node) and child.tag in BLOCKS and not child.has_class("match-dropzone"):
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
            if item.get("text"):
                result[qid] = result.get(qid, "") + ("\n\n" if qid in result else "") + item["text"]
    return result


def convert_asset(exam_id):
    raw = (HERE / "upstream" / f"{exam_id}.json").read_bytes()
    payload = json.loads(raw)
    assert payload["examId"] == exam_id and payload["schemaVersion"] == "ReadingExamSourceV1"
    display = payload["questionDisplayMap"]
    passage_html = "\n".join(b["html"] for b in payload["passage"]["blocks"])
    # Four pinned legacy payloads include their former host's closing section
    # and empty divider. Strip only this exact audited suffix, not arbitrary HTML.
    passage_html = re.sub(r'<div class="empty-space"></div>\s*</section>\s*<div id="divider"></div>\s*$', '', passage_html)
    passage_tree = TreeParser(passage_html).root
    passage_skip = {n for n in passage_tree.walk() if n.has_class("paragraph-dropzone")}
    explanations = explanation_map(payload)
    groups = []
    for group in payload["questionGroups"]:
        tree = TreeParser(group["bodyHtml"]).root
        nodes = list(tree.walk())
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
            if shared:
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
                    paragraph = find_anchor(passage_tree, qid)
                    label = next((n.attrs["data-paragraph"] for n in paragraph.walk() if "data-paragraph" in n.attrs), None) if paragraph else None
                    if not label:
                        raise ValueError(f"Missing paragraph for heading question: {qid}")
                    prompt = f"Choose the heading for Paragraph {label}."
            elif not controls:
                raise ValueError(f"No native control for {exam_id}/{qid}")
            if control == "choice" and not qoptions:
                raise ValueError(f"Missing options: {qid}")
            if qoptions and any(str(a) not in {o['value'] for o in qoptions} for a in (correct if isinstance(correct, list) else [correct])):
                raise ValueError(f"Answer outside option bank: {qid}")
            questions.append({
                "id": qid, "displayNumber": display[qid], "prompt": prompt,
                "control": control, "options": qoptions if not shared else [],
                "correctAnswers": correct if isinstance(correct, list) else [correct],
                "matchMode": "alternatives" if isinstance(correct, list) else "single",
                "weight": 1.0, "explanation": explanations.get(qid, ""),
            })
        groups.append({
            "id": group["groupId"], "kind": group["kind"],
            "blocks": content_blocks(tree, display, skip), "questions": questions,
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
        "source": {"commit": COMMIT, "path": f"assets/resource-pack/reading/payloads/{exam_id}.json", "sha256": hashlib.sha256(raw).hexdigest()},
        "passage": content_blocks(passage_tree, display, passage_skip), "groups": groups,
    }


def encoded(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode("utf-8")


def build_pack():
    assets = [convert_asset(i) for i in IDS]
    count = sum(len(g["questions"]) for a in assets for g in a["groups"])
    assert count == 80, count
    return {"schemaVersion": 1, "sourceCommit": COMMIT, "assets": assets}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Verify generated content without changing files")
    args = parser.parse_args()
    data = encoded(build_pack())
    if args.check:
        if not OUTPUT.exists() or OUTPUT.read_bytes() != data:
            raise SystemExit("Reading pack is missing or stale; run convert_reading.py")
    else:
        OUTPUT.parent.mkdir(parents=True, exist_ok=True)
        OUTPUT.write_bytes(data)
    print(f"Reading pack verified: 6 passages, 80 questions, SHA256 {hashlib.sha256(data).hexdigest()}")


if __name__ == "__main__":
    main()
