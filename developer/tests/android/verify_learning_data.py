#!/usr/bin/env python3
"""Recompute P4-06 acceptance from exact binaries, raw logs, archives and SQLite/WAL."""
import argparse
import copy
import hashlib
import json
import re
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

from backup_compatibility import STATISTICS_TABLE_CATEGORIES, verify_export
from build_info import apk_integrity, sha256
from learning_data_contract import (CONTRACT, MATRIX, UPGRADE_BASELINES, EXPORT_BASELINES,
                                   RECEIVER_BASELINES, receiver_accepts, validate_inventory)
from run_device_checks import instrumentation_passed
from run_learning_data_checks import SCENARIOS, RESTORE_STAGES
from statistics_contract import aggregate
from upgrade_support import DATA_FILES, baselines, compare_snapshots, database_snapshot, validate_target, write_json
from verify_backup import verify_archive
from verify_dictation import dictation_devices
from verify_statistics import categories, statistics_devices, statistics_layouts
from verify_vocabulary import commands, devices, dictionary_evidence, original_archive, read, require, upgrades


def indexed_reports(root, filename, expected, key):
    found = {}
    for path in Path(root).rglob(filename):
        report = read(path); identity = key(report)
        require(identity in expected and identity not in found, "Unexpected or duplicate " + filename)
        found[identity] = (path, report)
    require(set(found) == set(expected), "Missing paths for " + filename)
    return found


def raw_tests(directory, report, expected):
    rows = report.get("tests", [])
    require(len(rows) == len(expected) and {r["name"]: r["expected_tests"] for r in rows} == expected,
            "Missing, duplicate or substituted integration tests")
    for row in rows:
        require(row.get("passed") and instrumentation_passed((directory / "logs" / row["log"]).read_text(encoding="utf-8"),
                                                             row["expected_tests"]), "Skipped or failed raw integration tests")


def raw_command(directory, report, name, expected=None, missing=False):
    rows = [r for r in report["commands"] if r["name"] == name]
    require(len(rows) == 1 and rows[0].get("passed") and rows[0].get("returncode") in ((0, 1) if missing else (0,)), "Missing raw command: " + name)
    payload = (directory / "logs" / rows[0]["log"]).read_bytes()
    if missing: require(not payload.strip(), "Expected an absent package without diagnostic errors")
    if expected is not None:
        require(instrumentation_passed(payload.decode("utf-8"), expected), "Missing passing original instrumentation: " + name)
    return payload


def snapshot_digests(roots):
    count = 0
    for root in roots:
        for database in Path(root).rglob("evo-reading.db"):
            require((database.parent.parent / "SHA256SUMS.json").is_file(), "Missing raw database byte checksum index")
        for path in Path(root).rglob("SHA256SUMS.json"):
            index = read(path)
            require(index and set(index) <= set(DATA_FILES) and DATA_FILES[0] in index, "Invalid raw snapshot index")
            actual = {name: sha256(path.parent / name) for name in DATA_FILES if (path.parent / name).is_file()}
            require(index == actual, "Modified database, WAL or local preferences")
            count += 1
    require(count > 0, "No preserved database byte checksums")
    return count


def full_states_differ(before, target):
    old, new = categories(before), categories(target)
    require(all(old[k] and new[k] and old[k] != new[k] for k in old), "Every learning category must be nonempty and distinguishable")


def receiver_outcome(report, manifest, baseline):
    accepted = receiver_accepts(baseline, manifest["formatVersion"], manifest["databaseVersion"])
    outcome = "restored" if accepted else "rejected"
    require(report.get("expected_outcome") == outcome and report.get("restoration_observed", False) is accepted
            and report.get("rejection_observed", False) is (not accepted), "Misclassified acceptance or rejection")
    return outcome


def unchanged(expected, actual):
    compare_snapshots(expected, actual, target_version=7)
    require(expected["tables"] == actual["tables"], "Replacement retained unexpected rows or columns")


