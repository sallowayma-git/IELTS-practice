"""Check bundled source identities and compare the fixed cases to raw FTS5 BM25."""

from collections import Counter
from hashlib import sha256
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import sqlite3


ROOT = Path(__file__).resolve().parents[3]
FIXTURE = Path(__file__).with_name("practice_library_cases.json")


def load_json(path):
    return json.loads(path.read_bytes())


class VisibleData(HTMLParser):
    def __init__(self):
        super().__init__()
        self.parts = []
        self.hidden = 0

    def handle_starttag(self, tag, _attrs):
        if tag in {"script", "style"}:
            self.hidden += 1

    def handle_endtag(self, tag):
        if tag in {"script", "style"}:
            self.hidden = max(0, self.hidden - 1)

    def handle_data(self, data):
        if not self.hidden:
            self.parts.append(data)


def visible_text(html):
    parser = VisibleData()
    parser.feed(html)
    parser.close()
    return " ".join(parser.parts)


def resources():
    configuration = ROOT / "src-tauri/tauri.conf.json"
    mapping = load_json(configuration)["bundle"]["resources"]
    return {dest: (configuration.parent / source).resolve() for source, dest in mapping.items()}


def corpus():
    paths = resources()
    reading = load_json(paths["reading"] / "manifest.json")
    files = list((paths["reading"] / "payloads").glob("*.json"))
    assert len(files) == reading["assetCount"] == len(reading["entries"])
    assert len({entry["examId"] for entry in reading["entries"]}) == len(files)
    materials = {}
    for entry in reading["entries"]:
        raw = (paths["reading"] / entry["file"]).read_bytes()
        assert sha256(raw).hexdigest() == entry["sha256"], entry["examId"]
        payload = json.loads(raw)
        assert payload["examId"] == entry["examId"]
        materials[("reading", entry["examId"])] = (
            entry["title"],
            " ".join(visible_text(block.get("html", "")) for block in payload["passage"]["blocks"]),
            " ".join(visible_text(group.get("bodyHtml", "")) for group in payload["questionGroups"]),
            set(payload["questionOrder"]),
        )
    writing = load_json(paths["writing-topics"] / "bc-task2-2024-12_2025-01.catalog.json")
    assert len(writing["topics"]) == writing["source"]["unique_topic_count"]
    assert len({topic["source_id"] for topic in writing["topics"]}) == len(writing["topics"])
    for topic in writing["topics"]:
        assert topic["type"] == "task2" and topic["prompt"].strip()
        materials[("writing", topic["source_id"])] = ("", "", topic["prompt"], set())
    listening = load_json(paths["listening"] / "manifest.json")
    assert not listening["assets"], "revalidate the empty-listening case for the new pack"
    return materials


def baseline(materials, cases):
    with sqlite3.connect(":memory:") as conn:
        conn.execute("CREATE VIRTUAL TABLE items USING fts5(activity UNINDEXED, source UNINDEXED, title, passage, questions)")
        conn.executemany("INSERT INTO items VALUES (?, ?, ?, ?, ?)",
                         ((*key, *material[:3]) for key, material in materials.items()))
        for case in cases:
            activity = case["activity"]
            active = case.get("activeSource")
            expected = case["expectedSource"]
            if expected:
                assert (activity, expected) in materials
            if case.get("questionId"):
                assert case["questionId"] in materials[activity, active][3]
            # Carry over the existing product's stage gate and exact attempt
            # identity so the comparator varies only the cross-material lookup.
            if case["phase"] == "practice":
                result = []
            elif case.get("questionId"):
                result = [active]
            else:
                terms = dict.fromkeys(re.findall(r"[^\W_]+", case["query"].lower()))
                match = " OR ".join(f'"{term}"' for term in terms)
                result = [row[0] for row in conn.execute(
                    "SELECT source FROM items WHERE items MATCH ? AND activity = ? AND source != ? "
                    "ORDER BY bm25(items), source LIMIT 5", (match, activity, active or ""),
                )]
            yield {"id": case["id"], "expected": expected, "top5": result}


def main():
    materials = corpus()
    fixture = load_json(FIXTURE)
    counts = {"reading": 0, "listening": 0, "writing": 0}
    counts.update(Counter(activity for activity, _ in materials))
    print(json.dumps({"bundledMaterials": counts, "sqlite": sqlite3.sqlite_version,
                      "corpusRevision": fixture["corpusRevision"],
                      "rawBm25": list(baseline(materials, fixture["cases"]))}, indent=2))


if __name__ == "__main__":
    main()
