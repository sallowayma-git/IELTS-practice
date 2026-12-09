import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

from tempfile import TemporaryDirectory
from unittest import TestCase

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/sentence-analysis"))
from export_sentences import PAYLOADS, export_exam, split_sentences
from import_analyses import Rejected, encode, import_analyses, validate


def assert_passage_snapshot(exam, count, digest):
    rows = list(export_exam(json.loads((PAYLOADS / f"{exam}.json").read_text(encoding="utf-8"))))
    snapshot = "".join(json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n" for row in rows)
    assert len(rows) == count
    assert hashlib.sha256(snapshot.encode("utf-8")).hexdigest() == digest


def assert_abbreviations_decimals_and_quotes():
    assert list(split_sentences(
        "Dr. Jones and Mr. Fox visited the U.S. in c. 1990. "
        "They measured 3.14 cm, e.g. on paper, i.e. with rulers, etc. "
        "“It worked!” They returned."
    )) == [
        "Dr. Jones and Mr. Fox visited the U.S. in c. 1990.",
        "They measured 3.14 cm, e.g. on paper, i.e. with rulers, etc.",
        "“It worked!”",
        "They returned.",
    ]


def assert_name_initials_keep_the_sentence_together():
    assert list(split_sentences(
        "In 1943, Maurice Ewing and J. L. Worzel conducted an experiment. "
        "William B. Cohen described it. Studies by J. I. P. de Vries et al. confirmed it. "
        "She wrote as ‘K. Mansfield’. They looked for a letter X. When it appeared, they stopped. "
        "It ended in World War I. The researchers returned."
    )) == [
        "In 1943, Maurice Ewing and J. L. Worzel conducted an experiment.",
        "William B. Cohen described it.",
        "Studies by J. I. P. de Vries et al. confirmed it.",
        "She wrote as ‘K. Mansfield’.",
        "They looked for a letter X.",
        "When it appeared, they stopped.",
        "It ended in World War I.",
        "The researchers returned.",
    ]


def assert_terminal_abbreviations():
    assert list(split_sentences(
        "It came from the U.S. Department of Education. The books arrived in the U.S. "
        "They remained there. Construction took place between 18 B.C. and 12 B.C. "
        "Cestius' pyramid still stands. They made observations at Flagstaff, Arizona, U.S.A. "
        "Lowell described the canals. D.H. Lawrence wrote about it."
    )) == [
        "It came from the U.S. Department of Education.",
        "The books arrived in the U.S.",
        "They remained there.",
        "Construction took place between 18 B.C. and 12 B.C.",
        "Cestius' pyramid still stands.",
        "They made observations at Flagstaff, Arizona, U.S.A.",
        "Lowell described the canals.",
        "D.H. Lawrence wrote about it.",
    ]


def fixture_record(sentence_id, tokens):
    return {
        "sentenceId": sentence_id,
        "gist": "Test fixture",
        "skeleton": "Test fixture",
        "nodes": [
            {"id": str(index), "text": token, "role": "attribute", "form": "word",
             "zh": "测试", "rel": "测试", "tags": []}
            for index, token in enumerate(tokens)
        ],
    }


def assert_offsets_use_original_utf16_positions_with_normalization():
    text = "😀“tree”\u00a0 \u00a0— grows."
    record = fixture_record("fixture:A:0", ["😀", '"tree"', "-", "grows"])
    nodes = validate(record, text)["nodes"]
    assert [(node["start"], node["end"]) for node in nodes] == [(0, 2), (2, 8), (11, 12), (13, 18)]
    assert all("text" not in node for node in nodes)


def assert_rejection_reason(update, reason):
    record = fixture_record("fixture:A:0", ["alpha", "beta", "gamma", "delta"])
    record["nodes"][-1].update(update)
    if reason == "parent cycle":
        record["nodes"][0]["parent"] = "0"
    with TestCase().assertRaisesRegex(Rejected, reason):
        validate(record, "alpha beta gamma delta")


def assert_ten_exam_import(tmp_path):
    rows = []
    for path in sorted(PAYLOADS.glob("*.json"))[:10]:
        rows.append(next(row for row in export_exam(json.loads(path.read_text(encoding="utf-8")))
                         if len(row["text"].split()) >= 4))
    sentences = tmp_path / "sentences.jsonl"
    analyses = tmp_path / "analyses.jsonl"
    rejects = tmp_path / "rejects.jsonl"
    output = tmp_path / "units"
    sentences.write_text("\n".join(map(encode, rows)), encoding="utf-8")
    records = [fixture_record(row["sentenceId"], row["text"].split()[:4]) for row in rows]
    records[7]["nodes"][0]["role"] = "invalid"
    records[8]["nodes"][0]["text"] = "not in the source paragraph"
    records[9] = {"skip": True}
    analyses.write_text("\n".join(map(encode, records)) + "\n{\n", encoding="utf-8")

    stats, reasons = import_analyses(sentences, analyses, output, rejects)
    assert stats == {"total": 11, "passed": 7, "rejected": 3, "skip": 1}
    assert reasons == {"invalid JSON": 1, "invalid role": 1, "text outside parent": 1}
    assert Counter(json.loads(line)["reason"] for line in rejects.read_text().splitlines()) == reasons
    assert len(list(output.glob("*.json"))) == 10
    packed = json.loads((output / f"{rows[0]['examId']}.json").read_text(encoding="utf-8"))[0]
    assert packed["analysis"]["textHash"] == hashlib.sha256(rows[0]["text"].encode("utf-8")).hexdigest()
    print(stats, reasons)


class SentenceAnalysisTest(TestCase):
    def test_passage_snapshots(self):
        cases = [
            ("p1-high-01", 44, "934f659a6364ec9c8a1fdc8ada85f98c3aaf3dfcf43fdda12b93ae237819a372"),
            ("p1-medium-182", 38, "fab7272c38baff70536c3d1fcadbd48bd4a2751601e1a827c5de5fa91483893e"),
            ("p2-medium-213", 41, "ab62e34a2b65e90231949080103b25c76ce006fa69aec09760937eb1eba4fe3b"),
        ]
        for exam, count, digest in cases:
            with self.subTest(exam=exam):
                assert_passage_snapshot(exam, count, digest)

    def test_abbreviations_decimals_and_quotes(self):
        assert_abbreviations_decimals_and_quotes()

    def test_name_initials(self):
        assert_name_initials_keep_the_sentence_together()

    def test_terminal_abbreviations(self):
        assert_terminal_abbreviations()

    def test_utf16_offsets(self):
        assert_offsets_use_original_utf16_positions_with_normalization()

    def test_rejection_reasons(self):
        cases = [
            ({"parent": "0"}, "parent cycle"),
            ({"parent": "missing"}, "unknown parent"),
            ({"role": "unknown"}, "invalid role"),
            ({"form": "unknown"}, "invalid form"),
            ({"tags": ["unknown"]}, "invalid tags"),
            ({"zh": "字" * 21}, "zh exceeds 20 Chinese characters"),
            ({"rel": "修饰整个定语从句内容"}, "rel requires"),
            ({"text": "beta"}, "sibling overlap or order"),
            ({"text": "missing"}, "text outside parent"),
        ]
        for update, reason in cases:
            with self.subTest(reason=reason):
                assert_rejection_reason(update, reason)

    def test_ten_exam_import(self):
        with TemporaryDirectory() as directory:
            assert_ten_exam_import(Path(directory))
