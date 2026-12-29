import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

from mistake_contract import collected, identity, validate_backfill, validate_mistakes
from upgrade_support import baselines
from verify_backup import verify_archive
import verify_mistakes as gate


class MistakeContractTests(unittest.TestCase):
    def source(self):
        attempt = {"id": "original", "submittedAt": "2026-12-28T00:00:00Z",
                   "asset": {"id": "asset", "title": "Frozen passage", "groups": [
                       {"id": "shared", "sharedSelection": True, "questions": [{"id": "q1"}, {"id": "q2"}]},
                       {"id": "ordinary", "questions": [{"id": "q3"}]}]},
                   "score": {"comparisons": [{"questionId": "q1", "isCorrect": True},
                                              {"questionId": "q2", "isCorrect": False},
                                              {"questionId": "q3", "isCorrect": False}]}}
        raw = "\n " + json.dumps(attempt) + " \n"
        source, entries = collected("passage", raw)
        data = {"mistakeSources": [{"id": source["id"], "snapshotJson": json.dumps(source)}],
                "mistakes": [{"id": e["id"], "sourceId": e["sourceId"], "entryJson": json.dumps(e)} for e in entries.values()],
                "reviewDrafts": [], "reviewAttempts": []}
        return raw, source, entries, data

    def test_original_decisions_preserve_partial_group_and_raw_snapshot(self):
        raw, source, entries, data = self.source()
        self.assertEqual(raw, source["attemptJson"])
        self.assertEqual({("group", "shared"), ("question", "q3")}, {(e["unitKind"], e["unitId"]) for e in entries.values()})
        self.assertEqual(["q2"], next(e for e in entries.values() if e["unitKind"] == "group")["wrongQuestionIds"])
        self.assertNotEqual(identity("passage", "original"), identity("set", "original"))
        self.assertNotEqual(identity("a:b", "c"), identity("a", "b:c"))
        validate_mistakes(data)
        damaged = copy.deepcopy(data)
        damaged["mistakes"][0]["sourceId"] = "other"
        with self.assertRaises(ValueError):
            validate_mistakes(damaged)

    def test_backfill_requires_exact_new_rows_and_no_invented_review_progress(self):
        raw, _, _, data = self.source()
        tables = {"attempts": {"columns": ["attemptJson"], "rows": [[raw]]}}
        for table, category in (("mistake_sources", "mistakeSources"), ("mistakes", "mistakes"),
                                ("review_drafts", "reviewDrafts"), ("review_attempts", "reviewAttempts")):
            values = data[category]
            columns = list(values[0]) if values else []
            tables[table] = {"columns": columns, "rows": [list(v.values()) for v in values]}
        snapshot = {"tables": tables}
        self.assertEqual({"sources": 1, "mistakes": 2}, validate_backfill(snapshot))
        deleted = copy.deepcopy(snapshot); deleted["tables"]["mistakes"]["rows"].pop()
        with self.assertRaisesRegex(ValueError, "grading"):
            validate_backfill(deleted)
        changed = copy.deepcopy(snapshot)
        changed["tables"]["review_drafts"] = {"columns": ["id"], "rows": [["unexpected"]]}
        with self.assertRaisesRegex(ValueError, "progress"):
            validate_backfill(changed)

    def test_new_format_restores_deleted_subset_and_rejects_dangling_sources(self):
        _, _, _, data = self.source()
        data["mistakes"].pop(); validate_mistakes(data)
        data["mistakes"].clear()
        with self.assertRaisesRegex(ValueError, "Unused"):
            validate_mistakes(data)
        data["mistakeSources"].clear(); validate_mistakes(data)

    def test_new_format_requires_all_ten_categories_even_when_empty(self):
        data = {key: [] for key in ("drafts", "attempts", "annotationVersions", "annotations", "setDrafts", "setAttempts",
                                   "mistakeSources", "mistakes", "reviewDrafts", "reviewAttempts")}
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "backup.zip"
            for missing in (False, True):
                value = dict(data)
                if missing: del value["reviewAttempts"]
                payload = json.dumps(value).encode()
                manifest = {"format": "evo-learning-backup", "formatVersion": 3, "databaseVersion": 4,
                            "counts": {k: 0 for k in data}, "payloadSha256": hashlib.sha256(payload).hexdigest()}
                with zipfile.ZipFile(path, "w") as archive:
                    archive.writestr("manifest.json", json.dumps(manifest)); archive.writestr("learning-data.json", payload)
                if missing:
                    with self.assertRaisesRegex(ValueError, "categories"): verify_archive(path)
                else: self.assertEqual(data, verify_archive(path)[1])

    def test_candidate_gate_retains_profiles_and_pins_accepted_original(self):
        self.assertEqual(13, len(gate.DEVICE_COUNTS)); self.assertEqual(309, sum(gate.DEVICE_COUNTS.values()))
        self.assertEqual(110, gate.DEVICE_COUNTS["android-device-26-baseline/phone"])
        original = baselines()["baselines"]["p4-beta1"]
        self.assertEqual((52093198402, 17969632795, 8, 3),
                         tuple(original[k] for k in ("run_id", "artifact_id", "version_code", "room_version")))
        self.assertEqual("74b9fce6006316ea669faeebd82c919d128d07c4", original["source_commit"])
        self.assertTrue({"p1", "p2-04", "p2-05", "p2-beta2", "p3-beta3", "p3-beta4", "p3-beta5", "p3-stable", "p4-beta1"} <= set(baselines()["baselines"]))

    def test_missing_device_upgrade_or_receiver_evidence_cannot_pass(self):
        with tempfile.TemporaryDirectory() as temporary:
            for verify in (gate.devices, gate.upgrades, gate.rejections):
                with self.subTest(gate=verify.__name__), self.assertRaises(ValueError): verify(Path(temporary), {})
