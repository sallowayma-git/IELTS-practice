#!/usr/bin/env python3
"""Independently recheck original artifacts and raw recovery-guide exercise output."""
import argparse
import hashlib
import json
from pathlib import Path
import zipfile

from backup_compatibility import verify_export
from build_info import sha256
from run_device_checks import instrumentation_passed
from run_recovery_guide_checks import APK, TEST_APK, SOURCE, RUN, GUIDE, validate_originals
from upgrade_support import compare_snapshots, database_snapshot, png_dimensions, snapshot_summary, write_json


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def originals(root):
    for name, artifact_id, digest in (
        ("android-stable-kit", 17783675980, "b1579ace7b8471b58d1b4a8cf7d899c0a1b0771452b6babc1c8d6ff154d92b80"),
        ("android-build", 17781967836, "737a0caefe5ee42b9d5d73a1d5c93d7c174b7f31df02dee727125c7cc0d2535c"),
    ):
        item = read(root / ".downloads" / (name + ".json"))
        if (item["id"] != artifact_id or item["workflow_run"]["head_sha"] != SOURCE or
                item["workflow_run"]["id"] != 51619978853 or item["digest"] != "sha256:" + digest or
                sha256(root / ".downloads" / (name + ".zip")) != digest):
            raise ValueError("Original artifact identity/digest mismatch")
        with zipfile.ZipFile(root / ".downloads" / (name + ".zip")) as archive:
            for entry in archive.infolist():
                if entry.is_dir():
                    continue
                target = root / name / entry.filename
                if not target.resolve().is_relative_to((root / name).resolve()):
                    raise ValueError("Unsafe original artifact member")
                if target.read_bytes() != archive.read(entry):
                    raise ValueError("Extracted artifact differs from the original archive")
    kit = root / "android-stable-kit"
    names = []
    for line in (kit / "SHA256SUMS").read_text().splitlines():
        digest, name = line.split(None, 1)
        name = name.lstrip("* ")
        target = kit / name
        if not target.resolve().is_relative_to(kit.resolve()) or sha256(target) != digest or name in names:
            raise ValueError("Invalid or duplicate stable kit checksum entry")
        names.append(name)
    if len(names) != 14:
        raise ValueError("Incomplete stable kit")
    metadata = read(kit / "build-info.json")
    validate_originals(kit / "IELTS-EVO-0.2.0.apk",
                       root / "android-build/outputs/apk/androidTest/debug/app-debug-androidTest.apk", metadata)
    result = {"passed": True, "source_commit": SOURCE, "run": RUN, "checksum_entries": names,
              "apk_sha256": APK, "test_apk_sha256": TEST_APK}
    write_json(root / "original-verification.json", result)
    return result


def snapshot(root, name):
    directory = root / name
    actual = database_snapshot(directory)
    if actual != read(directory / "rows.json"):
        raise ValueError("Recorded rows differ from raw SQLite")
    for file, digest in read(directory / "SHA256SUMS.json").items():
        target = directory / file
        if not target.resolve().is_relative_to(directory.resolve()) or sha256(target) != digest:
            raise ValueError("Snapshot byte checksum mismatch")
    return actual


