#!/usr/bin/env python3
"""Independently verify P4-03 binaries, raw snapshots and executed emulator reports."""
import argparse
import json
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

from backup_compatibility import VOCABULARY_EXPORT_BASELINES, VOCABULARY_RESTORE_BASELINES, verify_export
from build_info import apk_integrity, sha256
from create_beta_kit import DEVICE_COUNTS as P3_DEVICE_COUNTS
from run_device_checks import instrumentation_passed
from upgrade_support import (baselines, compare_snapshots, database_snapshot, png_dimensions,
                             snapshot_summary, validate_target, write_json)

DEVICE_COUNTS = {key: count + (49 if key.endswith("baseline/phone") else 3)
                 for key, count in P3_DEVICE_COUNTS.items()}


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def commands(report, required=()):
    rows = report.get("commands", [])
    require(rows and all(r.get("passed") for r in rows) and set(required) <= {r["name"] for r in rows},
            "Failed or missing executed commands")


def original_archive(path, spec):
    require(sha256(path) == spec["artifact_sha256"], "Original artifact digest mismatch")
    import hashlib
    with zipfile.ZipFile(path) as archive:
        for name, digest in (("outputs/apk/debug/app-debug.apk", spec["apk_sha256"]),
                             ("outputs/apk/androidTest/debug/app-debug-androidTest.apk", spec["test_apk_sha256"])):
            require(hashlib.sha256(archive.read(name)).hexdigest() == digest, "Original APK bytes changed")


def devices(root, metadata, additional_tests=None):
    additional_tests = additional_tests or {}
    found = {}
    for path in Path(root).rglob("device-report.json"):
        key = path.relative_to(root).as_posix().removesuffix("/device-report.json").replace("/device-reports/", "/")
        require(key in DEVICE_COUNTS and key not in found, "Unexpected or duplicate device profile")
        report = read(path)
        checks = report.get("checks", [])
        tests = [c for c in checks if "expected_tests" in c]
        require(report.get("passed") and report.get("device_kind") == "emulator" and report.get("build") == metadata,
                "Device report belongs to a failed or different build")
        require(checks and all(c.get("passed") for c in checks), "Failed device check")
        require(sum(c["expected_tests"] for c in tests if c["name"] not in additional_tests) == DEVICE_COUNTS[key], "Missing device executions")
        require({c["name"]: c["expected_tests"] for c in tests if c["name"] in additional_tests} == additional_tests, "Missing additional device checks")
        require(any(c.get("name") == "set-layout" for c in tests), "Missing set adaptation check")
        for check in tests:
            expected = check["expected_tests"]
            require(check.get("completed_tests") == expected and check.get("reported_tests") == [expected], "Skipped device tests")
            log = path.parent / (check["name"] + ".txt")
            require(instrumentation_passed(log.read_text(encoding="utf-8"), expected), "Raw instrumentation log did not pass")
        if key.endswith("baseline/phone"):
            require({"set-persist-seed", "set-persist-verify"} <= {c["name"] for c in tests}, "Missing set process restart")
            require(any(c["name"] == "set-stop-before-resume" for c in checks), "Set process was not stopped")
            for stage in ("reading", "transaction", "committed"):
                interrupted = [c for c in checks if c["name"] == f"restore-{stage}-interruption"]
                require(len(interrupted) == 1 and interrupted[0].get("checkpoint_observed") == stage and
                        interrupted[0].get("process_stopped") and interrupted[0].get("intentionally_interrupted") and
                        interrupted[0].get("junit_pass") is False, "Missing observed restore interruption")
        require(any(c.get("name") == "mistake-layout" for c in tests), "Missing mistake layout execution")
        if key.endswith("baseline/phone"):
            require({"mistake-persist-seed", "mistake-persist-verify"} <= {c["name"] for c in tests}, "Missing review process restart")
            require(any(c["name"] == "mistake-stop-before-resume" for c in checks), "Review process was not stopped")
        screenshots = list(path.parent.rglob("reading-set-*.png"))
        require(screenshots, "Missing preserved reading-set screenshots")
        mistake_images = list(path.parent.rglob("mistake-*.png"))
        require(mistake_images, "Missing mistake screenshots")
        screenshots += mistake_images
        vocabulary_images = list(path.parent.rglob("vocabulary-*.png"))
        require({"vocabulary-portrait-keyboard.png", "vocabulary-landscape-keyboard.png"} <= {p.name for p in vocabulary_images}, "Missing vocabulary orientation and keyboard screenshots")
        screenshots += vocabulary_images
        require(any(c["name"] == "vocabulary-layout" for c in tests), "Missing vocabulary adaptation execution")
        if key.endswith("baseline/phone"):
            require({"vocabulary-repository-and-ui", "vocabulary-persist-seed", "vocabulary-persist-verify"} <= {c["name"] for c in tests}, "Missing vocabulary repository or restart tests")
            vocabulary_snapshots(path.parent, metadata)
        require(screenshots, "Missing set screenshots")
        for image in screenshots:
            png_dimensions(image.read_bytes())
        found[key] = DEVICE_COUNTS[key]
    require(set(found) == set(DEVICE_COUNTS), "Incomplete vocabulary device matrix")
    return found