def receiver_paths(root, metadata):
    expected = {(api, name) for api in MATRIX["apis"] for name in RECEIVER_BASELINES}
    results = {"rejected": [], "restored": []}
    for (api, name), (path, report) in indexed_reports(root, "backup-compatibility-report.json", expected,
            lambda r: (r.get("device", {}).get("sdk"), r.get("receiver_baseline"))).items():
        directory = path.parent; spec = baselines()["baselines"][name]
        require(report.get("passed") and report.get("device_kind") == "emulator" and report.get("source_build") == metadata
                and report.get("receiver_build") == spec and report.get("window_preflight", {}).get("passed"), "Wrong receiver source or build")
        commands(report, {"initial-package", "seed-in-original-receiver", "readback-transferred-document", "installed-apk"})
        raw_command(directory, report, "seed-in-original-receiver", 1)
        require(hashlib.sha256(raw_command(directory, report, "installed-apk")).hexdigest() == spec["apk_sha256"], "Wrong installed original receiver")
        raw_command(directory, report, "initial-package", missing=True)
        original_archive(directory.parent.parent / "baseline/original-artifact.zip", spec)
        donor = directory.parent / "source"; source_report = read(donor / "source-report.json")
        require(source_report == report["source_report"] and source_report.get("passed") and source_report.get("build") == metadata
                and source_report.get("device", {}).get("sdk") == api, "Wrong donor source, APK or API")
        commands(source_report, {"initial-package", "export-in-candidate", "installed-apk"})
        raw_command(donor, source_report, "initial-package", missing=True)
        raw_command(donor, source_report, "export-in-candidate", 1)
        require(hashlib.sha256(raw_command(donor, source_report, "installed-apk")).hexdigest() == metadata["apk_sha256"], "Wrong installed donor")
        source = database_snapshot(donor / "database"); archive = donor / "candidate-export.zip"
        exported = verify_export(archive, source, metadata); manifest = exported["manifest"]
        require(exported == source_report["export"] == report["source_export"], "Changed donor archive or database")
        require(all(n > 0 for n in manifest["counts"].values()) and len(manifest["counts"]) == 14, "Donor lacks fourteen populated categories")
        require(report["transferred_archive_sha256"] == sha256(archive) and
                raw_command(directory, report, "readback-transferred-document") == archive.read_bytes(), "Transferred bytes differ")
        outcome = receiver_outcome(report, manifest, name)
        accepted = outcome == "restored"
        before = database_snapshot(directory / "before")
        require(before["preferences_sha256"] and before["preferences_sha256"] != source["preferences_sha256"], "Receiver appearance must be independent")
        if accepted:
            full_states_differ(before, source)
            local_counts = {k: len(v) for k, v in categories(before).items()}
            require(report.get("preview_counts") == dict(archive=manifest["counts"], target=manifest["counts"], local=local_counts), "Incomplete fourteen-category preview")
            cancelled = database_snapshot(directory / "cancelled")
            require(report["cancel_comparison"] == compare_snapshots(before, cancelled, target_version=7), "Cancellation changed local state")
            expected_state = dict(source, preferences_sha256=before["preferences_sha256"])
            restored = database_snapshot(directory / "restored"); restarted = database_snapshot(directory / "restart")
            unchanged(expected_state, restored); unchanged(expected_state, restarted)
            require(report["restore_comparison"] == compare_snapshots(expected_state, restored, target_version=7) and
                    report["restart_comparison"] == compare_snapshots(restored, restarted, target_version=7), "Changed same-format comparisons")
            require(report["restored_export"] == verify_export(archive, restored, metadata) and
                    report["restart_export"] == verify_export(archive, restarted, metadata), "Same-format restore changed raw data")
        else:
            require("不受支持" in report.get("rejection_message", ""), "Missing explicit old-app rejection")
            for field, name in (("rejection_comparison", "rejected"), ("restart_comparison", "restart")):
                require(report[field] == compare_snapshots(before, database_snapshot(directory / name), target_version=spec["room_version"]), "Rejection changed old data")
        results[outcome].append(dict(api=api, baseline=report["receiver_baseline"], archive_sha256=sha256(archive)))
    require(len(results["rejected"]) == 14 and len(results["restored"]) == 2, "Incomplete reverse compatibility matrix")
    return {outcome: sorted(rows, key=lambda r: (r["api"], r["baseline"])) for outcome, rows in results.items()}


def clean_recovery(directory):
    require((directory / "journal.json").read_bytes() == b"" and (directory / "staging.txt").read_text() == ""
            and not list(directory.glob("staged-*.bin")), "Recovery journal or staging was not cleaned")


