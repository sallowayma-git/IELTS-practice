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

PACKAGE = "org.ielts.evo.android.debug"
RUNNER = PACKAGE + ".test/androidx.test.runner.AndroidJUnitRunner"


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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    parser.add_argument("--apk", type=Path, required=True)
    parser.add_argument("--test-apk", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--tablet-only", action="store_true")
    parser.add_argument("--large-font-only", action="store_true")
    args = parser.parse_args()
    if not args.serial.startswith("emulator-"):
        raise SystemExit("Acceptance tests require an explicitly selected emulator")
    args.output.mkdir(parents=True, exist_ok=True)
    adb = str(Path(os.environ["ANDROID_HOME"]) / "platform-tools" / ("adb.exe" if os.name == "nt" else "adb")) if os.environ.get("ANDROID_HOME") else "adb"
    records = []
    device = {}
    captured = False

    def run(label, *command, instrument=False, expected_tests=None):
        started = time.monotonic()
        result = subprocess.run([adb, "-s", args.serial, *map(str, command)], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=1200)
        text = result.stdout + result.stderr
        (args.output / f"{label}.txt").write_text(text, encoding="utf-8")
        ok = result.returncode == 0
        if instrument:
            ok = ok and bool(re.search(r"OK \(\d+ tests?\)", text)) and "FAILURES!!!" not in text and "INSTRUMENTATION_FAILED" not in text
        if instrument and expected_tests is not None:
            match = re.search(r"OK \((\d+) tests?\)", text)
            ok = ok and bool(match) and int(match[1]) == expected_tests
        records.append({"name": label, "passed": ok, "seconds": round(time.monotonic() - started, 2)})
        print(label, "PASS" if ok else "FAIL", flush=True)
        if not ok:
            raise RuntimeError(text[-8000:])
        return text

    def instrument(label, classes, expected_tests=1, wide=False):
        extra = ["-e", "requireWide", "true"] if wide else []
        return run(label, "shell", "am", "instrument", "-w", "-r", "-e", "class", classes, *extra, RUNNER, instrument=True, expected_tests=expected_tests)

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
        run("install-app", "install", "-r", "-t", args.apk.resolve())
        run("install-tests", "install", "-r", "-t", args.test_apk.resolve())
        run("airplane-mode", "shell", "settings", "put", "global", "airplane_mode_on", "1")
        run("airplane-broadcast", "shell", "am", "broadcast", "-a", "android.intent.action.AIRPLANE_MODE", "--ez", "state", "true")
        run("disable-network-links", "shell", 'for link in /sys/class/net/*; do iface=${link##*/}; if [ "$iface" != lo ]; then ip link set "$iface" down; fi; done')
        routes = run("verify-no-default-route", "shell", "ip", "route", "show", "default")
        assert not routes.strip(), "Offline checks require no default network route"
        run("enable-soft-keyboard", "shell", "settings", "put", "secure", "show_ime_with_hard_keyboard", "1")
        for scale in ("window_animation_scale", "transition_animation_scale", "animator_duration_scale"):
            run("disable-" + scale, "shell", "settings", "put", "global", scale, "0")
        run("default-font", "shell", "settings", "put", "system", "font_scale", "1.0")
        if args.large_font_only:
            run("large-font", "shell", "settings", "put", "system", "font_scale", "2.0")
            instrument("large-font-flow", "org.ielts.evo.android.PracticeUiTest#largeFontKeepsPracticeActionsReachable")
            instrument("annotation-large-font", "org.ielts.evo.android.AnnotationUiTest#largeFontKeepsAnnotationActionsAboveKeyboard")
            run("reset-font", "shell", "settings", "put", "system", "font_scale", "1.0")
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
            instrument("repository-and-ui", ",".join(classes), expected_tests=26)
            instrument("persist-seed", "org.ielts.evo.android.ProcessPersistenceTest#seed")
            run("force-stop", "shell", "am", "force-stop", PACKAGE)
            run("upgrade-install", "install", "-r", "-t", args.apk.resolve())
            instrument("persist-verify", "org.ielts.evo.android.ProcessPersistenceTest#verify")
        run("screenshots", "pull", f"/sdcard/Android/data/{PACKAGE}/files/screenshots", args.output)
        captured = True
    finally:
        if not captured:
            subprocess.run([adb, "-s", args.serial, "pull", f"/sdcard/Android/data/{PACKAGE}/files/screenshots", str(args.output)], capture_output=True, timeout=30)
        diagnostics = subprocess.run([adb, "-s", args.serial, "logcat", "-d", "-t", "2500"], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=30)
        (args.output / "logcat.txt").write_text(diagnostics.stdout + diagnostics.stderr, encoding="utf-8")
        (args.output / "device-report.json").write_text(json.dumps({"serial": args.serial, "device": device, "checks": records}, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
