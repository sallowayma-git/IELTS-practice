#!/usr/bin/env python3
"""Fail closed unless exact APK/source, raw executions and database bytes satisfy P4-05."""
import argparse
from pathlib import Path
import xml.etree.ElementTree as ET

from backup_compatibility import STATISTICS_EXPORT_BASELINES, STATISTICS_RESTORE_BASELINES, STATISTICS_TABLE_CATEGORIES, verify_export
from build_info import apk_integrity
from dictation_contract import validate_dictation
from run_device_checks import instrumentation_passed
from run_statistics_checks import PROCESS_STAGES, RESTORE_STAGES
from statistics_contract import aggregate, validate_study
from upgrade_support import database_snapshot, png_dimensions, validate_target, write_json
from verify_dictation import dictation_devices
from verify_vocabulary import commands, devices, dictionary_evidence, read, rejections, require, upgrades


def categories(snapshot):
    require(snapshot["room_version"] == 7 and set(snapshot["tables"]) == set(STATISTICS_TABLE_CATEGORIES), "Incomplete fourteen-table database")
    result = {category: [dict(zip(snapshot["tables"][table]["columns"], row)) for row in snapshot["tables"][table]["rows"]]
              for table, category in STATISTICS_TABLE_CATEGORIES.items()}
    validate_dictation(result); validate_study(result)
    return result


def statistics_devices(root, metadata):
    found = {}
    for path in Path(root).rglob("statistics-report.json"):
        report = read(path); directory = path.parent; api = report.get("device", {}).get("sdk")
        require(api in ("26", "37") and api not in found, "Unexpected or duplicate statistics API")
        require(report.get("passed") and report.get("build") == metadata and report.get("device_kind") == "emulator" and report.get("offline"), "Failed or mismatched statistics evidence")
        require(report.get("window_preflight", {}).get("passed"), "Missing stable window preparation")
        commands(report, {"airplane-broadcast", "disable-network-links", "verify-no-default-route", "verify-still-offline", "installed-apk"})
        for name in ("verify-no-default-route", "verify-still-offline"):
            rows = [row for row in report["commands"] if row["name"] == name]
            require(len(rows) == 1 and not (directory / "logs" / rows[0]["log"]).read_text().strip(), "Offline route evidence is missing")
        expected = {"StatisticsRepositoryTest": 4, "StatisticsBackupTest": 3}
        expected.update({f"statistics-{stage}-{action}": 1 for stage in PROCESS_STAGES for action in ("seed", "restart")})
        expected.update({f"restore-{stage}-{action}": 1 for stage in RESTORE_STAGES for action in ("seed", "restart")})
        require({row["name"]: row["expected_tests"] for row in report["tests"]} == expected and len(report["tests"]) == len(expected), "Incomplete statistics executions")
        for row in report["tests"]:
            require(row.get("passed") and instrumentation_passed((directory / "logs" / row["log"]).read_text(encoding="utf-8"), row["expected_tests"]), "Raw statistics test did not pass")
        interruptions = report["interruptions"]
        expected_interruptions = {("statistics", stage) for stage in PROCESS_STAGES} | {("restore", stage) for stage in RESTORE_STAGES}
        require({(r["kind"], r["stage"]) for r in interruptions} == expected_interruptions and len(interruptions) == len(expected_interruptions), "Missing actual process interruptions")
        require(all(r.get("checkpoint_observed") and r.get("process_stopped") and r.get("intentionally_interrupted") and r.get("junit_pass") is False for r in interruptions), "An interrupted test cannot count as passing")
        target = database_snapshot(directory / "roundtrip"); target_data = categories(target)
        exported = verify_export(directory / "roundtrip.zip", target, metadata)
        require(len(exported["manifest"]["counts"]) == 14 and all(n > 0 for n in exported["manifest"]["counts"].values()), "Roundtrip does not populate all fourteen categories")
        metrics = {}
        for stage in PROCESS_STAGES:
            checkpoint = database_snapshot(directory / f"statistics-{stage}-checkpoint")
            restarted = database_snapshot(directory / f"statistics-{stage}-restart")
            expected_data = read(directory / f"statistics-{stage}-expected.json")
            require(categories(checkpoint) == categories(restarted) == expected_data, "Termination changed persisted timing or original JSON")
            require(checkpoint["preferences_sha256"] == restarted["preferences_sha256"] == target["preferences_sha256"], "Restart changed appearance")
            require(len(expected_data["vocabularyStudy"]) == len(target_data["vocabularyStudy"]) + 1, "No actual viewing checkpoint")
            metrics[stage] = aggregate(expected_data, "2026-12-31T12:00:00Z")
        for stage in RESTORE_STAGES:
            before = database_snapshot(directory / f"restore-{stage}-before"); after = database_snapshot(directory / f"restore-{stage}-after")
            categories(before); categories(after)
            require(before["tables"] != target["tables"] and after["tables"] == (target if stage == "committed" else before)["tables"], "Fourteen-category replacement is not atomic")
            require(before["preferences_sha256"] == after["preferences_sha256"], "Recovery changed appearance")
        found[api] = dict(executions=sum(expected.values()), interruptions=len(interruptions), metrics=metrics)
    require(set(found) == {"26", "37"}, "Both API 26 and API 37 statistics results are required")
    return found


