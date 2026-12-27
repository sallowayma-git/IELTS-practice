import hashlib
import json
from pathlib import Path
import tempfile
import unittest
import zipfile
from verify_backup import verify_archive


class BackupTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.archive = Path(self.temp.name) / "backup.zip"
        self.fixtures = Path(__file__).with_name("fixtures")
        self.payload = (self.fixtures / "backup-v1-learning-data.json").read_bytes()
        self.manifest = json.loads((self.fixtures / "backup-v1-manifest.json").read_text(encoding="utf-8"))

    def write(self, extra=False):
        with zipfile.ZipFile(self.archive, "w") as archive:
            archive.writestr("manifest.json", json.dumps(self.manifest))
            archive.writestr("learning-data.json", self.payload)
            if extra:
                archive.writestr("display-preferences.json", "{}")

    def test_synthetic_golden_archive_has_exact_payload_digest_and_frozen_json(self):
        self.write()
        manifest, data = verify_archive(self.archive)
        self.assertEqual(hashlib.sha256(self.payload).hexdigest(), manifest["payloadSha256"])
        self.assertEqual({"drafts": 1, "attempts": 1, "annotationVersions": 2, "annotations": 1}, manifest["counts"])
        self.assertEqual(7, json.loads(data["drafts"][0]["draftJson"])["revision"])
        self.assertIn("🌿", data["annotations"][0]["note"])

    def test_truncated_payload_and_extra_entries_are_rejected(self):
        self.payload = self.payload[:-1]
        self.write()
        with self.assertRaisesRegex(ValueError, "digest"):
            verify_archive(self.archive)
        self.write(extra=True)
        with self.assertRaisesRegex(ValueError, "entries"):
            verify_archive(self.archive)

    def test_wrong_version_and_counts_are_rejected(self):
        self.manifest["formatVersion"] = 2
        self.write()
        with self.assertRaisesRegex(ValueError, "format"):
            verify_archive(self.archive)
        self.manifest["formatVersion"] = 1
        self.manifest["counts"]["drafts"] = 10
        self.write()
        with self.assertRaisesRegex(ValueError, "count"):
            verify_archive(self.archive)

    def test_v2_requires_both_new_categories_and_preserves_old_record_json(self):
        original = json.loads(self.payload)
        data = dict(original, setDrafts=[], setAttempts=[])
        self.payload = json.dumps(data, ensure_ascii=False).encode()
        self.manifest.update(formatVersion=2, databaseVersion=3, payloadSha256=hashlib.sha256(self.payload).hexdigest())
        self.manifest["counts"].update(setDrafts=0, setAttempts=0)
        self.write()
        manifest, actual = verify_archive(self.archive)
        self.assertEqual(2, manifest["formatVersion"])
        self.assertEqual(original["drafts"], actual["drafts"])
        del data["setDrafts"]
        self.payload = json.dumps(data).encode()
        self.manifest["payloadSha256"] = hashlib.sha256(self.payload).hexdigest()
        self.write()
        with self.assertRaisesRegex(ValueError, "categories"):
            verify_archive(self.archive)

    def test_missing_versions_are_rejected_even_with_a_matching_digest(self):
        data = json.loads(self.payload)
        data["annotationVersions"] = []
        self.payload = json.dumps(data).encode()
        self.manifest["counts"]["annotationVersions"] = 0
        self.manifest["payloadSha256"] = hashlib.sha256(self.payload).hexdigest()
        self.write()
        with self.assertRaisesRegex(ValueError, "version"):
            verify_archive(self.archive)
