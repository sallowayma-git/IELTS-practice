import json
from pathlib import Path
import tempfile
import unittest

import verify_reading_sets as verification


class ReadingSetEvidenceTests(unittest.TestCase):
    def test_matrix_retains_old_profiles_and_requires_new_set_executions(self):
        self.assertEqual(260, sum(verification.DEVICE_COUNTS.values()))
        self.assertEqual(13, len(verification.DEVICE_COUNTS))
        self.assertEqual(91, verification.DEVICE_COUNTS["android-device-26-baseline/phone"])
        self.assertEqual(91, verification.DEVICE_COUNTS["android-device-37.0-baseline/phone"])

    def test_missing_device_upgrade_or_receiver_evidence_cannot_pass(self):
        with tempfile.TemporaryDirectory() as temporary:
            for verify in (verification.devices, verification.upgrades, verification.rejections):
                with self.subTest(gate=verify.__name__), self.assertRaises(ValueError):
                    verify(Path(temporary), {})

    def test_failed_or_mismatched_device_report_is_rejected_before_reading_logs(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            folder = root / "android-device-26-baseline/phone"
            folder.mkdir(parents=True)
            for report in ({"passed": False}, {"passed": True, "device_kind": "physical"},
                           {"passed": True, "device_kind": "emulator", "build": {"source_commit": "other"}}):
                (folder / "device-report.json").write_text(json.dumps(report))
                with self.assertRaises(ValueError):
                    verification.devices(root, {})

    def test_failed_missing_and_partial_command_runs_are_rejected(self):
        for rows in ([], [{"name": "expected", "passed": False}], [{"name": "other", "passed": True}]):
            with self.assertRaises(ValueError):
                verification.commands({"commands": rows}, {"expected"})
        verification.commands({"commands": [{"name": "expected", "passed": True}]}, {"expected"})


if __name__ == "__main__":
    unittest.main()
