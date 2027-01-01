import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

from backup_compatibility import STATISTICS_EXPORT_BASELINES, STATISTICS_RESTORE_BASELINES, STATISTICS_TABLE_CATEGORIES, verify_export
from statistics_contract import aggregate, validate_study
from test_vocabulary import fixture as vocabulary_fixture
from test_dictation import fixture as dictation_fixture
from upgrade_support import baselines
from verify_backup import verify_archive
from verify_statistics import statistics_devices, statistics_layouts


def fixture():
    data = {name: [] for name in STATISTICS_TABLE_CATEGORIES.values()}
    data["vocabulary"] = [vocabulary_fixture()]
    data.update(dictation_fixture())
    data["vocabularyStudy"] = [dict(id="797937e9-e9f6-4fd8-a7f4-ab2b1fcf721b", kind="lookup", entryId=None, lookupKey="study",
                                    startedAt="2026-12-24T15:59:59Z", updatedAt="2026-12-24T16:00:00Z", durationMs=1234, revision=2)]
    return data


class StatisticsContractTests(unittest.TestCase):
    def test_dates_weighted_scores_and_pending_are_independent(self):
        data = fixture()
        data["attempts"] = [dict(id="one", submittedAt="2026-12-25T00:00:00Z", correct=1, total=1, durationMs=2000)]
        data["setAttempts"] = [dict(id="one", submittedAt="2026-12-25T00:00:00Z", correct=1, total=9, durationMs=4000)]
        data["drafts"] = [dict(draftJson=json.dumps(dict(durationMs=7000)))]
        result = aggregate(data, "2026-12-31T12:00:00Z", "Asia/Shanghai", 7)
        self.assertEqual(dict(count=2, durationMs=6000, correct=2, total=10), result["reading"])
        self.assertEqual(dict(count=1, durationMs=7000), result["unfinishedReading"])
        self.assertEqual(1234, result["vocabularyDurationMs"])
        self.assertEqual(0, aggregate(data, "2026-12-31T12:00:00Z", "UTC", 7)["vocabularyViews"])
        self.assertEqual(1, aggregate(data, "2026-12-31T12:00:00Z", "UTC", 30)["vocabularyViews"])

    def test_viewing_identity_and_cascade_references_fail_closed(self):
        data = fixture(); validate_study(data)
        for key, value in (("id", "invalid"), ("durationMs", -1), ("revision", True), ("kind", "other"), ("lookupKey", " STUDY "), ("updatedAt", "2020-01-01T00:00:00Z")):
            changed = copy.deepcopy(data); changed["vocabularyStudy"][0][key] = value
            with self.subTest(key=key), self.assertRaises((ValueError, TypeError)): validate_study(changed)
        changed = copy.deepcopy(data); changed["vocabularyStudy"] *= 2
        with self.assertRaises(ValueError): validate_study(changed)
        row = data["vocabularyStudy"][0]; row.update(kind="saved", lookupKey=None, entryId=data["vocabulary"][0]["id"])
        validate_study(data); data["vocabulary"] = []
        with self.assertRaises(ValueError): validate_study(data)

    def archive(self, path, data, version=6):
        payload = json.dumps(data, ensure_ascii=False).encode()
        manifest = dict(format="evo-learning-backup", formatVersion=version, databaseVersion=version + 1,
                        exportedAt="2026-12-31T00:00:00Z", applicationId="org.ielts.evo.android.debug", versionName="fixture", versionCode=12,
                        counts={key: len(value) for key, value in data.items()}, payloadSha256=hashlib.sha256(payload).hexdigest())
        with zipfile.ZipFile(path, "w") as archive:
            archive.writestr("manifest.json", json.dumps(manifest)); archive.writestr("learning-data.json", payload)

    def test_format_six_requires_fourteen_exact_categories_and_preserves_raw_json(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "backup.zip"; data = fixture()
            self.archive(path, data); self.assertEqual(data, verify_archive(path)[1])
            data.pop("vocabularyStudy"); self.archive(path, data)
            with self.assertRaises(ValueError): verify_archive(path)
            self.archive(path, data, 5); self.assertEqual(data, verify_archive(path)[1])

    def test_legacy_replacement_must_empty_new_timing_category(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "old.zip"; data = fixture(); old = {k: v for k, v in data.items() if k != "vocabularyStudy"}
            self.archive(path, old, 5)
            tables = {}
            for table, category in STATISTICS_TABLE_CATEGORIES.items():
                rows = data[category]; columns = list(rows[0]) if rows else []
                tables[table] = dict(columns=columns, rows=[[row[key] for key in columns] for row in rows])
            snapshot = dict(room_version=7, room_identity_hash="fixture", preferences_sha256=None, tables=tables)
            producer = dict(version_name="fixture", version_code=12)
            with self.assertRaisesRegex(ValueError, "timing"): verify_export(path, snapshot, producer)
            snapshot["tables"]["vocabulary_study"]["rows"] = []
            self.assertTrue(verify_export(path, snapshot, producer)["passed"])

    def test_original_matrix_is_pinned_and_missing_device_evidence_cannot_pass(self):
        registry = baselines()["baselines"]
        historical = {name: spec for name, spec in registry.items() if spec["version_code"] < 12}
        self.assertEqual(12, len(historical)); self.assertEqual(8, len(STATISTICS_EXPORT_BASELINES)); self.assertEqual(7, len(STATISTICS_RESTORE_BASELINES))
        p404 = registry["p4-beta4"]
        self.assertEqual((52799699705, 18261016933), (p404["run_id"], p404["artifact_id"]))
        self.assertEqual("dee953df880c1c5b916585be8ae20dbb050df394", p404["source_commit"])
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(ValueError): statistics_devices(directory, {})
            with self.assertRaises(ValueError): statistics_layouts(directory)


if __name__ == "__main__": unittest.main()