def upgrades(root, metadata, target_version=5, export_baselines=VOCABULARY_EXPORT_BASELINES, upgrade_baselines=None):
    require(type(metadata.get("version_code")) is int, "Missing candidate version for upgrade matrix")
    if upgrade_baselines is not None:
        require(set(upgrade_baselines) <= set(baselines()["baselines"]), "Unknown upgrade baseline")
    registry = {name: spec for name, spec in baselines()["baselines"].items()
                if name in upgrade_baselines} if upgrade_baselines is not None else {
                    name: spec for name, spec in baselines()["baselines"].items()
                    if spec["version_code"] < metadata["version_code"]}
    expected = {(api, name) for api in ("26", "37") for name in registry}
    found, forward = {}, []
    for path in Path(root).rglob("upgrade-report.json"):
        report = read(path); directory = path.parent
        key = (report.get("device", {}).get("sdk"), report.get("baseline"))
        require(key in expected and key not in found, "Unexpected or duplicate upgrade")
        spec = registry[key[1]]
        require(report.get("passed") and report.get("device_kind") == "emulator" and
                report.get("target_build") == metadata and report.get("baseline_build") == spec, "Failed or mismatched upgrade")
        require(report.get("window_preflight", {}).get("passed"), "Missing original-app window preparation")
        commands(report, {"seed-in-original-app", "verify-repositories", "verify-restart", "reopen-in-ui",
                          "export-upgraded-data", "replace-upgraded-data", "restore-upgraded-export", "restart-upgraded-restore"})
        for command in report["commands"]:
            if command["name"] in {"seed-in-original-app", "verify-repositories", "verify-restart", "reopen-in-ui",
                                   "export-upgraded-data", "replace-upgraded-data", "restore-upgraded-export", "restart-upgraded-restore",
                                   "export-in-original-app", "restore-original-export", "restart-original-restore"}:
                require(command.get("returncode") == 0 and instrumentation_passed(
                    (directory / "logs" / command["log"]).read_text(encoding="utf-8"), 1), "Missing raw passing upgrade execution")
        original_archive(directory.parent / "baseline/original-artifact.zip", spec)
        before = database_snapshot(directory / "before")
        after = database_snapshot(directory / "after")
        require(before["room_version"] == spec["room_version"], "Incorrect original schema")
        require(report["comparison"] == compare_snapshots(before, after, target_version=target_version), "Changed upgrade comparison")
        require(report["restart_comparison"] == compare_snapshots(before, database_snapshot(directory / "restart"), target_version=target_version), "Changed restart comparison")
        exported = database_snapshot(directory / "roundtrip-export-source")
        compare_snapshots(after, exported, target_version=target_version)
        require(report["roundtrip_export"] == verify_export(directory / "upgraded-export.zip", exported, metadata), "Changed upgraded export")
        empty = database_snapshot(directory / "roundtrip-empty")
        require(not any(t["rows"] for t in empty["tables"].values()) and empty["preferences_sha256"] == after["preferences_sha256"], "Incomplete empty replacement")
        for field, name in (("roundtrip_comparison", "roundtrip-restored"), ("roundtrip_restart", "roundtrip-restart")):
            require(report[field] == compare_snapshots(after, database_snapshot(directory / name), target_version=target_version), "Changed roundtrip comparison")
        if key[1] in export_baselines:
            commands(report, {"export-in-original-app", "restore-original-export", "restart-original-restore"})
            archive = directory / "original-export.zip"
            source = database_snapshot(directory / "original-export-source")
            require(report["original_export"] == verify_export(archive, source, spec), "Original export changed")
            restored = database_snapshot(directory / "restored-original-backup")
            final = database_snapshot(directory / "after-ui")
            compare_snapshots(dict(source, preferences_sha256=final["preferences_sha256"]), restored, target_version=target_version)
            require(report["original_backup_payload"] == verify_export(archive, restored, spec), "Restored original bytes changed")
            compare_snapshots(restored, database_snapshot(directory / "restored-original-backup-restart"), target_version=target_version)
            forward.append({"api": key[0], "baseline": key[1], "archive_sha256": sha256(archive)})
        found[key] = {"api": key[0], "baseline": key[1], "before": snapshot_summary(before), "after": snapshot_summary(after)}
    require(set(found) == expected, "Every registered original-APK upgrade is required")
    return list(found.values()), forward


