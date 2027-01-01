#!/usr/bin/env python3
"""Additional P4-06 integration paths; never substitutes for retained executions."""
import argparse
import json
from pathlib import Path

from build_info import PACKAGE
from run_dictation_checks import instrument, interrupt, RESTORE_STAGES
from upgrade_support import Adb, validate_target, write_json

SCENARIOS = ("restore", "cancel", "stale", "provider", "rollback", "late-writes",
             "empty", "future", "pair", "corrupt", "reference", "tampered")


def recovery_files(adb, output, label):
    output.mkdir(parents=True, exist_ok=False)
    # shell v2 supplies the existence command's actual exit status. exec-out
    # passes arguments directly and must not receive shell-layer quote literals.
    adb.run(label + "-journal-exists", "shell", "run-as", PACKAGE, "sh", "-c",
            "'test -f files/restore-operation.json'", missing=True)
    journal = adb.run(label + "-journal", "exec-out", "run-as", PACKAGE, "cat",
                      "files/restore-operation.json", binary=True) if adb.commands[-1]["returncode"] == 0 else b""
    if journal:
        record = json.loads(journal)
        if record.get("fingerprintVersion") != 6 or not record.get("before"):
            raise ValueError("Invalid captured recovery journal")
    (output / "journal.json").write_bytes(journal)
    staging = adb.run(label + "-staging", "shell", "run-as", PACKAGE, "sh", "-c",
                      "'find cache/learning-restore-staging -type f'", missing=True)
    (output / "staging.txt").write_text(staging, encoding="utf-8")
    for i, name in enumerate(staging.splitlines()):
        if not name.startswith("cache/learning-restore-staging/") or ".." in name:
            raise ValueError("Unexpected staging path")
        (output / f"staged-{i}.bin").write_bytes(adb.run(label + f"-staged-{i}", "exec-out", "run-as", PACKAGE, "cat", name, binary=True))


def execute(args):
    if not args.serial.startswith("emulator-"):
        raise ValueError("Explicitly select a disposable emulator")
    args.output.mkdir(parents=True, exist_ok=False)
    adb = Adb(args.serial, args.output / "logs", args.adb)
    report = dict(passed=False, device_kind="emulator", commands=adb.commands, tests=[], interruptions=[])
    try:
        report["device"] = adb.identify("emulator")
        if report["device"]["sdk"] not in ("26", "37"):
            raise ValueError("Learning-data integration requires API 26 or API 37")
        adb.run("root", "root"); adb.run("root-ready", "wait-for-device")
        if adb.run("verify-root", "shell", "id", "-u") != "0":
            raise ValueError("A disposable rooted AOSP emulator is required")
        metadata = json.loads(args.build_info.read_text(encoding="utf-8")); report["build"] = metadata
        validate_target(args.apk, metadata, 12, args.test_apk)
        adb.run("install-app", "install", "-r", "-t", args.apk.resolve(), timeout=120)
        adb.run("install-tests", "install", "-r", "-t", args.test_apk.resolve(), timeout=120)
        adb.run("reset-test-app", "shell", "pm", "clear", PACKAGE)
        report["installed"] = adb.installed(metadata["apk_sha256"])
        adb.run("airplane", "shell", "settings", "put", "global", "airplane_mode_on", "1")
        adb.run("airplane-broadcast", "shell", "am", "broadcast", "-a", "android.intent.action.AIRPLANE_MODE", "--ez", "state", "true")
        adb.run("disable-network-links", "shell", 'for link in /sys/class/net/*; do iface=${link##*/}; if [ "$iface" != lo ]; then ip link set "$iface" down; fi; done')
        if adb.run("verify-no-default-route", "shell", "ip", "route", "show", "default"):
            raise ValueError("Integration must be offline")
        report["offline"] = True
        report["window_preflight"] = adb.prepare_window(report["device"]["sdk"])
        for scenario in SCENARIOS:
            directory = args.output / scenario
            arguments = dict(learningScenario=scenario)
            for action, method in (("before", "seed"), ("after", "exercise"), ("restart", "verifyRestart")):
                report["tests"].append(instrument(adb, scenario + "-" + action, "LearningDataCompatibilityTest#" + method, **arguments))
                adb.stop(); adb.snapshot(directory / action)
                if action == "after":
                    adb.run("evidence-" + scenario, "pull", f"/data/data/{PACKAGE}/files/learning-data-evidence", directory / "evidence")
                    recovery_files(adb, directory / "cleanup", scenario)
        for stage in RESTORE_STAGES:
            directory = args.output / ("interrupted-" + stage)
            arguments = dict(restoreStage=stage, learningDataRestore="true")
            report["tests"].append(instrument(adb, stage + "-seed", "RestoreProcessTest#seed", **arguments))
            adb.stop(); adb.snapshot(directory / "before")
            report["interruptions"].append(interrupt(adb, args.output, "restore", stage, arguments))
            adb.snapshot(directory / "checkpoint")
            recovery_files(adb, directory / "checkpoint-recovery", stage + "-checkpoint")
            report["tests"].append(instrument(adb, stage + "-restart", "RestoreProcessTest#verifyRestart", **arguments))
            adb.stop(); adb.snapshot(directory / "restart")
            recovery_files(adb, directory / "cleanup", stage + "-cleanup")
            (directory / "recovery-message.txt").write_bytes(adb.run(stage + "-recovery-message", "exec-out", "run-as", PACKAGE,
                                                                  "cat", "files/learning-recovery-message.txt", binary=True))
        if adb.run("verify-still-offline", "shell", "ip", "route", "show", "default"):
            raise ValueError("A network route appeared during verification")
        report["passed"] = True
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
        try: adb.screenshot("failure")
        except Exception: pass
        raise
    finally:
        try: adb.run("logcat", "logcat", "-d", "-t", "3000")
        except Exception as error: report["passed"] = False; report["diagnostic_error"] = str(error)
        write_json(args.output / "learning-data-report.json", report)
    if not report["passed"]: raise ValueError("Learning-data diagnostics failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    for name in ("apk", "test-apk", "build-info", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--adb")
    execute(parser.parse_args())


if __name__ == "__main__": main()
