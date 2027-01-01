import copy
import json
from pathlib import Path
import tempfile
import unittest

from backup_compatibility import DICTATION_EXPORT_BASELINES, DICTATION_RESTORE_BASELINES, DICTATION_TABLE_CATEGORIES
from test_dictation import fixture
from upgrade_support import baselines, ROOM_IDENTITIES
from run_dictation_checks import ENGINE_RESOURCE_VERSION
from verify_dictation import categories, dictation_devices, engine_setup


class DictationEvidenceTests(unittest.TestCase):
    def test_accepted_vocabulary_original_is_hash_pinned_without_losing_baselines(self):
        registry = baselines()["baselines"]
        historical = {name: spec for name, spec in registry.items() if spec["version_code"] < 11}
        self.assertEqual(11, len(historical)); self.assertEqual(7, len(DICTATION_EXPORT_BASELINES)); self.assertEqual(6, len(DICTATION_RESTORE_BASELINES))
        original = registry["p4-beta3"]
        self.assertEqual((52551695281, 18158041177, 10, 5), tuple(original[k] for k in ("run_id", "artifact_id", "version_code", "room_version")))
        self.assertEqual("f0645484a29b1ac50d9516af7b427d246bf5cc3229501742be54d1b26dc5774f", original["apk_sha256"])

    def test_missing_device_or_incomplete_category_evidence_fails_closed(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(ValueError): dictation_devices(Path(directory), {})
        snapshot = dict(room_version=6, room_identity_hash=ROOM_IDENTITIES[6], tables={})
        with self.assertRaises(ValueError): categories(snapshot)

    def test_raw_attempt_columns_are_revalidated_independently(self):
        data = fixture()
        snapshot = dict(room_version=6, room_identity_hash=ROOM_IDENTITIES[6], tables={})
        for table, category in DICTATION_TABLE_CATEGORIES.items():
            records = data.get(category, [])
            columns = list(records[0]) if records else ["id"]
            snapshot["tables"][table] = dict(columns=columns, rows=[[row[key] for key in columns] for row in records])
        original = copy.deepcopy(snapshot)
        self.assertEqual(data["dictationAttempts"], categories(snapshot)["dictationAttempts"])
        self.assertEqual(original, snapshot)
        values = snapshot["tables"]["dictation_attempts"]
        values["rows"][0][values["columns"].index("correct")] = 0
        with self.assertRaises(ValueError): categories(snapshot)

    def test_speech_setup_requires_resources_after_the_process_stops(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary); (directory / "logs").mkdir()
            outputs = {"close-espeak-setup": "", "verify-espeak-setup-stopped": "",
                       "espeak-resources-after-stop": "ready", "espeak-resource-version": ENGINE_RESOURCE_VERSION}
            report = dict(engine=dict(setup_activity_stopped=True, resource_version=ENGINE_RESOURCE_VERSION), commands=[])
            for name, output in outputs.items():
                (directory / "logs" / name).write_text(output)
                report["commands"].append(dict(name=name, passed=True, returncode=0, log=name))
            engine_setup(directory, report)
            for name, bad in (("verify-espeak-setup-stopped", "1234"), ("espeak-resources-after-stop", ""),
                              ("espeak-resource-version", "unfinished")):
                with self.subTest(name=name):
                    (directory / "logs" / name).write_text(bad)
                    with self.assertRaises(ValueError): engine_setup(directory, report)
                    (directory / "logs" / name).write_text(outputs[name])
            report["commands"].reverse()
            with self.assertRaises(ValueError): engine_setup(directory, report)


if __name__ == "__main__": unittest.main()