def rejections(root, metadata, format_version=4, restore_baselines=VOCABULARY_RESTORE_BASELINES):
    expected = {(api, name) for api in ("26", "37") for name in restore_baselines}
    found = {}
    for path in Path(root).rglob("backup-compatibility-report.json"):
        report = read(path); directory = path.parent
        key = (report.get("device", {}).get("sdk"), report.get("receiver_baseline"))
        require(key in expected and key not in found, "Unexpected or duplicate original receiver")
        spec = baselines()["baselines"][key[1]]
        require(report.get("passed") and report.get("device_kind") == "emulator" and
                report.get("source_build") == metadata and report.get("receiver_build") == spec and
                report.get("rejection_observed") is True and "不受支持" in report.get("rejection_message", ""), "Missing original-app rejection")
        require(report.get("window_preflight", {}).get("passed"), "Missing original-receiver window preparation")
        commands(report, {"initial-package", "seed-in-original-receiver", "readback-transferred-document"})
        source_path = directory.parent / "source"
        source_report = read(source_path / "source-report.json")
        require(source_report.get("passed") and source_report.get("build") == metadata and
                source_report == report["source_report"] and source_report["device"]["sdk"] == key[0], "Changed donor evidence")
        require(source_report.get("window_preflight", {}).get("passed"), "Missing donor window preparation")
        commands(source_report, {"initial-package", "export-in-candidate"})
        source = database_snapshot(source_path / "database")
        archive = source_path / "candidate-export.zip"
        exported = verify_export(archive, source, metadata)
        require(exported == report["source_export"] == source_report["export"] and
                report["transferred_archive_sha256"] == sha256(archive), "Transferred backup differs")
        required_categories = ("setDrafts", "setAttempts", "mistakeSources", "mistakes", "reviewDrafts", "reviewAttempts", "vocabulary")
        if format_version >= 5:
            required_categories += ("dictationDrafts", "dictationAttempts")
        if format_version >= 6:
            required_categories += ("vocabularyStudy",)
        require(exported["manifest"]["formatVersion"] == format_version and all(exported["manifest"]["counts"][k] > 0 for k in required_categories), "New-format test lacks populated learning categories")
        original_archive(directory.parent.parent / "baseline/original-artifact.zip", spec)
        before = database_snapshot(directory / "before")
        for field, name in (("rejection_comparison", "rejected"), ("restart_comparison", "restart")):
            require(report[field] == compare_snapshots(before, database_snapshot(directory / name), target_version=spec["room_version"]), "Rejection changed old data")
        found[key] = {"api": key[0], "receiver": key[1], "archive_sha256": sha256(archive), "data_unchanged": True}
    require(set(found) == expected, "Every supported old-app rejection path is required")
    return list(found.values())


def dictionary_evidence(apk):
    from convert_dictionary import SOURCE, SOURCE_SHA256, SOURCE_BYTES, COMMIT
    import gzip
    import hashlib
    import sqlite3
    import tempfile
    from contextlib import closing
    # Validate the pinned upstream inventory and the exact resource shipped in this APK.
    source = gzip.decompress(SOURCE.read_bytes())
    require(len(source) == SOURCE_BYTES and hashlib.sha256(source).hexdigest() == SOURCE_SHA256, "Pinned dictionary source differs")
    with zipfile.ZipFile(apk) as archive:
        inventory = json.loads(archive.read("assets/dictionary/inventory.json"))
        compressed = archive.read("assets/dictionary/ecdict.pack")
        require(archive.read("assets/licenses/ECDICT-MIT.txt") == Path(__file__).with_name("upstream").joinpath("dictionary/LICENSE").read_bytes(), "Packaged dictionary license changed")
    payload = gzip.decompress(compressed)
    require(inventory["sourceCommit"] == COMMIT and inventory["sourceSha256"] == SOURCE_SHA256, "Dictionary source metadata differs")
    require(hashlib.sha256(compressed).hexdigest() == inventory["compressedSha256"], "Packaged dictionary digest differs")
    require(hashlib.sha256(payload).hexdigest() == inventory["databaseSha256"] and len(payload) == inventory["databaseBytes"], "Uncompressed dictionary digest differs")
    with tempfile.TemporaryDirectory() as directory:
        file = Path(directory) / "dictionary.db"; file.write_bytes(payload)
        with closing(sqlite3.connect(file.as_uri() + "?mode=ro", uri=True)) as database:
            require(database.execute("PRAGMA integrity_check").fetchall() == [("ok",)], "Dictionary integrity failed")
            require(database.execute("SELECT COUNT(*) FROM entries").fetchone()[0] == 770611, "Dictionary coverage differs")
            require(database.execute("SELECT COUNT(*) FROM aliases").fetchone()[0] == 57246, "Inflection inventory differs")
    return inventory


