#!/usr/bin/env python3
"""Run the offline acceptance journey against an explicitly selected emulator.

The device is test-owned: these tests clear the preview app's database. They never
target a physical device or the eventual release application ID.
"""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time

from build_info import sha256

PACKAGE = "org.ielts.evo.android.debug"
RUNNER = PACKAGE + ".test/androidx.test.runner.AndroidJUnitRunner"
COMPONENT = PACKAGE + "/org.ielts.evo.android.MainActivity"

ADAPTATION_PROFILES = {
    "phone": ("1080x2400", "420", "1.0"),
    "compact": ("1080x2400", "480", "1.0"),
    "compact-large-font": ("1080x2400", "480", "2.0"),
    "tablet": ("1200x1600", "160", "1.0"),
    "tablet-large-font": ("1200x1600", "160", "2.0"),
    "boundary": ("800x1280", "160", "1.0"),
    "physical-tablet": ("1200x2000", "280", "1.0"),
    "physical-tablet-large-font": ("1200x2000", "280", "2.0"),
}


def instrumentation_passed(text, expected):
    counts = re.findall(r"OK \((\d+) tests?\)", text)
    completed = re.findall(r"^INSTRUMENTATION_STATUS_CODE:\s*0\s*$", text, re.MULTILINE)
    return (counts == [str(expected)] and len(completed) == expected and
            not re.search(r"FAILURES!!!|INSTRUMENTATION_FAILED|INSTRUMENTATION_RESULT: shortMsg|"
                          r"INSTRUMENTATION_STATUS_CODE:\s*-[234]", text))


def override_value(text, label):
    match = re.search(r"^Override " + label + r":\s*(\S+)", text, re.MULTILINE)
    return match[1] if match else "reset"


def interrupt_restore(adb, serial, output, stage, run):
    """Observe a real checkpoint, kill the process, retain the aborted test log."""
    command = [adb, "-s", serial, "shell", "am", "instrument", "-w", "-r", "-e", "class",
               "org.ielts.evo.android.RestoreProcessTest#interruptAtStage", "-e", "restoreStage", stage, RUNNER]
    with (output / f"restore-{stage}-interrupted.txt").open("w", encoding="utf-8") as log:
        process = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 90
            while time.monotonic() < deadline:
                if process.poll() is not None:
                    raise RuntimeError("Restore stage exited before the kill checkpoint: " + stage)
                signal = subprocess.run([adb, "-s", serial, "exec-out", "run-as", PACKAGE,
                                         "cat", "files/restore-test-ready"], capture_output=True, timeout=10)
                if signal.returncode == 0 and signal.stdout.decode().strip() == stage:
                    break
                time.sleep(0.5)
            else:
                raise RuntimeError("Restore checkpoint was not reached: " + stage)
            pid = run(f"restore-{stage}-pid", "shell", "pidof", PACKAGE).strip()
            if not pid:
                raise RuntimeError("Checkpoint must belong to a running app process")
            run(f"restore-{stage}-force-stop", "shell", "am", "force-stop", PACKAGE)
            process.wait(timeout=30)
            # pidof exits 1 when the app is stopped. Do not treat the deliberately
            # interrupted instrumentation as a successful JUnit execution.
            stopped = subprocess.run([adb, "-s", serial, "shell", "pidof", PACKAGE], capture_output=True, timeout=10)
            if stopped.returncode != 1 or stopped.stdout.strip():
                raise RuntimeError("App process survived the requested force-stop")
            return {"name": f"restore-{stage}-interruption", "passed": True,
                    "checkpoint_observed": stage, "process_stopped": True,
                    "intentionally_interrupted": True, "junit_pass": False}
        finally:
            if process.poll() is None:
                subprocess.run([adb, "-s", serial, "shell", "am", "force-stop", PACKAGE], timeout=10, check=True)
                process.wait(timeout=30)


