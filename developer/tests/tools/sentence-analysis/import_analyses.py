"""Validate model JSONL and write compact per-exam sentence analysis packs."""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import hashlib
import json
import re
from pathlib import Path

from export_sentences import ROOT

ROLES = set("subject predicate object complement attribute adverbial appositive parenthetical conjunction main_clause head".split())
FORMS = set("word phrase prep_phrase nonfinite relative_clause noun_clause adverbial_clause clause coordination".split())
TAGS = set("modal phrasal_verb passive inversion ellipsis comparison emphasis there_be it_formal negation".split())
CHARACTERS = str.maketrans("‘’‚‛“”„‟‐‑‒–—―−", "''''\"\"\"\"-------")
HAN = re.compile(r"[\u3400-\u4dbf\u4e00-\u9fff]")


class Rejected(ValueError):
    def __init__(self, reason, node_id=None):
        super().__init__(reason)
        self.node_id = node_id


def normalized(text):
    """Return normalized characters and per-character half-open source spans."""
    chars = []
    spans = []
    for index, char in enumerate(text.translate(CHARACTERS)):
        if char.isspace():
            if not chars:
                continue
            if chars[-1] == " ":
                spans[-1] = (spans[-1][0], index + 1)
                continue
            char = " "
        chars.append(char)
        spans.append((index, index + 1))
    if chars and chars[-1] == " ":
        chars.pop()
        spans.pop()
    return "".join(chars), spans


def string(record, key):
    value = record.get(key)
    if not isinstance(value, str) or not value.strip():
        raise Rejected(f"invalid {key}")
    if any(0xD800 <= ord(char) <= 0xDFFF for char in value):
        raise Rejected(f"invalid Unicode in {key}")
    return value


def validate(record, text):
    gist = string(record, "gist")
    skeleton = string(record, "skeleton")
    if len(gist) > 60:
        raise Rejected("gist exceeds 60 characters")
    nodes = record.get("nodes")
    if not isinstance(nodes, list) or not 4 <= len(nodes) <= 25:
        raise Rejected("node count")
    by_id = {}
    children = defaultdict(list)
    for node in nodes:
        if not isinstance(node, dict):
            raise Rejected("invalid node")
        node_id = string(node, "id")
        if node_id in by_id:
            raise Rejected("duplicate node id")
        by_id[node_id] = node
        parent = node.get("parent")
        if parent is not None and not isinstance(parent, str):
            raise Rejected("invalid parent")
        children[parent].append(node)
        if string(node, "role") not in ROLES:
            raise Rejected("invalid role")
        if string(node, "form") not in FORMS:
            raise Rejected("invalid form")
        tags = node.get("tags", [])
        if not isinstance(tags, list) or any(not isinstance(tag, str) or tag not in TAGS for tag in tags):
            raise Rejected("invalid tags")
        if len(HAN.findall(string(node, "zh"))) > 20:
            raise Rejected("zh exceeds 20 Chinese characters")
        if not 2 <= len(HAN.findall(string(node, "rel"))) <= 8:
            raise Rejected("rel requires 2–8 Chinese characters")

    for node in nodes:
        seen = {node["id"]}
        parent = node.get("parent")
        while parent is not None:
            if parent in seen:
                raise Rejected("parent cycle")
            if parent not in by_id:
                raise Rejected("unknown parent")
            seen.add(parent)
            parent = by_id[parent].get("parent")
        if len(seen) > 4:
            raise Rejected("depth")

    source, spans = normalized(text)
    utf16 = [0]
    for char in text:
        utf16.append(utf16[-1] + (2 if ord(char) > 0xffff else 1))
    packed = []

    def visit(parent, start, end):
        cursor = start
        for node in children[parent]:
            needle, _ = normalized(string(node, "text"))
            left = source.find(needle, cursor, end)
            if left < 0:
                if source.find(needle, start, end) >= 0:
                    raise Rejected("sibling overlap or order", node["id"])
                raise Rejected("text outside parent", node["id"])
            right = left + len(needle)
            packed.append({
                "id": node["id"],
                "parent": parent,
                "start": utf16[spans[left][0]],
                "end": utf16[spans[right - 1][1]],
                "role": node["role"],
                "form": node["form"],
                "tags": node.get("tags", []),
                "zh": string(node, "zh"),
                "rel": string(node, "rel"),
            })
            visit(node["id"], left, right)
            cursor = right

    visit(None, 0, len(source))
    return {"skeleton": skeleton, "gist": gist, "nodes": packed}