def integration_devices(root, metadata):
    found = {}
    for api, (path, report) in indexed_reports(root, "learning-data-report.json", set(MATRIX["apis"]), lambda r: r.get("device", {}).get("sdk")).items():
        directory = path.parent
        require(report.get("passed") and report.get("build") == metadata and report.get("device_kind") == "emulator"
                and report.get("offline") and report.get("window_preflight", {}).get("passed"), "Failed or mismatched integrated evidence")
        commands(report, {"installed-apk", "verify-no-default-route", "verify-still-offline"})
        require(hashlib.sha256(raw_command(directory, report, "installed-apk")).hexdigest() == metadata["apk_sha256"], "Wrong integrated application APK")
        for name in ("verify-no-default-route", "verify-still-offline"):
            require(not raw_command(directory, report, name).strip(), "Integration had an active network route")
        expected_tests = {f"{s}-{a}": 1 for s in SCENARIOS for a in ("before", "after", "restart")}
        expected_tests.update({f"{s}-{a}": 1 for s in RESTORE_STAGES for a in ("seed", "restart")})
        raw_tests(directory, report, expected_tests)
        target = database_snapshot(directory / "restore/after")
        metrics = {}
        for scenario in SCENARIOS:
            case = directory / scenario
            before = database_snapshot(case / "before"); after = database_snapshot(case / "after"); restart = database_snapshot(case / "restart")
            full_states_differ(before, target)
            exported = verify_export(case / "evidence/target.zip", target, metadata)
            require(len(exported["manifest"]["counts"]) == 14 and all(exported["manifest"]["counts"].values()), "Incomplete integrated backup")
            expected = copy.deepcopy(target if scenario in ("restore", "late-writes") else before)
            expected["preferences_sha256"] = before["preferences_sha256"]
            if scenario == "empty":
                for table in expected["tables"].values(): table["rows"] = []
            if scenario == "stale":
                table = expected["tables"]["vocabulary_study"]
                for row in table["rows"]:
                    for column in ("durationMs", "revision"): row[table["columns"].index(column)] += 1
            unchanged(expected, after); unchanged(expected, restart); clean_recovery(case / "cleanup")
            result = read(case / "evidence/result.json")
            phase = "SUCCESS" if scenario in ("restore", "late-writes", "empty") else "IDLE" if scenario in ("cancel", "stale") else "FAILED"
            require(result["scenario"] == scenario and result["terminalPhase"] == phase, "Wrong scenario outcome")
            generation_delta = 1 if scenario in ("restore", "late-writes", "empty", "stale") else 0
            require(result["generationAfter"] - result["generationBefore"] == generation_delta, "Failed transaction changed generation")
            require(result["staleWriteRejected"] is (scenario == "late-writes"), "Missing old-session write isolation")
            if scenario not in ("future", "pair", "corrupt", "reference", "provider"):
                require(read(case / "evidence/preview.json") == categories(before), "Preview wrote learning data")
                counts = {k: len(v) for k, v in categories(target if scenario != "empty" else expected).items()}
                require(result["preview"] == counts and result["local"] == {k: len(v) for k, v in categories(before).items()}
                        and (result["formatVersion"], result["databaseVersion"]) == (6, 7), "Incomplete or incorrect preview")
            if scenario in ("future", "pair", "corrupt", "reference"):
                try: verify_archive(case / "evidence/input.zip")
                except (ValueError, KeyError, zipfile.BadZipFile): pass
                else: raise ValueError("Rejection fixture is not actually invalid")
            metrics[scenario] = aggregate(categories(restart), CONTRACT["statistics"]["at"], CONTRACT["statistics"]["zone"])
        interruptions = report.get("interruptions", [])
        require(len(interruptions) == 3 and {(r["kind"], r["stage"]) for r in interruptions} == {("restore", s) for s in RESTORE_STAGES}, "Missing or duplicate interruptions")
        for row in interruptions:
            stage = row["stage"]; case = directory / ("interrupted-" + stage)
            require(row.get("checkpoint_observed") and row.get("process_stopped") and row.get("intentionally_interrupted")
                    and row.get("junit_pass") is False and str(row.get("pid", "")).isdigit(), "Interrupted execution miscounted as passing")
            require(raw_command(directory, report, "checkpoint-observed-" + stage).decode().strip() == stage, "Missing observed checkpoint")
            interrupted = (directory / f"restore-{stage}-interrupted.txt").read_text(encoding="utf-8")
            require(interrupted and not instrumentation_passed(interrupted, 1), "Intentional interruption has no raw termination evidence")
            before = database_snapshot(case / "before"); full_states_differ(before, target)
            expected = dict(target if stage == "committed" else before, preferences_sha256=before["preferences_sha256"])
            unchanged(expected, database_snapshot(case / "checkpoint")); unchanged(expected, database_snapshot(case / "restart"))
            journal = read(case / "checkpoint-recovery/journal.json")
            require(journal["fingerprintVersion"] == 6 and len(journal["before"]) == 64 and
                    ((journal.get("after") is None) if stage == "reading" else len(journal.get("after", "")) == 64), "Incorrect checkpoint recovery journal")
            if stage == "reading": require(list((case / "checkpoint-recovery").glob("staged-*.bin")), "Reading checkpoint never created staging")
            message = (case / "recovery-message.txt").read_text(encoding="utf-8")
            require({"reading": "读取备份已中断", "transaction": "未提交", "committed": "完整一致"}[stage] in message, "Wrong recovery classification")
            clean_recovery(case / "cleanup")
        found[api] = dict(executions=sum(expected_tests.values()), interruptions=3, metrics=metrics)
    return found


def candidate_identity(metadata, source):
    require(tuple(metadata.get(k) for k in ("version_name", "version_code", "room_version", "backup_format_version")) ==
            ("0.3.0-beta.6", 13, 7, 6), "Wrong learning-data candidate identity")
    require(metadata.get("source_commit") == source and len(source) == 40, "Evidence belongs to another source")