def statistics_layouts(root):
    found = {}
    for path in Path(root).rglob("device-report.json"):
        report = read(path)
        checks = [row for row in report["checks"] if row["name"] == "statistics-layout"]
        require(len(checks) == 1 and checks[0]["expected_tests"] == 3 and checks[0].get("passed"), "Statistics UI did not run on every retained profile")
        require(instrumentation_passed((path.parent / "statistics-layout.txt").read_text(encoding="utf-8"), 3), "Missing raw statistics layout executions")
        images = list(path.parent.rglob("statistics-*.png"))
        require({"statistics-overview.png", "statistics-landscape.png", "statistics-lookup-keyboard.png", "statistics-rules.png", "statistics-unfinished.png"} <= {p.name for p in images}, "Incomplete statistics layout evidence")
        for image in images: png_dimensions(image.read_bytes())
        found[path.relative_to(root).as_posix()] = 3
    require(len(found) == 13, "All thirteen device configurations must exercise statistics")
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-root", "device-reports", "statistics-reports", "dictation-reports", "upgrade-reports", "compatibility-reports", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--expected-source", required=True)
    args = parser.parse_args(); metadata = read(args.build_root / "reports/build-info.json")
    require(tuple(metadata.get(k) for k in ("version_name", "version_code", "room_version", "backup_format_version")) == ("0.3.0-beta.5", 12, 7, 6), "Wrong statistics candidate identity")
    require(metadata.get("source_commit") == args.expected_source and len(args.expected_source) == 40, "Evidence belongs to another source")
    apk = args.build_root / "outputs/apk/debug/app-debug.apk"; tests = args.build_root / "outputs/apk/androidTest/debug/app-debug-androidTest.apk"
    validate_target(apk, metadata, 11, tests)
    require(all(metadata.get(k) == v for k, v in apk_integrity(apk).items()), "Packaged assets differ")
    suites = [ET.parse(p).getroot() for p in args.build_root.rglob("TEST-*.xml")]
    require({"org.ielts.evo.android." + name for name in ("LearningStatisticsTest", "VocabularyStudyTrackerTest", "StatisticsViewModelTest", "BackupV6Test")} <= {s.attrib["name"] for s in suites}, "Missing statistics JVM suites")
    require(sum(int(s.attrib["tests"]) for s in suites) >= 101 and all(int(s.attrib.get(k, 0)) == 0 for s in suites for k in ("failures", "errors", "skipped")), "JVM validation failed")
    lint = ET.parse(args.build_root / "reports/lint-results-debug.xml").getroot()
    require(not any(i.get("severity") in ("Fatal", "Error") for i in lint.findall("issue")), "Lint failed")
    retained = devices(args.device_reports, metadata, additional_tests={"statistics-layout": 3})
    layouts = statistics_layouts(args.device_reports)
    dictation = dictation_devices(args.dictation_reports, metadata)
    statistics = statistics_devices(args.statistics_reports, metadata)
    upgraded, forward = upgrades(args.upgrade_reports, metadata, target_version=7, export_baselines=STATISTICS_EXPORT_BASELINES)
    rejected = rejections(args.compatibility_reports, metadata, format_version=6, restore_baselines=STATISTICS_RESTORE_BASELINES)
    require(len(upgraded) == 24 and len(forward) == 16 and len(rejected) == 14, "Incomplete approved compatibility matrix")
    result = dict(passed=True, build=metadata, retained_profiles=retained, retained_executions=sum(retained.values()), statistics_layouts=layouts,
                  dictation=dictation, statistics=statistics, upgrade_paths=upgraded, legacy_import_paths=forward, format6_rejections=rejected,
                  dictionary=dictionary_evidence(apk), physical_device_operations=0)
    args.output.parent.mkdir(parents=True, exist_ok=True); write_json(args.output, result)
    print("Verified P4-05: 350 retained executions, 58 dictation executions, 39 statistics layout executions, 34 storage/recovery executions, 24 upgrades, 16 imports and 14 rejections")


if __name__ == "__main__": main()
