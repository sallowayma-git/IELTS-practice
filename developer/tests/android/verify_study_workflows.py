#!/usr/bin/env python3
"""Independently replay P4-07 emulator evidence; never infer physical/TalkBack acceptance."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import xml.etree.ElementTree as ET

from backup_compatibility import STATISTICS_TABLE_CATEGORIES, verify_export
from build_info import sha256
from run_device_checks import instrumentation_passed
from run_study_workflow_checks import ACCESSIBILITY, MATRIX, PROFILES, SNAPSHOTS, STAGES
from statistics_contract import aggregate
from upgrade_support import TABLE_KEYS, compare_snapshots, database_snapshot, validate_target, write_json
from verify_learning_data import candidate_identity, raw_command, snapshot_digests
from verify_statistics import categories
from verify_vocabulary import read, require

SCREENSHOTS = ("reading-resume", "mistake-landscape", "vocabulary-context", "dictation-interrupted",
               "dictation-result", "statistics", "restored", "restored-restart",
               "accessibility-keyboard-and-lookup", "accessibility-voices-0", "accessibility-voices-1")


def candidate(build_root, expected_source):
    metadata = read(build_root / "reports/build-info.json")
    candidate_identity(metadata, expected_source)
    apk = build_root / "outputs/apk/debug/app-debug.apk"
    tests = build_root / "outputs/apk/androidTest/debug/app-debug-androidTest.apk"
    require(sha256(apk) == metadata["apk_sha256"] and sha256(tests) == metadata["test_apk_sha256"], "Changed study APK bytes")
    validate_target(apk, metadata, 12, tests)
    return metadata


def checkpoint_matches(checkpoint, data):
    require(set(checkpoint) <= set(STATISTICS_TABLE_CATEGORIES.values()), "Unexpected checkpoint category")
    for table, category in STATISTICS_TABLE_CATEGORIES.items():
        require(sorted(checkpoint.get(category, []), key=lambda row: row[TABLE_KEYS[table]]) == data[category],
                "Application checkpoint differs from stopped database: " + category)


def journey_statistics(data):
    statistics = aggregate(data, "2030-01-01T00:00:00Z")
    for kind, correct, total in (("reading", 39, 40), ("review", 1, 1), ("dictation", 1, 1)):
        require(statistics[kind]["count"] == 1 and statistics[kind]["correct"] == correct and statistics[kind]["total"] == total,
                "Wrong independent study statistics: " + kind)
    require(statistics["vocabularyCount"] == 1 and all(statistics[k]["count"] == 0 for k in
            ("unfinishedReading", "unfinishedReview", "unfinishedDictation")), "Wrong restored study inventory")
    return statistics


def actual_export(directory, report):
    path = directory / "export.zip"
    require(raw_command(directory, report, "actual-export") == path.read_bytes(), "Changed actual export")
    return path


def stored_theme(directory, theme):
    # DisplayPreferences stores exactly one string entry in the DataStore
    # Preferences protobuf: preferences["theme"].string = light or dark.
    require(theme in ("light", "dark"), "Unexpected study theme")
    value = b"\x2a" + bytes([len(theme)]) + theme.encode("ascii")
    entry = b"\x0a\x05theme\x12" + bytes([len(value)]) + value
    expected = b"\x0a" + bytes([len(entry)]) + entry
    require((directory / "files/datastore/display.preferences_pb").read_bytes() == expected,
            "Stored appearance differs from study configuration")


def effective_display(raw, kind, expected):
    require(kind in ("size", "density"), "Unexpected display property")
    value = r"[1-9]\d*x[1-9]\d*" if kind == "size" else r"[1-9]\d*"
    values = {}
    for line in raw.decode("ascii").splitlines():
        match = re.fullmatch(r"(Physical|Override) " + kind + r": (" + value + r")", line.strip())
        require(match is not None and match[1] not in values, "Malformed or duplicate display " + kind)
        values[match[1]] = match[2]
    require("Physical" in values and values.get("Override", values.get("Physical")) == expected,
            "Wrong actual display " + kind)


def reports(root):
    found = {}
    for path in Path(root).rglob("study-workflow-report.json"):
        report = read(path); key = (report.get("device", {}).get("sdk"), report.get("profile"))
        require(key in MATRIX and key not in found, "Unexpected or duplicate study API/profile")
        found[key] = (path, report)
    require(set(found) == set(MATRIX), "Missing required study API/profile")
    return found


def executed_tests(directory, report):
    expected = list(STAGES + ACCESSIBILITY)
    rows = report.get("tests", [])
    require([row.get("name") for row in rows] == expected, "Missing, duplicated or reordered study stages")
    for row in rows:
        require(row.get("passed") is True and row.get("expected_tests") == 1, "Wrong study test count/status")
        log = Path(row["log"])
        require(log.name == str(log), "Study log must stay in its raw directory")
        output = (directory / "logs" / log).read_text(encoding="utf-8")
        require(instrumentation_passed(output, 1), "Failed or skipped raw study execution")
        cls = "StudyWorkflowTest" if row["name"] in STAGES else "StudyAccessibilityTest"
        require("INSTRUMENTATION_STATUS: class=org.ielts.evo.android." + cls in output and
                "INSTRUMENTATION_STATUS: test=" + row["name"] + "\n" in output.replace("\r\n", "\n"), "Substituted raw study test")
    return len(rows)


def verify_profile(path, report, metadata):
    directory = path.parent
    require(report.get("passed") is True and report.get("device_kind") == "emulator" and
            report.get("build") == metadata and report.get("talkback_observed") is False,
            "Failed or mismatched study report; automated checks cannot certify TalkBack")
    profile = report["profile"]; size, density, font, theme = PROFILES[profile]
    require(report.get("configuration") == dict(size=size, density=density, font=font, theme=theme), "Wrong study configuration")
    require(report.get("process_restarts") == list(STAGES), "Missing independent process restarts")
    require(report.get("window_preflight", {}).get("passed"), "Window preflight did not pass")
    require(all(row.get("passed") for row in report.get("commands", [])), "Failed raw study command")
    require(all(Path(row["log"]).name == row["log"] for row in report["commands"]), "Raw study logs must stay in their directory")
    require(hashlib.sha256(raw_command(directory, report, "installed-apk")).hexdigest() == metadata["apk_sha256"], "Wrong installed study APK")
    for name in ("no-default-route-before", "no-default-route-after"):
        require(not raw_command(directory, report, name).strip(), "Study journey acquired network connectivity")
    effective_display(raw_command(directory, report, "configured-size"), "size", size)
    effective_display(raw_command(directory, report, "configured-density"), "density", density)
    require(raw_command(directory, report, "configured-font").decode().strip() == font, "Wrong actual font scale")
    count = executed_tests(directory, report)
    states = {stage: database_snapshot(directory / stage) for stage in STAGES}
    for stage in STAGES: stored_theme(directory / stage, theme)
    snapshot_digests([directory])
    first, second, completed, restarted = [states[stage] for stage in STAGES]
    first_data, second_data, complete_data = [categories(value) for value in (first, second, completed)]
    require(len(first_data["setDrafts"]) == 1 and not first_data["setAttempts"], "Missing real unfinished reading journey")
    require(len(second_data["setAttempts"]) == len(second_data["reviewAttempts"]) == len(second_data["vocabulary"]) == len(second_data["dictationDrafts"]) == 1,
            "Journey did not connect reading, review, contextual vocabulary and unfinished dictation")
    require(not complete_data["setDrafts"] and not complete_data["dictationDrafts"] and len(complete_data["dictationAttempts"]) == 1,
            "Journey left incomplete study records")
    require(second_data["setAttempts"] == complete_data["setAttempts"] and second_data["reviewAttempts"] == complete_data["reviewAttempts"]
            and second_data["vocabulary"] == complete_data["vocabulary"], "Subsequent study changed original learning snapshots")
    compare_snapshots(completed, restarted, target_version=7)
    require(completed["tables"] == restarted["tables"], "Restart changed restored records")
    checkpoint_data = dict(reading=first_data, dictation=second_data, complete=complete_data, restored=categories(restarted))
    for name in SNAPSHOTS:
        payload = json.loads(raw_command(directory, report, "expected-" + name))
        require(payload == read(directory / (name + ".json")), "Modified application checkpoint")
        checkpoint_matches(payload, checkpoint_data[name])
    require(read(directory / "complete.json") == read(directory / "restored.json"), "Restore changed the actual exported journey")
    exported = verify_export(actual_export(directory, report), completed, metadata)
    statistics = journey_statistics(complete_data)
    for name in SCREENSHOTS:
        screenshot = directory / "screenshots" / ("study-" + name + ".png")
        require(screenshot.is_file() and screenshot.read_bytes().startswith(b"\x89PNG\r\n\x1a\n"), "Missing screenshot: " + name)
        tree = screenshot.with_suffix(".xml")
        require(tree.is_file() and ET.parse(tree).getroot().tag == "hierarchy", "Missing accessibility tree: " + name)
    return dict(api=report["device"]["sdk"], profile=profile, tests=count, process_restarts=len(STAGES) - 1,
                exported=exported, statistics=statistics, snapshot_tables=len(completed["tables"]), screenshots=len(SCREENSHOTS))


def verify(args):
    metadata = candidate(args.build_root, args.expected_source)
    results = [verify_profile(path, report, metadata) for _, (path, report) in sorted(reports(args.device_reports).items())]
    return dict(passed=True, scope="emulator study workflow and automated accessibility checks", build=metadata,
                profiles=results, executed_tests=sum(row["tests"] for row in results),
                physical_acceptance="requires separate exact-APK physical evidence",
                talkback_acceptance="requires actual navigation and announcement observations")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-root", "device-reports", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--expected-source", required=True)
    args = parser.parse_args(); result = verify(args); write_json(args.output, result)
    print(json.dumps(dict(passed=result["passed"], executed_tests=result["executed_tests"])))


if __name__ == "__main__": main()