def prepare_rooted_emulator(adb, serial, output):
    """Recover only preparation transport failures; never retry acceptance tests."""
    started = time.monotonic()
    record = {"name": "root-test-emulator", "passed": False, "attempts": []}
    commands = [("wait-for-device",), ("root",), ("wait-for-device",), ("shell", "id", "-u")]
    transient = re.compile(
        r"unable to connect for root: closed|error: closed|device offline|"
        r"device '[^']+' not found|connection reset by peer", re.IGNORECASE,
    )
    logs = []
    for number in range(1, 4):
        attempt = {"number": number, "passed": False}
        details = []
        retryable = False
        for command in commands:
            details.append("$ adb -s " + serial + " " + " ".join(command))
            try:
                result = subprocess.run(
                    [adb, "-s", serial, *command], capture_output=True, text=True,
                    encoding="utf-8", errors="replace", timeout=30,
                )
            except subprocess.TimeoutExpired:
                attempt["error"] = "ADB preparation command timed out after 30 seconds"
                details.append(attempt["error"])
                retryable = True
                break
            text = result.stdout + result.stderr
            details.append(text)
            if result.returncode != 0:
                attempt["error"] = text.strip() or f"ADB exited with status {result.returncode}"
                retryable = bool(transient.search(text))
                break
            if command == ("shell", "id", "-u") and result.stdout.strip() != "0":
                attempt["error"] = "Offline acceptance requires emulator shell UID 0"
                details.append(attempt["error"])
                break
        else:
            attempt["passed"] = True
        log = f"root-test-emulator-attempt-{number}.txt"
        (output / log).write_text("\n".join(details) + "\n", encoding="utf-8")
        attempt["log"] = log
        record["attempts"].append(attempt)
        logs.append(f"Attempt {number}\n" + "\n".join(details))
        if attempt["passed"]:
            record["passed"] = True
            break
        if not retryable or number == 3:
            record["error"] = attempt["error"]
            break
        time.sleep(2)
    (output / "root-test-emulator.txt").write_text("\n\n".join(logs) + "\n", encoding="utf-8")
    record["seconds"] = round(time.monotonic() - started, 2)
    return record


