import hashlib
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

from backup_compatibility import VOCABULARY_EXPORT_BASELINES, VOCABULARY_RESTORE_BASELINES
from test_vocabulary import fixture
from upgrade_support import baselines
from verify_backup import verify_archive
import verify_vocabulary as gate


class VocabularyEvidenceTests(unittest.TestCase):
    def test_retains_all_profiles_and_pins_the_independently_accepted_original(self):
        self.assertEqual(13, len(gate.DEVICE_COUNTS))
        self.assertEqual(350, sum(gate.DEVICE_COUNTS.values()))
        self.assertEqual(10, len([b for b in baselines()["baselines"].values() if b["version_code"] < 10]))
        self.assertEqual(6, len(VOCABULARY_EXPORT_BASELINES)); self.assertEqual(5, len(VOCABULARY_RESTORE_BASELINES))
        source = baselines()["baselines"]["p4-beta2"]
        self.assertEqual((52288940362, 18048161462, 9, 4), tuple(source[k] for k in ("run_id", "artifact_id", "version_code", "room_version")))
        self.assertEqual("0d3005d7c420fcef6b449d7cfc99c4ba7eda607f", source["source_commit"])

    def test_missing_raw_device_and_compatibility_evidence_cannot_pass(self):
        with tempfile.TemporaryDirectory() as directory:
            for verify in (gate.devices, gate.upgrades, gate.rejections):
                with self.subTest(verify=verify.__name__), self.assertRaises(ValueError): verify(Path(directory), {})

    def test_valid_checksum_does_not_hide_invalid_vocabulary_in_format_four(self):
        data = dict.fromkeys(("drafts", "attempts", "annotationVersions", "annotations", "setDrafts", "setAttempts",
                              "mistakeSources", "mistakes", "reviewDrafts", "reviewAttempts"), [])
        data["vocabulary"] = [fixture()]
        with tempfile.TemporaryDirectory() as directory:
            for invalid in (False, True):
                if invalid: data["vocabulary"][0]["revision"] = 99
                payload = json.dumps(data).encode()
                manifest = dict(format="evo-learning-backup", formatVersion=4, databaseVersion=5,
                                counts={key: len(rows) for key, rows in data.items()}, payloadSha256=hashlib.sha256(payload).hexdigest())
                path = Path(directory) / "backup.zip"
                with zipfile.ZipFile(path, "w") as archive:
                    archive.writestr("manifest.json", json.dumps(manifest)); archive.writestr("learning-data.json", payload)
                if invalid:
                    with self.assertRaises(ValueError): verify_archive(path)
                else: self.assertEqual(data, verify_archive(path)[1])
