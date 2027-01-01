#!/usr/bin/env python3
"""Upgrade one explicitly selected, disposable emulator from an original APK."""
import argparse
import json
from pathlib import Path

from backup_compatibility import read_export, verify_export
from learning_data_contract import EXPORT_BASELINES
from upgrade_support import (Adb, baselines, compare_snapshots as compare_database_snapshots, snapshot_summary, validate_baseline,
                             validate_target, write_json)


def compare_snapshots(before, after):
    return compare_database_snapshots(before, after, target_version=7)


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
        report["window_preflight"] = adb.prepare_window(report["device"]["sdk"])
        original_source = None
        if args.baseline in EXPORT_BASELINES:
            adb.instrument("export-in-original-app", "org.ielts.evo.android.BackupUiTest#systemPickerCancelRecreationAndSavePreserveAllData", args.baseline)
            adb.stop()
            original_source = adb.snapshot(args.output / "original-export-source")
            original_archive = args.output / "original-export.zip"
            read_export(adb, original_archive)
            report["original_export"] = verify_export(original_archive, original_source, spec)
            # The original export test leaves its own synthetic fixture in the
            # app. Reset only that disposable app before the independent upgrade
            # seed; the separate DocumentsProvider package retains the exported ZIP.
            adb.run("reset-original-export-fixture", "shell", "pm", "clear", "org.ielts.evo.android.debug")
        seed = {"p4-beta1": "ReadingSetProcessTest", "p4-beta2": "MistakeProcessTest", "p4-beta3": "VocabularyProcessTest", "p4-beta4": "DictationProcessTest", "p4-beta5": "StatisticsProcessTest"}.get(args.baseline, "ProcessPersistenceTest")
        adb.instrument("seed-in-original-app", f"org.ielts.evo.android.{seed}#seed", args.baseline)
        adb.stop()
        before = adb.snapshot(args.output / "before")
        if before["room_version"] != spec["room_version"]:
            raise ValueError("Seed did not use the baseline Room schema")
        counts = {table: len(value["rows"]) for table, value in before["tables"].items()}
        if counts.get("drafts") != 1 or counts.get("attempts") != 1:
            raise ValueError("Baseline must contain the original seeded draft and attempt")
        if spec["room_version"] == 2 and (counts.get("annotations") != 2 or counts.get("annotation_versions") != 2):
            raise ValueError("Schema-2 baseline must contain both seeded versioned annotations")
        if spec["room_version"] == 3 and (counts.get("set_drafts") != 1 or counts.get("set_attempts") != 1):
            raise ValueError("Schema-3 baseline must contain both original set categories")
        if spec["room_version"] == 7 and (len(counts) != 14 or not all(counts.values())):
            raise ValueError("Original beta.5 must populate all fourteen learning categories")
        report["before"] = snapshot_summary(before)
        adb.run("upgrade-app", "install", "-r", "-t", args.apk.resolve(), timeout=120)
        adb.run("upgrade-tests", "install", "-r", "-t", args.test_apk.resolve(), timeout=120)
        report["installed_target"] = adb.installed(metadata["apk_sha256"])
        method = "org.ielts.evo.android.UpgradeVerificationTest#" + {"p4-beta1": "wholeSetRecordsRemainReadable", "p4-beta2": "mistakeRecordsRemainReadable", "p4-beta3": "vocabularyRecordsRemainReadable", "p4-beta4": "dictationRecordsRemainReadable", "p4-beta5": "statisticsRecordsRemainReadable"}.get(args.baseline, "persistedRecordsRemainReadable")
        adb.instrument("verify-repositories", method, args.baseline)
        adb.stop()
        upgraded = adb.snapshot(args.output / "after")
        report["comparison"] = compare_snapshots(before, upgraded)
        adb.instrument("verify-restart", method, args.baseline)
        adb.stop()
        report["restart_comparison"] = compare_snapshots(before, adb.snapshot(args.output / "restart"))
        roundtrip = "org.ielts.evo.android.UpgradeBackupTest#"
        adb.instrument("export-upgraded-data", roundtrip + "exportUpgradedData", args.baseline)
        adb.stop()
        exported = adb.snapshot(args.output / "roundtrip-export-source")
        compare_snapshots(upgraded, exported)
        archive = args.output / "upgraded-export.zip"
        archive.write_bytes(adb.run("read-upgraded-export", "exec-out", "run-as", "org.ielts.evo.android.debug",
                                    "cat", "files/upgrade-roundtrip.zip", binary=True))
        report["roundtrip_export"] = verify_export(archive, exported, metadata)
        adb.instrument("replace-upgraded-data", roundtrip + "replaceWithEmpty", args.baseline)
        adb.stop()
        empty = adb.snapshot(args.output / "roundtrip-empty")
        if any(table["rows"] for table in empty["tables"].values()) or empty["preferences_sha256"] != upgraded["preferences_sha256"]:
            raise ValueError("Roundtrip must first replace all learning data and preserve preferences")
        report["roundtrip_empty"] = snapshot_summary(empty)
        adb.instrument("restore-upgraded-export", roundtrip + "restoreExport", args.baseline)
        adb.stop()
        report["roundtrip_comparison"] = compare_snapshots(upgraded, adb.snapshot(args.output / "roundtrip-restored"))
        adb.instrument("restart-upgraded-restore", method, args.baseline)
        adb.stop()
        report["roundtrip_restart"] = compare_snapshots(upgraded, adb.snapshot(args.output / "roundtrip-restart"))
        ui_method = "MistakeUpgradeUiTest#reopenOriginalSetHistoryAndBackfilledMistakes" if args.baseline in {"p4-beta1", "p4-beta2"} else "UpgradeUiTest#reopenPreservedDraftHistoryAndAnnotations"
        if args.baseline == "p4-beta3":
            ui_method = "VocabularyUpgradeUiTest#reopenOriginalVocabularySnapshots"
        if args.baseline == "p4-beta4":
            ui_method = "StatisticsUpgradeUiTest#reopenOriginalDictationStatistics"
        if args.baseline == "p4-beta5":
            ui_method = "StatisticsUpgradeUiTest#reopenOriginalFourteenCategoryStatistics"
        adb.instrument("reopen-in-ui", "org.ielts.evo.android." + ui_method, args.baseline)
        adb.run("screenshots", "pull", "/sdcard/Android/data/org.ielts.evo.android.debug/files/screenshots", args.output, timeout=60)
        adb.stop()
        final = adb.snapshot(args.output / "after-ui")
        # UI navigation can persist timer/position changes. History, annotations
        # and stored content must remain immutable even after the UI journey.
        for table in ("attempts", "annotation_versions", "annotations", "set_drafts", "set_attempts", "mistake_sources", "mistakes", "review_drafts", "review_attempts", "vocabulary_entries", "dictation_drafts", "dictation_attempts"):
            if final["tables"][table] != upgraded["tables"][table]:
                raise ValueError("UI reopening changed immutable upgrade evidence: " + table)
        if args.baseline == "p4-beta5" and final["tables"] != upgraded["tables"]:
            raise ValueError("Statistics reopening must preserve all fourteen original categories")
        report["after_ui"] = snapshot_summary(final)
        if args.baseline in EXPORT_BASELINES:
            adb.instrument("restore-original-export", "org.ielts.evo.android.OriginalBackupRestoreTest#previewAndRestoreOriginalExport", args.baseline)
            adb.stop()
            restored = adb.snapshot(args.output / "restored-original-backup")
            expected = dict(original_source, preferences_sha256=final["preferences_sha256"])
            report["original_backup_comparison"] = compare_snapshots(expected, restored)
            report["original_backup_payload"] = verify_export(original_archive, restored, spec)
            adb.instrument("restart-original-restore", "org.ielts.evo.android.OriginalBackupRestoreTest#verifyRestoredAfterRestart", args.baseline)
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
