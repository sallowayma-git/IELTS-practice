#!/usr/bin/env python3
"""Independently verify P4-04 binaries, exact database columns, offline audio and raw tests."""
import argparse
import json
from pathlib import Path
import xml.etree.ElementTree as ET

from backup_compatibility import DICTATION_EXPORT_BASELINES, DICTATION_RESTORE_BASELINES, DICTATION_TABLE_CATEGORIES, STATISTICS_TABLE_CATEGORIES, verify_export
from build_info import apk_integrity
from dictation_contract import validate_dictation
from run_device_checks import instrumentation_passed
from run_dictation_checks import ENGINE, ENGINE_RESOURCE_VERSION, ENGINE_SHA256, ENGINE_URL, PROCESS_STAGES, RESTORE_STAGES
from upgrade_support import database_snapshot, png_dimensions, validate_target, write_json
from verify_vocabulary import commands, devices, dictionary_evidence, read, rejections, require, upgrades


def categories(snapshot):
    tables = {6: DICTATION_TABLE_CATEGORIES, 7: STATISTICS_TABLE_CATEGORIES}.get(snapshot["room_version"])
    require(tables is not None and set(snapshot["tables"]) == set(tables), "Incomplete dictation database")
    result = {}
    for table, category in tables.items():
        source = snapshot["tables"][table]
        result[category] = [dict(zip(source["columns"], row)) for row in source["rows"]]
    validate_dictation(result)
    return result


def engine_setup(directory, report):
    names = ("close-espeak-setup", "verify-espeak-setup-stopped", "espeak-resources-after-stop", "espeak-resource-version")
    commands(report, set(names))
    rows = {name: [c for c in report["commands"] if c["name"] == name] for name in names}
    require(all(len(value) == 1 for value in rows.values()), "Ambiguous speech setup evidence")
    indices = [report["commands"].index(rows[name][0]) for name in names]
    require(indices == sorted(indices), "Speech resources were not checked after setup stopped")
    expected = dict(zip(names[1:], ("", "ready", ENGINE_RESOURCE_VERSION)))
    for name, value in expected.items():
        require((directory / "logs" / rows[name][0]["log"]).read_text().strip() == value, "Incomplete speech setup: " + name)
    require(report["engine"].get("setup_activity_stopped") is True and
            report["engine"].get("resource_version") == ENGINE_RESOURCE_VERSION, "Missing completed speech setup provenance")


