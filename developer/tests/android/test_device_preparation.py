import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import run_device_checks as checks


def result(stdout="", stderr="", code=0):
    return subprocess.CompletedProcess([], code, stdout, stderr)


class EmulatorPreparationTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.output = Path(self.directory.name)

    def prepare(self, responses):
        with patch.object(checks.subprocess, "run", side_effect=responses) as run:
            with patch.object(checks.time, "sleep") as sleep:
                record = checks.prepare_rooted_emulator("adb", "emulator-5554", self.output)
        for call in run.call_args_list:
            self.assertEqual(["adb", "-s", "emulator-5554"], call.args[0][:3])
            self.assertEqual(30, call.kwargs["timeout"])
        return record, run, sleep

    def test_root_disconnect_recovers_with_verified_uid_and_retained_logs(self):
        record, run, sleep = self.prepare([
            result(), result(stderr="adb: unable to connect for root: closed\n", code=1),
            result(), result("adbd is already running as root\n"), result(), result("0\n"),
        ])
        self.assertTrue(record["passed"])
        self.assertEqual([False, True], [attempt["passed"] for attempt in record["attempts"]])
        self.assertEqual(["adb", "-s", "emulator-5554", "shell", "id", "-u"], run.call_args.args[0])
        sleep.assert_called_once_with(2)
        self.assertIn("unable to connect for root: closed", (self.output / "root-test-emulator-attempt-1.txt").read_text())
        self.assertIn("adbd is already running as root", (self.output / "root-test-emulator.txt").read_text())

    def test_persistent_disconnect_stops_after_three_attempts(self):
        record, run, sleep = self.prepare([
            result(), result(stderr="adb: unable to connect for root: closed\n", code=1),
        ] * 3)
        self.assertFalse(record["passed"])
        self.assertEqual(3, len(record["attempts"]))
        self.assertEqual(6, run.call_count)
        self.assertEqual(2, sleep.call_count)
        self.assertIn("closed", record["error"])

    def test_root_permission_failure_is_not_retried(self):
        record, run, sleep = self.prepare([
            result(), result(stderr="adbd cannot run as root in production builds\n", code=1),
        ])
        self.assertFalse(record["passed"])
        self.assertEqual(2, run.call_count)
        sleep.assert_not_called()

    def test_successful_root_command_still_requires_root_shell(self):
        record, run, sleep = self.prepare([
            result(), result("adbd cannot run as root in production builds\n"), result(), result("2000\n"),
        ])
        self.assertFalse(record["passed"])
        self.assertIn("UID 0", record["error"])
        sleep.assert_not_called()

    def test_offline_transport_after_restart_is_reconnected(self):
        record, run, sleep = self.prepare([
            result(), result("restarting adbd as root\n"), result(), result(stderr="error: device offline\n", code=1),
            result(), result("adbd is already running as root\n"), result(), result("0\n"),
        ])
        self.assertTrue(record["passed"])
        self.assertEqual(2, len(record["attempts"]))
        sleep.assert_called_once_with(2)

    def test_preparation_timeout_is_bounded_and_fails_after_retries(self):
        record, run, sleep = self.prepare([
            subprocess.TimeoutExpired(["adb", "-s", "emulator-5554", "wait-for-device"], 30),
        ] * 3)
        self.assertFalse(record["passed"])
        self.assertEqual(3, run.call_count)
        self.assertEqual(2, sleep.call_count)
        self.assertIn("timed out", record["error"])


if __name__ == "__main__":
    unittest.main()