def exercise(root):
    report = read(root / "recovery-report.json")
    if (not report["passed"] or report["device_kind"] != "emulator" or report["device"]["sdk"] not in ("26", "37") or
            report["build"]["source_commit"] != SOURCE or report["build"]["apk_sha256"] != APK or
            report["build"]["test_apk_sha256"] != TEST_APK or
            report["guide_sha256"] != sha256(GUIDE) or report["guide_sha256_after"] != sha256(GUIDE)):
        raise ValueError("Failed, wrong-build or stale-guide exercise evidence")
    checks = report["scenarios"]
    names = [item["name"] for item in checks]
    required = {"seed-and-test-provider-export", "downloads-export", "different-local-seed",
                "preview-and-confirmation-cancel", "different-local-restore", "idempotent-restore", "fresh-install-restore",
                "export-faults", "restore-coordination", "transaction-failures", "restore-picker-empty-and-failures",
                "export-provider-failures", "dark-large-font-both-orientations",
                "unknown-operation-state", "unreadable-operation-record", "committed-cleanup-warning"}
    required.update("reject-" + name for name in ("wrong-package", "wrong-format", "wrong-database", "wrong-checksum",
                                                 "oversize-manifest", "oversize-payload", "truncated", "oversize-archive"))
    required.update(stage + suffix for stage in ("reading", "transaction", "committed")
                    for suffix in ("-seed", "-interruption", "-independent-restart"))
    if set(names) != required or len(names) != len(required) or not all(item["passed"] for item in checks):
        raise ValueError("Missing, duplicate or failed recovery scenarios")
    if not report["commands"] or not all(item["passed"] for item in report["commands"]):
        raise ValueError("Failed commands cannot be counted as passing evidence")
    for item in report["commands"]:
        log = root / "commands" / item["log"]
        if not log.resolve().is_relative_to((root / "commands").resolve()) or not log.is_file():
            raise ValueError("Missing raw command evidence")
    for name in ("downloads-export-verified", "different-local-restore", "idempotent-restore", "fresh-install-restore",
                 "unknown-operation-state", "unreadable-operation-record", "committed-cleanup-warning"):
        png_dimensions((root / "commands" / (name + ".png")).read_bytes())
    if not report.get("preparation", {}).get("passed") or not report.get("window", {}).get("passed"):
        raise ValueError("Missing emulator readiness evidence")
    tests = 0
    for item in checks:
        if item["kind"] == "instrumentation":
            log = (root / "commands" / item["log"]).read_text(encoding="utf-8")
            if not instrumentation_passed(log, item["tests"]):
                raise ValueError("Missing/failed/skipped raw instrumentation log")
            tests += item["tests"]
        if item["kind"] == "observed-process-termination":
            event = item["observation"]
            if not event["passed"] or not event["process_stopped"] or event["junit_pass"]:
                raise ValueError("Interruption was incorrectly reported as a passing test")
            stage = item["name"].removesuffix("-interruption")
            log = (root / ("restore-" + stage + "-interrupted.txt")).read_text(encoding="utf-8")
            if (event["checkpoint_observed"] != stage or not log.strip() or
                    "OK (" in log or "INSTRUMENTATION_STATUS_CODE: 0" in log):
                raise ValueError("Missing or incorrectly completed interruption log")
    source = snapshot(root, "source")
    verify_export(root / "stable-export.zip", source, report["build"])
    compare_snapshots(snapshot(root, "source-before-export"), source)
    local = snapshot(root, "different-local")
    if local["tables"] == source["tables"] or local["preferences_sha256"] == source["preferences_sha256"]:
        raise ValueError("Receiver data and display preferences must differ from the source")
    compare_snapshots(local, snapshot(root, "cancelled"))
    fresh = snapshot(root, "fresh-install")
    if any(value["rows"] for value in fresh["tables"].values()):
        raise ValueError("Fresh receiver was not empty")
    for name, preferences in (("different-local-restore", local["preferences_sha256"]),
                              ("idempotent-restore", local["preferences_sha256"]),
                              ("fresh-install-restore", fresh["preferences_sha256"])):
        expected = dict(source, preferences_sha256=preferences)
        compare_snapshots(expected, snapshot(root, name + "-database"))
        compare_snapshots(expected, snapshot(root, name + "-restart"))
    for item in checks:
        if item["name"].startswith("reject-"):
            compare_snapshots(dict(source, preferences_sha256=fresh["preferences_sha256"]), snapshot(root, item["name"]))
            file = root / "invalid-inputs" / (item["name"][7:] + ".zip")
            if sha256(file) != item["input_sha256"] or item["transferred_sha256"] != item["input_sha256"]:
                raise ValueError("Rejected input changed")
    warning = snapshot(root, "warning-baseline")
    for name in ("unknown-operation-state", "unreadable-operation-record"):
        compare_snapshots(warning, snapshot(root, name))
    expected = dict(source, preferences_sha256=warning["preferences_sha256"])
    compare_snapshots(expected, snapshot(root, "committed-cleanup-warning"))
    compare_snapshots(expected, snapshot(root, "cleanup-warning-restart"))
    result = {"passed": True, "guide_sha256": sha256(GUIDE), "api": report["device"]["sdk"],
              "scenarios": len(checks), "instrumentation_tests": tests, "observed_interruptions": 3,
              "apk_sha256": APK, "test_apk_sha256": TEST_APK, "source": snapshot_summary(source)}
    write_json(root / "independent-verification.json", result)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("originals", "exercise"))
    parser.add_argument("--root", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps((originals if args.mode == "originals" else exercise)(args.root), indent=2))


if __name__ == "__main__":
    main()
