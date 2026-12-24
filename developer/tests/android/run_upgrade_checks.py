#!/usr/bin/env python3
"""Upgrade one explicitly selected, disposable emulator from an original APK."""
import argparse
import json
from pathlib import Path

from upgrade_support import (Adb, baselines, compare_snapshots, snapshot_summary, validate_baseline,
                             validate_target, write_json)


def execute(args):
    if not args.serial.startswith("emulator-"):
        raise ValueError("Upgrade tests require an explicitly selected disposable emulator")
    args.output.mkdir(parents=True, exist_ok=False)
    adb = Adb(args.serial, args.output / "logs", args.adb)
    report = {"device_kind": "emulator", "serial": args.serial, "baseline": args.baseline,
              "passed": False, "commands": adb.commands}
    try:
        report["device"] = adb.identify("emulator")
        spec = validate_baseline(args.baseline, args.baseline_apk, args.baseline_test_apk)
        report["baseline_build"] = spec
        metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
        validate_target(args.apk, metadata, spec["version_code"], args.test_apk)
        report["target_build"] = metadata
        # A fresh AVD is required. Never hide contamination by clearing a database.
        if adb.run("initial-package", "shell", "pm", "path", "org.ielts.evo.android.debug", missing=True):
            raise ValueError("Use a fresh emulator with no preview installed")
        adb.run("install-baseline", "install", "-t", args.baseline_apk.resolve(), timeout=120)
        adb.run("install-baseline-tests", "install", "-t", args.baseline_test_apk.resolve(), timeout=120)
        adb.installed(spec["apk_sha256"])
        if args.baseline == "p3-beta3":
            # Execute the distributed beta.3 APK and its distributed test APK.
            # Its real CreateDocument export remains in the provider across -r.
            adb.instrument("export-in-original-beta3", "org.ielts.evo.android.BackupUiTest#systemPickerCancelRecreationAndSavePreserveAllData", args.baseline)
            # The original export test leaves its own synthetic fixture in the
            # app. Reset only that disposable app before the independent upgrade
            # seed; the separate DocumentsProvider package retains the exported ZIP.
            adb.run("reset-original-export-fixture", "shell", "pm", "clear", "org.ielts.evo.android.debug")
        adb.instrument("seed-in-original-app", "org.ielts.evo.android.ProcessPersistenceTest#seed", args.baseline)
        adb.stop()
        before = adb.snapshot(args.output / "before")
        if before["room_version"] != spec["room_version"]:
            raise ValueError("Seed did not use the baseline Room schema")
        counts = {table: len(value["rows"]) for table, value in before["tables"].items()}
        if counts.get("drafts") != 1 or counts.get("attempts") != 1:
            raise ValueError("Baseline must contain the original seeded draft and attempt")
        if spec["room_version"] == 2 and (counts.get("annotations") != 2 or counts.get("annotation_versions") != 2):
            raise ValueError("Schema-2 baseline must contain both seeded versioned annotations")
        report["before"] = snapshot_summary(before)
        adb.run("upgrade-app", "install", "-r", "-t", args.apk.resolve(), timeout=120)
        adb.run("upgrade-tests", "install", "-r", "-t", args.test_apk.resolve(), timeout=120)
        report["installed_target"] = adb.installed(metadata["apk_sha256"])
        method = "org.ielts.evo.android.UpgradeVerificationTest#persistedRecordsRemainReadable"
        adb.instrument("verify-repositories", method, args.baseline)
        adb.stop()
        report["comparison"] = compare_snapshots(before, adb.snapshot(args.output / "after"))
        adb.instrument("verify-restart", method, args.baseline)
        adb.stop()
        report["restart_comparison"] = compare_snapshots(before, adb.snapshot(args.output / "restart"))
        adb.instrument("reopen-in-ui", "org.ielts.evo.android.UpgradeUiTest#reopenPreservedDraftHistoryAndAnnotations", args.baseline)
        adb.run("screenshots", "pull", "/sdcard/Android/data/org.ielts.evo.android.debug/files/screenshots", args.output, timeout=60)
        adb.stop()
        final = adb.snapshot(args.output / "after-ui")
        # UI navigation can persist timer/position changes. History, annotations
        # and stored content must remain immutable even after the UI journey.
        for table in ("attempts", "annotation_versions", "annotations"):
            if final["tables"][table] != report_snapshot_table(before, table, final):
                raise ValueError("UI reopening changed immutable upgrade evidence: " + table)
        report["after_ui"] = snapshot_summary(final)
        if args.baseline == "p3-beta3":
            adb.instrument("restore-original-beta3-export", "org.ielts.evo.android.OriginalBackupRestoreTest#previewAndRestoreOriginalExport", args.baseline)
            adb.stop()
            restored = adb.snapshot(args.output / "restored-original-backup")
            adb.instrument("restart-original-beta3-restore", "org.ielts.evo.android.OriginalBackupRestoreTest#verifyRestoredAfterRestart", args.baseline)
            adb.stop()
            report["original_backup_restart"] = compare_snapshots(restored, adb.snapshot(args.output / "restored-original-backup-restart"))
        report["passed"] = True
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
        try:
            adb.screenshot("failure")
        except Exception:
            pass
        raise
    finally:
        try:
            adb.run("logcat", "logcat", "-d", "-t", "1500")
        except Exception as error:
            report["passed"] = False
            report["diagnostic_error"] = str(error)
        write_json(args.output / "upgrade-report.json", report)
    if not report["passed"]:
        raise RuntimeError("Upgrade verification or diagnostics failed")


def report_snapshot_table(before, table, after):
    return before["tables"].get(table, {"columns": after["tables"][table]["columns"], "rows": []})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    parser.add_argument("--baseline", choices=baselines()["baselines"], required=True)
    for name in ("baseline-apk", "baseline-test-apk", "apk", "test-apk", "build-info", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--adb")
    execute(parser.parse_args())


if __name__ == "__main__":
    main()
