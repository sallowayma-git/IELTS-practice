import copy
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

    def test_exact_pack_and_option_coverage(self):
        self.assertEqual(list(converter.IDS), [a["id"] for a in self.pack["assets"]])
        self.assertEqual(80, sum(len(g["questions"]) for a in self.pack["assets"] for g in a["groups"]))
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
        for asset in self.pack["assets"]:
            for group in asset["groups"]:
                if group["kind"].endswith("_completion"):
                    text = " ".join(b["text"] for b in group["blocks"])
                    for q in group["questions"]:
                        self.assertIn(f'〔{q["displayNumber"]}〕', text)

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