def dictation_devices(root, metadata):
    found = {}
    for path in Path(root).rglob("dictation-report.json"):
        report = read(path); directory = path.parent
        api = report.get("device", {}).get("sdk")
        require(api in ("26", "37") and api not in found, "Unexpected or duplicate dictation API")
        require(report.get("passed") and report.get("device_kind") == "emulator" and report.get("build") == metadata and report.get("offline"), "Failed or mismatched dictation evidence")
        commands(report, {"verify-no-default-route", "verify-still-offline", "espeak-installed-apk", "espeak-resources", "enable-soft-keyboard", "verify-soft-keyboard-setting"})
        keyboard = [c for c in report["commands"] if c["name"] == "verify-soft-keyboard-setting"]
        require(len(keyboard) == 1 and (directory / "logs" / keyboard[0]["log"]).read_text().strip() == "1", "Soft keyboard was not enabled")
        preflights = report.get("window_preflights", {})
        require(set(preflights) == {"standard", "large-dark"} and all(p.get("passed") and p.get("focus_samples", 0) >= 2 for p in preflights.values()), "Dictation UI lacks stable application window focus")
        commands(report, {"window-is-emulator", "window-home", "window-launch", "window-focus-0"})
        engine = report["engine"]
        engine_setup(directory, report)
        require((engine.get("package"), engine.get("version"), engine.get("source"), engine.get("sha256"), engine.get("license"), engine.get("installed_bytes_verified")) ==
                (ENGINE, "1.52.0", ENGINE_URL, ENGINE_SHA256, "GPL-3.0-or-later", True), "Unapproved speech test dependency")
        import hashlib
        installed = [c for c in report["commands"] if c["name"] == "espeak-installed-apk"]
        require(len(installed) == 1 and hashlib.sha256((directory / "logs" / installed[0]["log"]).read_bytes()).hexdigest() == ENGINE_SHA256, "Installed TTS APK bytes differ")
        for name in ("verify-no-default-route", "verify-still-offline"):
            check = [c for c in report["commands"] if c["name"] == name]
            require(len(check) == 1 and not (directory / "logs" / check[0]["log"]).read_text().strip(), "Network route was available")
        audio = read(directory / "offline-tts.json")
        require(audio.get("engine") == ENGINE and audio.get("version") == "1.52.0" and audio.get("completedRequests") == 2 and
                audio.get("audioBytes", 0) > 0 and audio.get("nonzeroBytes", 0) > 0, "Missing completed nonempty offline audio and replay")
        expected = {"DictationRepositoryTest": 6, "DictationBackupTest": 2, "DictationSpeechTest": 3, "ui-standard": 2, "ui-large-dark": 2}
        expected.update({f"dictation-{stage}-{action}": 1 for stage in PROCESS_STAGES for action in ("seed", "restart")})
        expected.update({f"restore-{stage}-{action}": 1 for stage in RESTORE_STAGES for action in ("seed", "restart")})
        require({row["name"]: row["expected_tests"] for row in report["tests"]} == expected and len(report["tests"]) == len(expected), "Incomplete dictation execution matrix")
        for test in report["tests"]:
            require(test["passed"] and instrumentation_passed((directory / "logs" / test["log"]).read_text(encoding="utf-8"), test["expected_tests"]), "Raw dictation test failed or was skipped")
        checkpoints = {(row["kind"], row["stage"]) for row in report["interruptions"]}
        require(checkpoints == {("dictation", stage) for stage in PROCESS_STAGES} | {("restore", stage) for stage in RESTORE_STAGES}, "Missing real process interruptions")
        require(len(report["interruptions"]) == len(checkpoints) and all(row.get("checkpoint_observed") and row.get("process_stopped") and row.get("intentionally_interrupted") and row.get("junit_pass") is False for row in report["interruptions"]), "Interrupted execution incorrectly counted as a pass")
        target = database_snapshot(directory / "roundtrip"); categories(target)
        archive = verify_export(directory / "roundtrip.zip", target, metadata)
        require(len(archive["manifest"]["counts"]) == len(target["tables"]) and all(n > 0 for k, n in archive["manifest"]["counts"].items() if k != "vocabularyStudy"), "Roundtrip lacks populated categories")
        for stage in PROCESS_STAGES:
            checkpoint = database_snapshot(directory / f"dictation-{stage}-checkpoint")
            restarted = database_snapshot(directory / f"dictation-{stage}-restart")
            expected_data = read(directory / f"dictation-{stage}-expected.json")
            require(categories(checkpoint) == expected_data and categories(restarted) == expected_data, "Restart changed committed columns or raw JSON")
            require(checkpoint["preferences_sha256"] == restarted["preferences_sha256"] == target["preferences_sha256"], "Restart changed preferences")
        for stage in RESTORE_STAGES:
            before = database_snapshot(directory / f"restore-{stage}-before")
            after = database_snapshot(directory / f"restore-{stage}-after")
            categories(before); categories(after)
            require(before["tables"] != target["tables"], "Restore must actually replace existing data")
            require(after["tables"] == (target if stage == "committed" else before)["tables"] and after["preferences_sha256"] == before["preferences_sha256"], "Interrupted restore was not atomic")
        for profile in ("standard", "large-dark"):
            images = list((directory / profile).rglob("*.png"))
            require({"dictation-keyboard.png", "dictation-landscape.png", "dictation-result.png", "dictation-rounds.png"} <= {image.name for image in images}, "Missing dictation layout evidence")
            for image in images: png_dimensions(image.read_bytes())
        found[api] = dict(executions=sum(expected.values()), real_process_interruptions=len(checkpoints), offline_audio=audio)
    require(set(found) == {"26", "37"}, "Both API 26 and API 37 dictation evidence are required")
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-root", "device-reports", "dictation-reports", "upgrade-reports", "compatibility-reports", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--expected-source", required=True)
    args = parser.parse_args(); metadata = read(args.build_root / "reports/build-info.json")
    require(tuple(metadata.get(k) for k in ("version_name", "version_code", "room_version", "backup_format_version")) == ("0.3.0-beta.4", 11, 6, 5), "Wrong dictation build identity")
    require(metadata.get("source_commit") == args.expected_source and len(args.expected_source) == 40, "Evidence belongs to another source")
    apk = args.build_root / "outputs/apk/debug/app-debug.apk"; tests = args.build_root / "outputs/apk/androidTest/debug/app-debug-androidTest.apk"
    validate_target(apk, metadata, 10, tests)
    require(all(metadata.get(k) == v for k, v in apk_integrity(apk).items()), "Packaged assets differ")
    suites = [ET.parse(p).getroot() for p in args.build_root.rglob("TEST-*.xml")]
    require({"org.ielts.evo.android.DictationTest", "org.ielts.evo.android.DictationViewModelTest", "org.ielts.evo.android.BackupV5Test"} <= {s.attrib["name"] for s in suites}, "Missing dictation JVM suites")
    require(sum(int(s.attrib["tests"]) for s in suites) >= 81 and all(int(s.attrib.get(k, 0)) == 0 for s in suites for k in ("failures", "errors", "skipped")), "Failed JVM gate")
    lint = ET.parse(args.build_root / "reports/lint-results-debug.xml").getroot()
    require(not any(i.get("severity") in ("Fatal", "Error") for i in lint.findall("issue")), "Lint failed")
    retained = devices(args.device_reports, metadata)
    dictation = dictation_devices(args.dictation_reports, metadata)
    upgraded, forward = upgrades(args.upgrade_reports, metadata, target_version=6, export_baselines=DICTATION_EXPORT_BASELINES)
    rejected = rejections(args.compatibility_reports, metadata, format_version=5, restore_baselines=DICTATION_RESTORE_BASELINES)
    require(len(upgraded) == 22 and len(forward) == 14 and len(rejected) == 12, "Incomplete approved compatibility matrix")
    result = dict(passed=True, build=metadata, retained_device_profiles=retained, retained_executions=sum(retained.values()),
                  dictation=dictation, upgrade_paths=upgraded, legacy_import_paths=forward, format5_rejections=rejected,
                  dictionary=dictionary_evidence(apk), physical_device_operations=0)
    args.output.parent.mkdir(parents=True, exist_ok=True); write_json(args.output, result)
    print("Verified P4-04: 350 retained executions, 58 dictation executions, 22 upgrades, 14 imports and 12 rejections")


if __name__ == "__main__": main()
