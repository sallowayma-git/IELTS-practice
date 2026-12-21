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


class EmulatorWindowTests(unittest.TestCase):
    APP = "mCurrentFocus=Window{abc u0 " + checks.COMPONENT + "}"
    LAUNCHER_ERROR = "mCurrentFocus=Window{def u0 Application Not Responding: com.android.launcher3}"

    def prepare(self, focuses, sdk="37", home="com.android.launcher3/.Launcher", qemu="1"):
        self.commands, self.record, clock = [], {}, [0]
        remaining = iter(focuses)
        last = [focuses[-1]]

        def run(label, *command):
            self.commands.append((label, command))
            if label == "window-is-emulator":
                return qemu
            if label == "window-home":
                return home
            if label.startswith("window-focus-"):
                last[0] = next(remaining, last[0])
                return last[0]
            return "Status: ok"

        def sleep(seconds):
            clock[0] += seconds

        with patch.object(checks.time, "monotonic", side_effect=lambda: clock[0]):
            with patch.object(checks.time, "sleep", side_effect=sleep):
                checks.prepare_emulator_window(run, sdk, self.record)
        return self.record

    def stops(self):
        return [command for _, command in self.commands if "force-stop" in command]

    def test_stable_focus_uses_the_api_specific_dump_without_recovery(self):
        for sdk, section in [("26", "windows"), ("37", "displays")]:
            with self.subTest(sdk=sdk):
                record = self.prepare([self.APP], sdk=sdk)
                self.assertTrue(record["passed"])
                self.assertFalse(record["recovered_launcher"])
                self.assertGreaterEqual(record["seconds"], 8)
                self.assertIn(("window-focus-0", ("shell", "dumpsys", "window", section)), self.commands)
                self.assertEqual([], self.stops())

    def test_observed_quickstep_dialog_is_recorded_and_recovered_once(self):
        record = self.prepare([self.LAUNCHER_ERROR, self.APP])
        self.assertTrue(record["passed"])
        self.assertTrue(record["recovered_launcher"])
        self.assertEqual([("shell", "am", "force-stop", "com.android.launcher3")], self.stops())
        names = [name for name, _ in self.commands]
        self.assertLess(names.index("window-launcher-anr"), names.index("window-recover-launcher"))
        self.assertGreaterEqual(record["seconds"], 9)
        self.assertFalse(any("instrument" in command for _, command in self.commands))

    def test_application_and_system_errors_are_never_dismissed(self):
        for package in [checks.PACKAGE, checks.PACKAGE + ".test", "com.android.systemui", "system", "com.example.other"]:
            for kind in ["Not Responding", "Error"]:
                with self.subTest(package=package, kind=kind):
                    with self.assertRaisesRegex(RuntimeError, "Unrecoverable system error"):
                        self.prepare([f"mCurrentFocus=Window{{abc u0 Application {kind}: {package}}}"])
                    self.assertFalse(self.record["passed"])
                    self.assertEqual([], self.stops())

    def test_launcher_error_must_match_the_resolved_home(self):
        with self.assertRaisesRegex(RuntimeError, "Unrecoverable system error"):
            self.prepare([self.LAUNCHER_ERROR], home="com.android.launcher/.Launcher")
        self.assertEqual([], self.stops())

    def test_unknown_home_cannot_be_force_stopped(self):
        with self.assertRaisesRegex(RuntimeError, "Unrecoverable system error"):
            self.prepare(["mCurrentFocus=Window{abc u0 Application Error: com.example.home}"],
                         home="com.example.home/.Launcher")
        self.assertEqual([], self.stops())

    def test_repeated_launcher_error_fails_without_another_recovery(self):
        with self.assertRaisesRegex(RuntimeError, "Unrecoverable system error"):
            self.prepare([self.LAUNCHER_ERROR, self.APP, self.LAUNCHER_ERROR])
        self.assertEqual(1, len(self.stops()))
        self.assertFalse(self.record["passed"])

    def test_physical_device_is_rejected_before_launch_or_force_stop(self):
        with self.assertRaisesRegex(RuntimeError, "disposable emulator"):
            self.prepare([self.LAUNCHER_ERROR], qemu="0")
        self.assertEqual(1, len(self.commands))
        self.assertEqual([], self.stops())

    def test_missing_home_identity_fails_before_launch(self):
        with self.assertRaisesRegex(RuntimeError, "home activity"):
            self.prepare([self.APP], home="No activity found")
        self.assertFalse(any("am" in command for _, command in self.commands))

    def test_focus_interruption_restarts_the_stability_interval(self):
        record = self.prepare([self.APP] * 6 + ["mCurrentFocus=null", self.APP])
        self.assertTrue(record["passed"])
        self.assertEqual(15, record["seconds"])

    def test_unrelated_or_missing_focus_times_out(self):
        for focus in ["mCurrentFocus=null", "mCurrentFocus=Window{abc u0 com.android.launcher3/.Launcher}"]:
            with self.subTest(focus=focus):
                with self.assertRaisesRegex(RuntimeError, "did not retain focus"):
                    self.prepare([focus])
                self.assertFalse(self.record["passed"])
                self.assertEqual([], self.stops())
                self.assertEqual(30, sum(name.startswith("window-focus-") for name, _ in self.commands))

    def test_nonfocused_error_or_activity_title_does_not_trigger_recovery(self):
        record = self.prepare([self.APP + "\nWindow #2 Window{def u0 Application Error: com.android.launcher3}:"])
        self.assertTrue(record["passed"])
        self.assertEqual([], self.stops())
        with self.assertRaisesRegex(RuntimeError, "did not retain focus"):
            self.prepare(["mCurrentFocus=Window{abc u0 com.example.app/Activity Application Error: com.android.launcher3}"])
        self.assertEqual([], self.stops())


if __name__ == "__main__":
    unittest.main()
