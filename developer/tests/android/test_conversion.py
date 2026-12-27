import copy
from collections import Counter
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import convert_reading as converter


class ConversionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.pack = converter.build_pack()

    def test_fixed_sets_have_independent_source_answers_and_complete_positions(self):
        catalog = converter.build_sets(self.pack)
        expected = [
            ["p1-high-01", "p2-high-09", "p3-high-229"],
            ["p1-high-24", "p2-high-235", "p3-low-44"],
            ["p1-medium-20", "p2-low-06", "p3-high-15"],
            ["p1-medium-33", "p2-high-14", "p3-low-07"],
        ]
        self.assertEqual(expected, [s["assetIds"] for s in catalog["sets"]])
        fixture = json.loads((converter.HERE / "fixtures/set-scoring-cases.json").read_text(encoding="utf-8"))
        self.assertEqual(converter.COMMIT, fixture["sourceCommit"])
        self.assertEqual([s["id"] for s in catalog["sets"]], [s["id"] for s in fixture["sets"]])
        for entry, ids in zip(fixture["sets"], expected):
            self.assertEqual(set(ids), set(entry["answers"]))
            self.assertEqual(40, entry["correct"])
            for asset_id in ids:
                raw = json.loads((converter.HERE / "upstream" / f"{asset_id}.json").read_text(encoding="utf-8"))
                self.assertEqual({qid: [value[0] if isinstance(value, list) else value] for qid, value in raw["answerKey"].items()}, entry["answers"][asset_id])

    def test_sets_reject_incomplete_scoring_and_provenance(self):
        for mutate in (
            lambda a: a["groups"][0]["questions"][0].update(displayNumber="40"),
            lambda a: a["source"].update(sha256="bad"),
            lambda a: a["groups"][0]["questions"][0].update(explanation=""),
            lambda a: a["groups"][0]["questions"].pop(),
        ):
            pack = copy.deepcopy(self.pack)
            mutate(pack["assets"][0])
            with self.assertRaises(ValueError):
                converter.build_sets(pack)

    def test_exact_pack_and_option_coverage(self):
        self.assertEqual(list(converter.IDS), [a["id"] for a in self.pack["assets"]])
        self.assertEqual(12, len(self.pack["assets"]))
        self.assertEqual(160, sum(len(g["questions"]) for a in self.pack["assets"] for g in a["groups"]))
        self.assertEqual({"P1": 4, "P2": 4, "P3": 4}, Counter(a["category"] for a in self.pack["assets"]))
        for asset in self.pack["assets"]:
            raw = json.loads((converter.HERE / "upstream" / f'{asset["id"]}.json').read_text(encoding="utf-8"))
            questions = [q for g in asset["groups"] for q in g["questions"]]
            self.assertEqual(raw["questionOrder"], [q["id"] for q in questions])
            for q in questions:
                correct = raw["answerKey"][q["id"]]
                self.assertEqual(correct if isinstance(correct, list) else [correct], q["correctAnswers"])
                self.assertEqual(raw["questionDisplayMap"][q["id"]], q["displayNumber"])
                self.assertTrue(q["explanation"])
                if q["control"] == "choice":
                    self.assertTrue(q["options"])

    def test_paragraph_text_and_emphasis_are_preserved(self):
        first = self.pack["assets"][0]
        paragraph = next(b for b in first["passage"] if "The story of tea began" in b["text"])
        self.assertTrue(paragraph["text"].startswith("A The story of tea began"))
        self.assertEqual({"start": 0, "end": 1, "bold": True, "italic": False}, paragraph["spans"][0])
        self.assertNotIn("Paragraph A (Q1):", " ".join(b["text"] for b in first["passage"]))
        for asset in self.pack["assets"]:
            for block in asset["passage"] + [b for g in asset["groups"] for b in g["blocks"]]:
                length = len(block["text"].encode("utf-16-le")) // 2
                for span in block["spans"]:
                    self.assertTrue(0 <= span["start"] < span["end"] <= length)

    def test_all_completion_gaps_remain_in_the_stem(self):
        for asset, entry in zip(self.pack["assets"], converter.COVERAGE["assets"]):
            for group, coverage in zip(asset["groups"], entry["groups"]):
                if coverage["structure"] in {"text_gaps", "text_table", "word_bank"}:
                    text = " ".join(b["text"] for b in group["blocks"])
                    for q in group["questions"]:
                        self.assertEqual(1, text.count(f'〔{q["displayNumber"]}〕'))

    def test_original_six_assets_are_unchanged(self):
        original = json.loads((converter.HERE / "fixtures/phase1-pack.json").read_text(encoding="utf-8"))
        self.assertEqual(original["assets"], self.pack["assets"][:6])
        self.assertEqual(original["sourceCommit"], self.pack["sourceCommit"])

    def test_independent_scoring_vectors_match_pinned_source_answers(self):
        fixture = json.loads((converter.HERE / "fixtures/p2-scoring-cases.json").read_text(encoding="utf-8"))
        self.assertEqual(converter.COMMIT, fixture["sourceCommit"])
        self.assertEqual(list(converter.IDS[6:]), [a["id"] for a in fixture["assets"]])
        for entry in fixture["assets"]:
            raw = json.loads((converter.HERE / "upstream" / f'{entry["id"]}.json').read_bytes())
            self.assertEqual({k: [v] for k, v in raw["answerKey"].items()}, entry["sourceAnswers"])

    def test_text_table_keeps_caption_columns_empty_cells_and_gaps(self):
        asset = next(a for a in self.pack["assets"] if a["id"] == "p1-medium-20")
        blocks = asset["groups"][0]["blocks"]
        self.assertIn("Early types of plastic", [b["text"] for b in blocks])
        rows = [b for b in blocks if b["kind"] == "table_row"]
        self.assertEqual(8, len(rows))
        headers = ["Name", "Date", "Country of origin", "Properties", "Common uses"]
        for row in rows:
            self.assertEqual(headers, [line.split(":", 1)[0] for line in row["text"].splitlines() if ":" in line])
            self.assertTrue(row["spans"])
        self.assertIn("Name: Celluloid\nDate: 1860s\nCountry of origin: USA", rows[0]["text"])
        self.assertIn("〔1〕", rows[0]["text"])
        self.assertIn("Name: 2 〔2〕\nDate: 1907", rows[1]["text"])
        self.assertIn("Country of origin:\nProperties:\n", rows[3]["text"])
        self.assertIn("Properties: usually manufactured as a 7 〔7〕", rows[7]["text"])

    def test_radio_matrices_preserve_prompts_options_and_reuse(self):
        for identity, size, letters in [("p2-low-06", 5, "ABCDEFG"), ("p3-high-15", 3, "ABCDEFGH"), ("p3-low-07", 6, "ABCDEF")]:
            asset = next(a for a in self.pack["assets"] if a["id"] == identity)
            group = next(g for g in asset["groups"] if g["kind"] == "table_completion")
            self.assertEqual(size, len(group["questions"]))
            self.assertTrue(group["allowOptionReuse"])
            for question in group["questions"]:
                self.assertEqual("choice", question["control"])
                self.assertEqual(list(letters), [o["value"] for o in question["options"]])
                self.assertTrue(question["prompt"].startswith(question["displayNumber"] + " "))
                self.assertGreater(len(question["prompt"]), 30)
            self.assertNotIn("〔", " ".join(b["text"] for b in group["blocks"]))

    def test_paragraph_keyed_headings_and_three_choice_bank(self):
        headings = next(a for a in self.pack["assets"] if a["id"] == "p2-high-14")["groups"][0]
        self.assertEqual([f"Choose the heading for Paragraph {letter}." for letter in "ABCDEF"], [q["prompt"] for q in headings["questions"]])
        self.assertFalse(headings["allowOptionReuse"])
        whale = next(a for a in self.pack["assets"] if a["id"] == "p3-high-15")["groups"][2]
        self.assertEqual(3, whale["selectionLimit"])
        self.assertTrue(whale["sharedSelection"])
        self.assertEqual(list("ABCDEF"), [o["value"] for o in whale["options"]])

    @contextmanager
    def changed_source(self, identity="p1-medium-20", update_hash=True):
        payload = json.loads((converter.HERE / "upstream" / f"{identity}.json").read_bytes())
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)
            (path / "upstream").mkdir()

            def convert():
                raw = converter.encoded(payload)
                (path / "upstream" / f"{identity}.json").write_bytes(raw)
                entries = copy.deepcopy(converter.ENTRIES)
                if update_hash:
                    entries[identity]["sha256"] = hashlib.sha256(raw).hexdigest()
                with patch.object(converter, "HERE", path), patch.object(converter, "ENTRIES", entries):
                    return converter.convert_asset(identity)

            yield payload, convert

    def test_source_hash_is_checked_before_conversion(self):
        with self.changed_source(update_hash=False) as (payload, convert):
            payload["meta"]["title"] = "Unexpected source change"
            with self.assertRaisesRegex(ValueError, "Source hash mismatch"):
                convert()

    def test_missing_duplicate_and_conflicting_mappings_fail(self):
        for mutate in [
            lambda p: p["questionOrder"].append("q1"),
            lambda p: p["answerKey"].pop("q1"),
            lambda p: p["questionDisplayMap"].update(q2="1"),
            lambda p: p["questionGroups"][0]["questionIds"].reverse(),
        ]:
            with self.changed_source() as (payload, convert):
                mutate(payload)
                with self.assertRaises(ValueError):
                    convert()
        for mode in ["missing", "duplicate", "conflict"]:
            with self.changed_source() as (payload, convert):
                items = payload["reviewExplanations"]["questionExplanations"][0]["items"]
                if mode == "missing":
                    items.pop(0)
                elif mode == "duplicate":
                    items.append(copy.deepcopy(items[0]))
                else:
                    items[0]["questionNumber"] = "999"
                with self.assertRaisesRegex(ValueError, "explanation"):
                    convert()

    def test_unsupported_tables_fail(self):
        for html in [
            "<table><tr><th>A</th></tr><tr><td>x</td><td>y</td></tr></table>",
            "<table><tr><th>A</th></tr><tr><td rowspan='2'>x</td></tr></table>",
            "<table><tr><th>A</th></tr><tr><td colspan='2'>x</td></tr></table>",
            "<table><tr><td>A</td></tr><tr><td>x</td></tr></table>",
            "<table><tr><th>A</th></tr><tr><td><table></table></td></tr></table>",
        ]:
            with self.subTest(html=html), self.assertRaises(ValueError):
                converter.table_rows(converter.TreeParser(html).root.children[0])

    def test_ambiguous_heading_and_matrix_mappings_fail(self):
        with self.changed_source("p2-high-14") as (payload, convert):
            for block in payload["passage"]["blocks"]:
                block["html"] = block["html"].replace('data-question="q2"', 'data-question="q1"')
            with self.assertRaisesRegex(ValueError, "ambiguous paragraph"):
                convert()
        with self.changed_source("p2-low-06") as (payload, convert):
            group = payload["questionGroups"][0]
            group["bodyHtml"] = group["bodyHtml"].replace("<th>G</th>", "<th>X</th>")
            with self.assertRaisesRegex(ValueError, "option/header mismatch"):
                convert()

    def test_missing_gap_fails_even_with_a_pinned_source_hash(self):
        with self.changed_source() as (payload, convert):
            group = payload["questionGroups"][0]
            group["bodyHtml"] = group["bodyHtml"].replace('name="q1"', 'name="q2"')
            with self.assertRaisesRegex(ValueError, "native control|duplicate gap"):
                convert()

    def test_unknown_markup_fails_instead_of_silently_losing_content(self):
        for html in ["<img src='diagram.png'>", "<script>alert(1)</script>", "<p>broken</div>"]:
            with self.assertRaises(ValueError):
                converter.TreeParser(html)

    def test_generation_is_deterministic_and_artifact_is_current(self):
        expected = converter.encoded(self.pack)
        self.assertEqual(expected, converter.encoded(converter.build_pack()))
        self.assertEqual(expected, converter.OUTPUT.read_bytes())


if __name__ == "__main__":
    unittest.main()