def upgrade_statistics(root):
    result = []
    for path in sorted(Path(root).rglob("upgrade-report.json")):
        report = read(path)
        values = [aggregate(categories(database_snapshot(path.parent / name)), CONTRACT["statistics"]["at"], CONTRACT["statistics"]["zone"])
                  for name in ("after", "restart", "roundtrip-restored", "roundtrip-restart")]
        require(all(value == values[0] for value in values), "Upgrade/restore changed independently recalculated statistics")
        result.append(dict(api=report["device"]["sdk"], baseline=report["baseline"], metrics=values[0]))
    require(len(result) == 26, "Every upgrade must recalculate statistics")
    return sorted(result, key=lambda r: (r["api"], r["baseline"]))


def host_tests(root):
    results = {}
    for name, minimum in (("python-tests", 153), ("lifecycle-tests", 44)):
        output = (root / (name + ".txt")).read_text(encoding="utf-8")
        counts = re.findall(r"^Ran (\d+) tests? in ", output, re.MULTILINE)
        require(len(counts) == 1 and int(counts[0]) >= minimum and re.search(r"^OK\s*$", output, re.MULTILINE)
                and not re.search(r"\bskipped\b|^FAILED|^ERROR:|^FAIL:", output, re.MULTILINE), "Missing, skipped or failed host tests")
        results[name] = int(counts[0])
    require("Reading pack verified:" in (root / "content.txt").read_text(), "Content conversion was not checked")
    require(read(root / "dictionary.txt").get("rows") == 770611, "Dictionary conversion was not checked")
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-root", "device-reports", "statistics-reports", "dictation-reports", "upgrade-reports", "compatibility-reports", "learning-data-reports", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--expected-source", required=True)
    args = parser.parse_args(); validate_inventory()
    metadata = read(args.build_root / "reports/build-info.json"); candidate_identity(metadata, args.expected_source)
    apk = args.build_root / "outputs/apk/debug/app-debug.apk"; tests = args.build_root / "outputs/apk/androidTest/debug/app-debug-androidTest.apk"
    validate_target(apk, metadata, 12, tests)
    host = host_tests(args.build_root / "reports/verification-inputs")
    require(all(metadata.get(k) == v for k, v in apk_integrity(apk).items()), "Packaged assets differ")
    suites = [ET.parse(p).getroot() for p in args.build_root.rglob("TEST-*.xml")]
    require(sum(int(s.attrib["tests"]) for s in suites) >= 101 and all(int(s.attrib.get(k, 0)) == 0 for s in suites for k in ("failures", "errors", "skipped")), "Missing, skipped or failed JVM tests")
    require(not any(i.get("severity") in ("Fatal", "Error") for i in ET.parse(args.build_root / "reports/lint-results-debug.xml").getroot().findall("issue")), "Lint failed")
    checked_snapshots = snapshot_digests((args.device_reports, args.statistics_reports, args.dictation_reports, args.upgrade_reports, args.compatibility_reports, args.learning_data_reports))
    retained = devices(args.device_reports, metadata, additional_tests={"statistics-layout": 3})
    layouts = statistics_layouts(args.device_reports); dictation = dictation_devices(args.dictation_reports, metadata)
    statistics = statistics_devices(args.statistics_reports, metadata)
    upgraded, forward = upgrades(args.upgrade_reports, metadata, target_version=7, export_baselines=EXPORT_BASELINES, upgrade_baselines=UPGRADE_BASELINES)
    require(len(upgraded) == 26 and len(forward) == 18, "Incomplete original upgrade/import matrix")
    reverse = receiver_paths(args.compatibility_reports, metadata); integrated = integration_devices(args.learning_data_reports, metadata)
    result = dict(passed=True, build=metadata, contract=CONTRACT, retained_profiles=retained, retained_executions=sum(retained.values()),
                  statistics_layouts=layouts, dictation=dictation, statistics=statistics, integration=integrated,
                  upgrade_paths=sorted(upgraded, key=lambda r: (r["api"], r["baseline"])),
                  legacy_import_paths=sorted(forward, key=lambda r: (r["api"], r["baseline"])), reverse_paths=reverse, checked_raw_snapshots=checked_snapshots,
                  host_tests=host, upgrade_statistics=upgrade_statistics(args.upgrade_reports),
                  dictionary=dictionary_evidence(apk), physical_device_operations=0)
    args.output.parent.mkdir(parents=True, exist_ok=True); write_json(args.output, result)
    print("Verified P4-06: 26 upgrades, 18 imports, 14 rejections, 2 same-format restores; retained coverage plus 84 integration executions and 6 observed interruptions")


if __name__ == "__main__": main()