def prepare_emulator_window(run, sdk, record):
    """Establish app focus before tests; recover one observed AOSP launcher error."""
    record.update(name="window-preflight", passed=False, recovered_launcher=False)
    if run("window-is-emulator", "shell", "getprop", "ro.kernel.qemu").strip() != "1":
        raise RuntimeError("Window preparation requires a disposable emulator")
    resolved = run("window-home", "shell", "cmd", "package", "resolve-activity", "--brief",
                   "-a", "android.intent.action.MAIN", "-c", "android.intent.category.HOME")
    components = re.findall(r"^([\w.]+/[\w.$]+)$", resolved, re.MULTILINE)
    if len(components) != 1:
        raise RuntimeError("Cannot identify the emulator's home activity")
    launcher = components[0].split("/", 1)[0]
    record["home_activity"] = components[0]
    run("window-launch", "shell", "am", "start", "-W", "-n", COMPONENT)
    started = time.monotonic()
    stable_since = None
    sample = 0
    # Window focus moved from the windows dump to the displays dump in API 29.
    section = "displays" if int(sdk) >= 29 else "windows"
    while time.monotonic() - started < 30:
        dump = run(f"window-focus-{sample}", "shell", "dumpsys", "window", section)
        sample += 1
        titles = re.findall(r"^\s*mCurrentFocus=Window\{[0-9a-fA-F]+ u-?\d+ ([^\r\n}]+)\}",
                            dump, re.MULTILINE)
        errors = [re.fullmatch(r"Application (?:Not Responding|Error): ([\w.]+)(?::[\w.-]+)?", title)
                  for title in titles]
        errors = [match[1] for match in errors if match]
        if errors:
            # Never dismiss an application, System UI, or unknown process failure.
            if (set(errors) != {launcher} or launcher not in {"com.android.launcher3", "com.android.launcher"}
                    or record["recovered_launcher"]):
                raise RuntimeError("Unrecoverable system error window before tests: " + ", ".join(errors))
            run("window-launcher-anr", "shell", "dumpsys", "activity", "lastanr")
            run("window-recover-launcher", "shell", "am", "force-stop", launcher)
            record["recovered_launcher"] = True
            run("window-relaunch", "shell", "am", "start", "-W", "-n", COMPONENT)
            stable_since = None
        elif titles == [COMPONENT]:
            now = time.monotonic()
            if stable_since is None:
                stable_since = now
            # Observe startup/configuration settling before the first system tap.
            if now - stable_since >= 8:
                record.update(passed=True, seconds=round(now - started, 2), focus_samples=sample)
                return
        else:
            stable_since = None
        time.sleep(1)
    raise RuntimeError("Application window did not retain focus before tests")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    parser.add_argument("--apk", type=Path, required=True)
    parser.add_argument("--test-apk", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    profiles = parser.add_mutually_exclusive_group()
    profiles.add_argument("--tablet-only", action="store_true")
    profiles.add_argument("--large-font-only", action="store_true")
    profiles.add_argument("--adaptation-profile", choices=ADAPTATION_PROFILES)
    parser.add_argument("--build-info", type=Path)
    args = parser.parse_args()
    if not args.serial.startswith("emulator-"):
        raise SystemExit("Acceptance tests require an explicitly selected emulator")
    if (args.output / "device-report.json").exists():
        raise SystemExit("Use a fresh output directory; previous evidence must not be overwritten")
    args.output.mkdir(parents=True, exist_ok=True)
    adb = str(Path(os.environ["ANDROID_HOME"]) / "platform-tools" / ("adb.exe" if os.name == "nt" else "adb")) if os.environ.get("ANDROID_HOME") else "adb"
    records = []
    device = {}
    captured = False
    restore = []
    failed = False

    def run(label, *command, instrument=False, expected_tests=None):
        started = time.monotonic()
        try:
            result = subprocess.run([adb, "-s", args.serial, *map(str, command)], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=1200 if instrument else 60)
        except (subprocess.TimeoutExpired, OSError) as error:
            partial = []
            for value in (getattr(error, "stdout", None), getattr(error, "stderr", None)):
                if value:
                    partial.append(value.decode("utf-8", errors="replace") if isinstance(value, bytes) else value)
            partial.append(str(error))
            (args.output / f"{label}.txt").write_text("\n".join(partial), encoding="utf-8")
            records.append({"name": label, "passed": False, "error": str(error)})
            raise
        text = result.stdout + result.stderr
        (args.output / f"{label}.txt").write_text(text, encoding="utf-8")
        ok = result.returncode == 0
        if instrument:
            ok = ok and instrumentation_passed(text, expected_tests)
        record = {"name": label, "passed": ok, "seconds": round(time.monotonic() - started, 2)}
        if instrument:
            record.update(expected_tests=expected_tests,
                          completed_tests=len(re.findall(r"^INSTRUMENTATION_STATUS_CODE:\s*0\s*$", text, re.MULTILINE)),
                          reported_tests=[int(value) for value in re.findall(r"OK \((\d+) tests?\)", text)])
        records.append(record)
        print(label, "PASS" if ok else "FAIL", flush=True)
        if not ok:
            raise RuntimeError(text[-8000:])
        return text

    def instrument(label, classes, expected_tests=1, wide=False, extra_args=()):
        extra = ["-e", "requireWide", "true"] if wide else []
        return run(label, "shell", "am", "instrument", "-w", "-r", "-e", "class", classes, *extra, *extra_args, RUNNER, instrument=True, expected_tests=expected_tests)

    def setting(namespace, name, value):
        previous = run("original-" + name, "shell", "settings", "get", namespace, name).strip()
        command = ("shell", "settings", "delete", namespace, name) if previous == "null" else ("shell", "settings", "put", namespace, name, previous)
        if name == "airplane_mode_on":
            restore.append(("restore-airplane-broadcast", ("shell", "am", "broadcast", "-a", "android.intent.action.AIRPLANE_MODE", "--ez", "state", "true" if previous == "1" else "false")))
        restore.append(("restore-" + name, command))
        run("set-" + name, "shell", "settings", "put", namespace, name, value)

    try:
        preparation = prepare_rooted_emulator(adb, args.serial, args.output)
        records.append(preparation)
        print(preparation["name"], "PASS" if preparation["passed"] else "FAIL", flush=True)
        if not preparation["passed"]:
            raise RuntimeError(preparation["error"])
        device["sdk"] = run("device-sdk", "shell", "getprop", "ro.build.version.sdk").strip()
        device["release"] = run("device-release", "shell", "getprop", "ro.build.version.release").strip()
        device["screen"] = run("device-screen", "shell", "wm", "size").strip()
        device["density"] = run("device-density", "shell", "wm", "density").strip()
        restore.append(("restore-screen", ("shell", "wm", "size", override_value(device["screen"], "size"))))
        restore.append(("restore-density", ("shell", "wm", "density", override_value(device["density"], "density"))))
        run("install-app", "install", "-r", "-t", args.apk.resolve())
        run("install-tests", "install", "-r", "-t", args.test_apk.resolve())
        setting("global", "airplane_mode_on", "1")
        run("airplane-broadcast", "shell", "am", "broadcast", "-a", "android.intent.action.AIRPLANE_MODE", "--ez", "state", "true")
        links = run("original-network-links", "shell", "ip", "-o", "link", "show")
        for line in links.splitlines():
            match = re.search(r"^\d+:\s+([\w.:-]+)(?:@\S+)?:\s+<([^>]*)>", line)
            if match and match[1] != "lo":
                restore.append(("restore-link-" + match[1], ("shell", "ip", "link", "set", match[1], "up" if "UP" in match[2].split(",") else "down")))
        run("disable-network-links", "shell", 'for link in /sys/class/net/*; do iface=${link##*/}; if [ "$iface" != lo ]; then ip link set "$iface" down; fi; done')
        routes = run("verify-no-default-route", "shell", "ip", "route", "show", "default")
        assert not routes.strip(), "Offline checks require no default network route"
        setting("secure", "show_ime_with_hard_keyboard", "1")
        for scale in ("window_animation_scale", "transition_animation_scale", "animator_duration_scale"):
            setting("global", scale, "0")
        setting("system", "accelerometer_rotation", "0")
        setting("system", "user_rotation", "0")
        setting("system", "font_scale", "1.0")
        run("clear-old-screenshots", "shell", "rm", "-rf", f"/sdcard/Android/data/{PACKAGE}/files/screenshots")
        if args.adaptation_profile:
            size, density, font = ADAPTATION_PROFILES[args.adaptation_profile]
            run("profile-size", "shell", "wm", "size", size)
            run("profile-density", "shell", "wm", "density", density)
            run("profile-font", "shell", "settings", "put", "system", "font_scale", font)
            device["profile"] = {"name": args.adaptation_profile, "screen": size, "density": density, "font_scale": font}
        elif args.large_font_only:
            run("large-font", "shell", "settings", "put", "system", "font_scale", "2.0")
        window = {"name": "window-preflight", "passed": False}
        records.append(window)
        prepare_emulator_window(run, device["sdk"], window)
        # Model tests replace Dispatchers.Main. The warm-up Activity and its
        # production ViewModels must not survive into the instrumentation run.
        run("window-stop-before-tests", "shell", "am", "force-stop", PACKAGE)
        if args.adaptation_profile:
            methods = ["keyboardAndRotationKeepInputReachable", "tableAndSharedQuestionNavigationSurviveRotation"]
            if args.adaptation_profile in {"boundary", "physical-tablet", "physical-tablet-large-font"}:
                methods.append("widthAndKeyboardTransitionsKeepBothPanePositions")
            classes = ",".join("org.ielts.evo.android.ReadingAdaptationTest#" + method for method in methods)
            classes += ",org.ielts.evo.android.AnnotationUiTest#annotationEditorWorksInBothOrientations"
            # One JUnit invocation executes both families even if an earlier test fails.
            instrument("reading-and-annotation-adaptation", classes, expected_tests=len(methods) + 1,
                       extra_args=("-e", "adaptationProfile", args.adaptation_profile, "-e", "expectedFontScale", font))
        elif args.large_font_only:
            instrument("large-font-flow", "org.ielts.evo.android.PracticeUiTest#largeFontKeepsPracticeActionsReachable")
            instrument("annotation-large-font", "org.ielts.evo.android.AnnotationUiTest#largeFontKeepsAnnotationActionsAboveKeyboard")
        elif args.tablet_only:
            instrument("tablet-flow", "org.ielts.evo.android.PracticeUiTest#wideWindowShowsPassageAndQuestionsTogether", wide=True)
            instrument("annotation-tablet", "org.ielts.evo.android.AnnotationUiTest#wideWindowSupportsNativeAnnotations", wide=True)
        else:
            classes = ["org.ielts.evo.android.RoomReadingRepositoryTest", "org.ielts.evo.android.EvoViewModelPersistenceTest", "org.ielts.evo.android.EvoViewModelClockTest"]
            classes += ["org.ielts.evo.android.PracticeUiTest#" + method for method in (
                "readingCanBeResumedReviewedAndFoundInHistory", "darkThemeKeepsLibraryReadable",
                "allApprovedPassagesCanBeAnsweredAndSubmittedWithNativeControls", "textEntryStaysVisibleAboveTheKeyboard",
                "libraryTotalsRemainStableWhenFilteringAndSearching", "expandedControlsRespectReuseHeadingsAndThreeChoiceLimit",
                "tableRowsKeepColumnLabelsEmptyCellsAndAnswerGaps",
            )]
            classes += ["org.ielts.evo.android.AnnotationRepositoryTest", "org.ielts.evo.android.AnnotationViewModelTest"]
            classes += ["org.ielts.evo.android.AnnotationUiTest#" + method for method in (
                "nativeSelectionEditingRecreationAndHistoryShareOneAnnotation",
                "archivedVersionCanBeRevisitedWithoutReplacingTheDraft",
                "darkAppearanceKeepsHighlightsAndEditorReadable",
            )]
            classes += ["org.ielts.evo.android.HistoryRepositoryTest", "org.ielts.evo.android.HistoryViewModelTest", "org.ielts.evo.android.HistoryUiTest"]
            classes += ["org.ielts.evo.android.BackupRepositoryTest", "org.ielts.evo.android.BackupViewModelTest", "org.ielts.evo.android.BackupUiTest"]
            classes += ["org.ielts.evo.android.RestoreRepositoryTest", "org.ielts.evo.android.RestoreViewModelTest", "org.ielts.evo.android.RestoreUiTest"]
            classes += ["org.ielts.evo.android.MigrationCompatibilityTest", "org.ielts.evo.android.ReadingSetRepositoryTest",
                        "org.ielts.evo.android.ReadingSetViewModelTest", "org.ielts.evo.android.ReadingSetUiTest#wholeSetResumesAcrossPassagesAndSubmitsOneReviewableHistory"]
            classes += ["org.ielts.evo.android.MistakeRepositoryTest", "org.ielts.evo.android.MistakeMigrationTest",
                        "org.ielts.evo.android.MistakeViewModelTest", "org.ielts.evo.android.MistakeUiTest#independentMistakeResumesMovesBetweenGroupsAndDeletesSeparately"]
            instrument("repository-and-ui", ",".join(classes), expected_tests=93)
            vocabulary_classes = ["DictionaryRepositoryTest", "VocabularyRepositoryTest", "VocabularyViewModelTest",
                                  "VocabularyUiTest#collectionEditingSearchAndConfirmedDeletionPersistAcrossRecreation",
                                  "VocabularyUiTest#nativeLookupWorksInSingleSetHistoryMistakesAndArchivedPassagesWithoutChangingAnswers",
                                  "VocabularyBackupTest"]
            instrument("vocabulary-repository-and-ui", ",".join("org.ielts.evo.android." + name for name in vocabulary_classes), expected_tests=12)
            from upgrade_support import Adb, write_json
            def snapshot(label):
                capture = Adb(args.serial, args.output / label / "logs", adb)
                capture.stop()
                capture.snapshot(args.output / label / "database")
                write_json(args.output / label / "capture.json", {"commands": capture.commands})
                records.append({"name": label, "passed": True})
            snapshot("vocabulary-roundtrip")
            archive = subprocess.run([adb, "-s", args.serial, "exec-out", "run-as", PACKAGE,
                                      "cat", "files/vocabulary-roundtrip.zip"], capture_output=True, check=True, timeout=30)
            (args.output / "vocabulary-roundtrip.zip").write_bytes(archive.stdout)
            instrument("vocabulary-persist-seed", "org.ielts.evo.android.VocabularyProcessTest#seed")
            snapshot("vocabulary-before-restart")
            instrument("vocabulary-persist-verify", "org.ielts.evo.android.VocabularyProcessTest#verify")
            snapshot("vocabulary-after-restart")
            instrument("persist-seed", "org.ielts.evo.android.ProcessPersistenceTest#seed")
            run("force-stop", "shell", "am", "force-stop", PACKAGE)
            run("upgrade-install", "install", "-r", "-t", args.apk.resolve())
            instrument("persist-verify", "org.ielts.evo.android.ProcessPersistenceTest#verify")
            instrument("set-persist-seed", "org.ielts.evo.android.ReadingSetProcessTest#seed")
            run("set-stop-before-resume", "shell", "am", "force-stop", PACKAGE)
            instrument("set-persist-verify", "org.ielts.evo.android.ReadingSetProcessTest#verify")
            instrument("mistake-persist-seed", "org.ielts.evo.android.MistakeProcessTest#seed")
            run("mistake-stop-before-resume", "shell", "am", "force-stop", PACKAGE)
            instrument("mistake-persist-verify", "org.ielts.evo.android.MistakeProcessTest#verify")
            instrument("history-persist-seed", "org.ielts.evo.android.HistoryProcessPersistenceTest#seed")
            run("history-stop-before-delete", "shell", "am", "force-stop", PACKAGE)
            instrument("history-persist-delete", "org.ielts.evo.android.HistoryProcessPersistenceTest#delete")
            run("history-stop-after-delete", "shell", "am", "force-stop", PACKAGE)
            instrument("history-persist-verify", "org.ielts.evo.android.HistoryProcessPersistenceTest#verify")
            for stage in ("reading", "transaction", "committed"):
                extra = ("-e", "restoreStage", stage)
                instrument(f"restore-{stage}-seed", "org.ielts.evo.android.RestoreProcessTest#seed", extra_args=extra)
                run(f"restore-{stage}-stop-before-stage", "shell", "am", "force-stop", PACKAGE)
                snapshot(f"vocabulary-restore-{stage}-before")
                records.append(interrupt_restore(adb, args.serial, args.output, stage, run))
                instrument(f"restore-{stage}-restart", "org.ielts.evo.android.RestoreProcessTest#verifyRestart", extra_args=extra)
                snapshot(f"vocabulary-restore-{stage}-after")
        if args.adaptation_profile or args.large_font_only or args.tablet_only:
            instrument("history-management-layout", "org.ielts.evo.android.HistoryUiTest#historyControlsRemainUsable")
            instrument("backup-controls-layout", "org.ielts.evo.android.BackupUiTest#backupControlsRemainUsable")
            instrument("restore-controls-layout", "org.ielts.evo.android.RestoreUiTest#restoreControlsRemainUsable")
        instrument("set-layout", "org.ielts.evo.android.ReadingSetUiTest#setControlsRemainReachableWithKeyboardRotationDarkAndConfiguredFont",
                   extra_args=("-e", "expectedFontScale", (font if args.adaptation_profile else "2.0" if args.large_font_only else "1.0")))
        instrument("mistake-layout", "org.ielts.evo.android.MistakeUiTest#reviewControlsStayReachableWithRotationKeyboardDarkAndConfiguredFont",
                   extra_args=("-e", "expectedFontScale", (font if args.adaptation_profile else "2.0" if args.large_font_only else "1.0")))
        instrument("vocabulary-layout", "org.ielts.evo.android.VocabularyUiTest#vocabularyControlsRemainReachableWithKeyboardRotationDarkAndConfiguredFont",
                   extra_args=("-e", "expectedFontScale", (font if args.adaptation_profile else "2.0" if args.large_font_only else "1.0")))
        instrument("statistics-layout", "org.ielts.evo.android.StatisticsUiTest", expected_tests=3)
        run("screenshots", "pull", f"/sdcard/Android/data/{PACKAGE}/files/screenshots", args.output)
        captured = True
    except Exception:
        failed = True
        raise
    finally:
        for label, command in [("failure-screenshots", ("pull", f"/sdcard/Android/data/{PACKAGE}/files/screenshots", str(args.output)))] if not captured else []:
            try:
                run(label, *command)
            except Exception:
                failed = True
        try:
            run("logcat", "logcat", "-d", "-t", "2500")
        except Exception:
            failed = True
        for label, command in reversed(restore):
            try:
                run(label, *command)
            except Exception:
                failed = True
        report = {"device_kind": "emulator", "serial": args.serial, "device": device, "checks": records,
                  "passed": not failed and captured and all(record["passed"] for record in records),
                  "apk_sha256": sha256(args.apk), "test_apk_sha256": sha256(args.test_apk)}
        if args.build_info:
            report["build"] = json.loads(args.build_info.read_text(encoding="utf-8"))
            if report["build"]["apk_sha256"] != report["apk_sha256"] or report["build"]["test_apk_sha256"] != report["test_apk_sha256"]:
                report["passed"] = False
                failed = True
                report["error"] = "APKs do not match build metadata"
        (args.output / "device-report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if failed:
        raise SystemExit("Device checks or cleanup failed; see device-report.json")


if __name__ == "__main__":
    main()
