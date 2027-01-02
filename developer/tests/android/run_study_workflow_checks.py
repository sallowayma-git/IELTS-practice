#!/usr/bin/env python3
"""Run the P4-07 UI journey on an explicitly selected disposable emulator."""
import argparse
import json
from pathlib import Path

from build_info import PACKAGE
from run_dictation_checks import install_engine, instrument
from upgrade_support import Adb, validate_target, write_json

PROFILES = {
    "phone": ("1080x2400", "420", "1.0", "light"),
    "phone-large-dark": ("1080x2400", "480", "2.0", "dark"),
    "tablet": ("1200x2000", "280", "1.0", "light"),
    "tablet-large-dark": ("1200x2000", "280", "2.0", "dark"),
}
MATRIX = (("26", "phone"), ("26", "phone-large-dark"), ("37", "phone"),
          ("37", "phone-large-dark"), ("37", "tablet"), ("37", "tablet-large-dark"))
STAGES = ("prepareReading", "resumeReviewCaptureAndStartDictation", "resumeDictationAndRestore", "verifyRestoredRestart")
ACCESSIBILITY = ("keyboardReachesNavigationAndLookupExposesNamedPaneAndMissingResult", "voiceChoicesStayReachableSelectedAndNamedAcrossRotation")
SNAPSHOTS = ("reading", "dictation", "complete", "restored")


def execute(args):
    args.output.mkdir(parents=True, exist_ok=False)
    adb = Adb(args.serial, args.output / "logs", args.adb)
    report = dict(passed=False, device_kind="emulator", profile=args.profile, commands=adb.commands,
                  tests=[], process_restarts=[], talkback_observed=False)
    try:
        # This guard precedes install, root, data reset and device-setting changes.
        report["device"] = adb.identify("emulator")
        if (report["device"]["sdk"], args.profile) not in MATRIX:
            raise ValueError("Unsupported P4-07 API/profile combination")
        metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
        validate_target(args.apk, metadata, 12, args.test_apk); report["build"] = metadata
        adb.run("root", "root"); adb.run("root-ready", "wait-for-device")
        if adb.run("verify-root", "shell", "id", "-u") != "0":
            raise ValueError("Use a disposable rooted emulator")
        report["engine"] = install_engine(adb, args.engine_apk)
        adb.run("install-app", "install", "-r", "-t", args.apk.resolve(), timeout=120)
        adb.run("install-tests", "install", "-r", "-t", args.test_apk.resolve(), timeout=120)
        report["installed"] = adb.installed(metadata["apk_sha256"])
        adb.run("reset-disposable-app", "shell", "pm", "clear", PACKAGE)
        size, density, font, theme = PROFILES[args.profile]
        report["configuration"] = dict(size=size, density=density, font=font, theme=theme)
        adb.run("screen-size", "shell", "wm", "size", size)
        adb.run("screen-density", "shell", "wm", "density", density)
        adb.run("font", "shell", "settings", "put", "system", "font_scale", font)
        adb.run("configured-size", "shell", "wm", "size")
        adb.run("configured-density", "shell", "wm", "density")
        adb.run("configured-font", "shell", "settings", "get", "system", "font_scale")
        adb.run("soft-keyboard", "shell", "settings", "put", "secure", "show_ime_with_hard_keyboard", "1")
        adb.run("airplane", "shell", "settings", "put", "global", "airplane_mode_on", "1")
        adb.run("airplane-broadcast", "shell", "am", "broadcast", "-a", "android.intent.action.AIRPLANE_MODE", "--ez", "state", "true")
        adb.run("disable-network-links", "shell", 'for link in /sys/class/net/*; do iface=${link##*/}; if [ "$iface" != lo ]; then ip link set "$iface" down; fi; done')
        if adb.run("no-default-route-before", "shell", "ip", "route", "show", "default"):
            raise ValueError("Study journey requires an offline emulator")
        report["window_preflight"] = adb.prepare_window(report["device"]["sdk"])
        arguments = dict(studyFont=font, studyTheme=theme)
        for stage in STAGES:
            report["tests"].append(instrument(adb, stage, "StudyWorkflowTest#" + stage, **arguments))
            adb.stop()
            report["process_restarts"].append(stage)
            adb.snapshot(args.output / stage)
        for name in SNAPSHOTS:
            (args.output / (name + ".json")).write_bytes(adb.run("expected-" + name, "exec-out", "run-as", PACKAGE, "cat", "files/study-" + name + ".json", binary=True))
        (args.output / "export.zip").write_bytes(adb.run("actual-export", "exec-out", "run-as", PACKAGE, "cat", "files/study-export.zip", binary=True))
        for case in ACCESSIBILITY:
            report["tests"].append(instrument(adb, case, "StudyAccessibilityTest#" + case, **arguments))
            adb.stop()
        if adb.run("no-default-route-after", "shell", "ip", "route", "show", "default"):
            raise ValueError("A network route appeared during the journey")
        report["passed"] = True
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
        try: adb.screenshot("failure")
        except Exception: pass
        raise
    finally:
        if report.get("device"):
            try: adb.run("screenshots", "pull", f"/sdcard/Android/data/{PACKAGE}/files/screenshots", args.output / "screenshots")
            except Exception as error: report["passed"] = False; report["screenshot_error"] = str(error)
        try: adb.run("logcat", "logcat", "-d", "-t", "3000")
        except Exception as error: report["passed"] = False; report["diagnostic_error"] = str(error)
        write_json(args.output / "study-workflow-report.json", report)
    if not report["passed"]: raise ValueError("Study workflow diagnostics failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    parser.add_argument("--profile", choices=PROFILES, required=True)
    for name in ("apk", "test-apk", "build-info", "engine-apk", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--adb")
    execute(parser.parse_args())


if __name__ == "__main__": main()