def vocabulary_snapshots(directory, metadata):
    from vocabulary_contract import validate_vocabulary
    def capture(label):
        root = directory / label
        commands(read(root / "capture.json"), {"force-stop", "verify-stopped", "snapshot-stopped"})
        value = database_snapshot(root / "database")
        table = value["tables"]["vocabulary_entries"]
        rows = [dict(zip(table["columns"], row)) for row in table["rows"]]
        require(rows, "Vocabulary recovery evidence must contain saved data")
        validate_vocabulary(rows)
        return value
    target = capture("vocabulary-roundtrip")
    exported = verify_export(directory / "vocabulary-roundtrip.zip", target, metadata)
    require(all(n > 0 for k, n in exported["manifest"]["counts"].items() if k not in ("dictationDrafts", "dictationAttempts", "vocabularyStudy")), "Eleven-category roundtrip must populate every vocabulary-era category")
    before = capture("vocabulary-before-restart")
    after = capture("vocabulary-after-restart")
    for table in before["tables"]:
        if table != "vocabulary_entries":
            require(before["tables"][table] == after["tables"][table], "Vocabulary restart modified unrelated learning data")
    require(before["tables"]["vocabulary_entries"] != after["tables"]["vocabulary_entries"], "Restart did not edit the persisted vocabulary")
    for stage in ("reading", "transaction", "committed"):
        previous = capture(f"vocabulary-restore-{stage}-before")
        current = capture(f"vocabulary-restore-{stage}-after")
        require(previous["tables"]["vocabulary_entries"] != target["tables"]["vocabulary_entries"], "Restore must actually replace vocabulary content")
        expected = target["tables"] if stage == "committed" else previous["tables"]
        require(current["tables"] == expected and current["preferences_sha256"] == previous["preferences_sha256"], "Interrupted recovery did not preserve one complete committed state")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("build-root", "device-reports", "upgrade-reports", "compatibility-reports", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--expected-source", required=True)
    args = parser.parse_args()
    metadata = read(args.build_root / "reports/build-info.json")
    require((metadata.get("version_name"), metadata.get("version_code"), metadata.get("room_version"), metadata.get("backup_format_version")) ==
            ("0.3.0-beta.3", 10, 5, 4), "Wrong vocabulary build identity")
    require(metadata.get("source_commit") == args.expected_source and len(args.expected_source) == 40,
            "Candidate evidence is not bound to the requested source commit")
    apk = args.build_root / "outputs/apk/debug/app-debug.apk"
    tests = args.build_root / "outputs/apk/androidTest/debug/app-debug-androidTest.apk"
    validate_target(apk, metadata, 9, tests)
    require(all(metadata.get(k) == v for k, v in apk_integrity(apk).items()), "Packaged reading content differs")
    suites = [ET.parse(p).getroot() for p in args.build_root.rglob("TEST-*.xml")]
    classes = {s.attrib["name"] for s in suites}
    require({"org.ielts.evo.android.ReadingSetTest", "org.ielts.evo.android.BackupV2Test", "org.ielts.evo.android.MistakeReviewTest", "org.ielts.evo.android.VocabularyTest", "org.ielts.evo.android.BackupV4Test"} <= classes, "Missing reading and mistake JVM suites")
    require(suites and sum(int(s.attrib["tests"]) for s in suites) >= 62 and
            all(int(s.attrib.get(k, 0)) == 0 for s in suites for k in ("failures", "errors", "skipped")), "Failed JVM gate")
    lint = ET.parse(args.build_root / "reports/lint-results-debug.xml").getroot()
    require(not any(i.get("severity") in ("Fatal", "Error") for i in lint.findall("issue")), "Lint gate failed")
    device_counts = devices(args.device_reports, metadata)
    upgraded, forward = upgrades(args.upgrade_reports, metadata)
    rejected = rejections(args.compatibility_reports, metadata)
    require(len(upgraded) == 20 and len(forward) == 12 and len(rejected) == 10, "Incomplete approved compatibility paths")
    result = {"passed": True, "build": metadata, "device_executions": sum(device_counts.values()),
              "device_profiles": device_counts, "observed_restore_interruptions": 6, "set_process_restarts": 2, "mistake_process_restarts": 2, "vocabulary_process_restarts": 2, "dictionary": dictionary_evidence(apk),
              "upgrade_paths": upgraded, "legacy_import_paths": forward, "new_format_rejection_paths": rejected,
              "physical_device_operations": 0}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    write_json(args.output, result)
    print(f"Verified {sum(device_counts.values())} device executions, {len(upgraded)} upgrades, {len(forward)} legacy imports and {len(rejected)} rejections")


if __name__ == "__main__":
    main()