def encode(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def analysis_lines(path):
    paths = sorted(path.glob("*.jsonl")) if path.is_dir() else [path]
    if not paths:
        raise ValueError(f"No analysis JSONL files in {path}")
    for path in paths:
        with path.open(encoding="utf-8") as stream:
            for number, line in enumerate(stream, 1):
                yield path.name, number, line


def import_analyses(sentences_path, analyses_path, output_dir, rejects_path):
    sentences = {}
    exams = defaultdict(list)
    for line in sentences_path.read_text(encoding="utf-8").splitlines():
        row = json.loads(line)
        exam = row["examId"]
        if not exam or not exam.isascii() or not all(c.isalnum() or c in "-_" for c in exam):
            raise ValueError(f"Invalid exam ID: {exam!r}")
        row_id = row["sentenceId"]
        if row_id in sentences:
            raise ValueError(f"Duplicate sentence ID: {row_id}")
        sentence = {"sentenceId": row_id, "text": row["text"]}
        sentences[row_id] = sentence
        exams[exam].append(sentence)

    counts = Counter(total=0, passed=0, rejected=0, skip=0)
    reasons = Counter()
    with rejects_path.open("w", encoding="utf-8", newline="\n") as rejects:
        for source_file, number, line in analysis_lines(analyses_path):
            counts["total"] += 1
            try:
                record = json.loads(line)
                if not isinstance(record, dict):
                    raise Rejected("invalid record")
                if record.get("skip") is True:
                    counts["skip"] += 1
                    continue
                row_id = string(record, "sentenceId")
                if row_id not in sentences:
                    raise Rejected("unknown sentence")
                sentence = sentences[row_id]
                if "analysis" in sentence:
                    raise Rejected("duplicate analysis")
                analysis = validate(record, sentence["text"])
                analysis["textHash"] = hashlib.sha256(sentence["text"].encode("utf-8")).hexdigest()
                sentence["analysis"] = analysis
                counts["passed"] += 1
            except (json.JSONDecodeError, Rejected) as error:
                reason = "invalid JSON" if isinstance(error, json.JSONDecodeError) else str(error)
                counts["rejected"] += 1
                reasons[reason] += 1
                rejects.write(json.dumps(
                    {"file": source_file, "line": number, "reason": reason, "input": line.rstrip("\r\n")},
                    separators=(",", ":"),
                ) + "\n")

    output_dir.mkdir(parents=True, exist_ok=True)
    for exam, rows in exams.items():
        path = output_dir / f"{exam}.json"
        temporary = path.with_suffix(".json.tmp")
        temporary.write_text(encode(rows), encoding="utf-8")
        temporary.replace(path)
    return dict(counts), dict(sorted(reasons.items()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sentences", type=Path)
    parser.add_argument("analyses", type=Path, help="A JSONL file or a directory of per-exam JSONL files")
    parser.add_argument("--output", type=Path, default=ROOT / "assets/generated/sentence-analysis")
    parser.add_argument("--rejects", type=Path, default=Path("rejects.jsonl"))
    args = parser.parse_args()
    counts, reasons = import_analyses(args.sentences, args.analyses, args.output, args.rejects)
    print(encode({**counts, "reasons": reasons}))


if __name__ == "__main__":
    main()
