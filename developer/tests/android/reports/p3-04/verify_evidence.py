#!/usr/bin/env python3
"""Recheck downloaded P3-04 raw artifacts and the exact stable distribution; requires gh, JDK and Android build-tools 37."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import re
from pathlib import Path
import subprocess
import sys
import xml.etree.ElementTree as ET
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from backup_compatibility import EXPORT_BASELINES, RESTORE_BASELINES, verify_export
from build_info import apk_integrity, sha256
from create_beta_kit import DEVICE_COUNTS, verified_physical, verified_reports
from run_device_checks import instrumentation_passed
from upgrade_support import (baselines, compare_snapshots, database_snapshot,
                             snapshot_summary, validate_target, write_json)

REPO = "k-undurkhaan-2/EVO-in-Android"


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def gh(*args):
    return subprocess.check_output(["gh", *args], encoding="utf-8")


def positive_int(value):
    try:
        number = int(value)
    except (TypeError, ValueError):
        raise argparse.ArgumentTypeError("Expected a positive integer") from None
    if number <= 0:
        raise argparse.ArgumentTypeError("Expected a positive integer")
    return number


def verify_python_tests(build_log, expected):
    counts = [int(value) for value in re.findall(r"Ran (\d+) tests", build_log)]
    if counts != [expected]:
        raise ValueError(f"Expected exactly {expected} Python tests; observed {counts}")
    if "Reading pack verified: 12 passages, 160 questions" not in build_log:
        raise ValueError("Reading content verification is missing")
    return counts[0]


def snapshot(path):
    actual = database_snapshot(path)
    assert actual == read(path / "rows.json"), f"Stored rows differ from SQLite: {path}"
    for name, digest in read(path / "SHA256SUMS.json").items():
        assert sha256(path / name) == digest, f"Snapshot bytes changed: {path / name}"
    return actual


def instrument_logs(root, report, names):
    for name in names:
        entries = [row for row in report["commands"] if row["name"] == name]
        assert len(entries) == 1 and entries[0]["passed"]
        assert instrumentation_passed((root / "logs" / entries[0]["log"]).read_text(encoding="utf-8"), 1)


def baseline_archive(path, name):
    spec = baselines()["baselines"][name]
    assert read(path / "baseline.json") == dict(spec, baseline=name)
    archive = path / "original-artifact.zip"
    assert sha256(archive) == spec["artifact_sha256"]
    with zipfile.ZipFile(archive) as source:
        for member, key in (("outputs/apk/debug/app-debug.apk", "apk_sha256"),
                            ("outputs/apk/androidTest/debug/app-debug-androidTest.apk", "test_apk_sha256")):
            assert hashlib.sha256(source.read(member)).hexdigest() == spec[key]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, required=True, help="download_evidence.py output with retained original archives")
    parser.add_argument("--run", type=int, required=True)
    parser.add_argument("--lifecycle-run", type=int, required=True)
    parser.add_argument("--source", required=True, help="Exact full candidate source commit")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--channel", choices=("beta", "stable"), default="stable")
    parser.add_argument("--expected-python-tests", type=positive_int, default=88,
                        help="Exact test inventory for the tested source (historical P3-04 default: 88)")
    args = parser.parse_args()
    root = args.artifacts
    run = json.loads(gh("run", "view", str(args.run), "--repo", REPO, "--json", "status,conclusion,headSha,attempt,event,jobs,url,createdAt"))
    assert (run["headSha"], run["status"], run["conclusion"], run["event"]) == (args.source, "completed", "success", "workflow_dispatch")
    expected_jobs = {"build", "package"}
    expected_jobs |= {f"backup-compatibility ({api}, {receiver})" for api in ("26", "37.0") for receiver in RESTORE_BASELINES}
    expected_jobs |= {f"upgrade ({api}, {name})" for api in ("26", "37.0") for name in baselines()["baselines"]}
    expected_jobs |= {"device (" + key.split("/")[0].removeprefix("android-device-").replace("-", ", ", 1) + ")" for key in DEVICE_COUNTS}
    assert len(run["jobs"]) == len(expected_jobs) and {job["name"] for job in run["jobs"]} == expected_jobs
    assert all(job["conclusion"] == "success" for job in run["jobs"])
    build, kit = root / "android-build", root / ("android-stable-kit" if args.channel == "stable" else "android-beta-kit")
    metadata = read(build / "reports/build-info.json")
    assert metadata == read(kit / "build-info.json")
    assert metadata["source_commit"] == args.source and metadata["ci_run"] == run["url"]
    build_attempt = int(metadata["run_attempt"])
    assert 1 <= build_attempt <= run["attempt"]
    # GitHub copies successful jobs into a rerun's job listing with new IDs.
    # Resolve the actual build attempt recorded in the immutable artifact.
    attempt_jobs = json.loads(gh("api", f"repos/{REPO}/actions/runs/{args.run}/attempts/{build_attempt}/jobs?per_page=100"))["jobs"]
    builds = [job for job in attempt_jobs if job["name"] == "build"]
    assert len(builds) == 1
    build_job = builds[0]
    assert (build_job["run_id"], build_job["run_attempt"], build_job["head_sha"], build_job["conclusion"]) == (
        args.run, build_attempt, args.source, "success")
    assert (metadata["version_name"], metadata["version_code"]) == ("0.2.0", 7)
    app = build / "outputs/apk/debug/app-debug.apk"
    test = build / "outputs/apk/androidTest/debug/app-debug-androidTest.apk"
    validate_target(app, metadata, 6, test)
    assert all(metadata[key] == value for key, value in apk_integrity(app).items())
    assert sha256(kit / "IELTS-EVO-0.2.0.apk") == sha256(app)
    entries = []
    for line in (kit / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
        digest, name = line.split("  ", 1)
        assert (kit / name).resolve().parent == kit.resolve() and sha256(kit / name) == digest
        entries.append(name)
    assert len(entries) == len(set(entries)) and set(entries) | {"SHA256SUMS"} == {p.name for p in kit.iterdir()}
    validation = verified_reports(root, root, metadata, root)
    validation["channel"] = args.channel
    if args.channel == "stable":
        physical = kit / "physical-verification.json"
        assert sha256(physical) == sha256(Path(__file__).parent / "physical/verification.json")
        validation["physical_upgrade"] = verified_physical(physical, metadata)
        tested = read(physical)["build"]
        physical_run = json.loads(gh("run", "view", tested["ci_run"].rsplit("/", 1)[1], "--repo", REPO,
                                     "--json", "status,conclusion,headSha,event"))
        assert (physical_run["headSha"], physical_run["status"], physical_run["conclusion"], physical_run["event"]) == (
            tested["source_commit"], "completed", "success", "workflow_dispatch")
    assert validation == read(kit / "validation.json")
    totals = dict.fromkeys(("tests", "failures", "errors", "skipped"), 0)
    for path in (build / "test-results/testDebugUnitTest").glob("TEST-*.xml"):
        suite = ET.parse(path).getroot()
        for key in totals:
            totals[key] += int(suite.get(key, 0))
    assert totals == {"tests": 39, "failures": 0, "errors": 0, "skipped": 0}
    lint = ET.parse(build / "reports/lint-results-debug.xml").getroot()
    lint_counts = {name: sum(issue.get("severity") in levels for issue in lint.findall("issue"))
                   for name, levels in (("errors", ("Error", "Fatal")), ("warnings", ("Warning",)))}
    assert lint_counts["errors"] == 0
    build_log = gh("api", f"repos/{REPO}/actions/jobs/{build_job['id']}/logs")
    python_tests = verify_python_tests(build_log, args.expected_python_tests)
    lifecycle = json.loads(gh("run", "view", str(args.lifecycle_run), "--repo", REPO,
                             "--json", "status,conclusion,headSha,jobs,url"))
    assert (lifecycle["headSha"], lifecycle["status"], lifecycle["conclusion"]) == (args.source, "completed", "success")
    lifecycle_job = next(job for job in lifecycle["jobs"] if job["name"] == "lifecycle-tests")
    assert "Ran 44 tests" in gh("api", f"repos/{REPO}/actions/jobs/{lifecycle_job['databaseId']}/logs")
    device_tests, interruptions = 0, []
    for path in root.rglob("device-report.json"):
        report = read(path)
        for check in report["checks"]:
            if "expected_tests" in check:
                assert instrumentation_passed((path.parent / (check["name"] + ".txt")).read_text(encoding="utf-8"), check["expected_tests"])
                device_tests += check["expected_tests"]
            if check.get("intentionally_interrupted"):
                assert check["junit_pass"] is False and check["process_stopped"]
                interruptions.append({"api": report["device"]["sdk"], "checkpoint": check["checkpoint_observed"], "passed": True})
    assert device_tests == sum(DEVICE_COUNTS.values()) and len(interruptions) == 6
    upgraded, forwards, reverse = [], [], []
    for path in sorted(root.rglob("upgrade-report.json")):
        report, folder = read(path), path.parent
        name, api = report["baseline"], report["device"]["sdk"]
        baseline_archive(folder.parent / "baseline", name)
        assert sha256(folder / "logs/installed.apk") == metadata["apk_sha256"]
        states = {label: snapshot(folder / label) for label in ("before", "after", "restart", "roundtrip-export-source", "roundtrip-empty", "roundtrip-restored", "roundtrip-restart", "after-ui")}
        assert compare_snapshots(states["before"], states["after"]) == report["comparison"]
        assert compare_snapshots(states["before"], states["restart"]) == report["restart_comparison"]
        for label in ("roundtrip-export-source", "roundtrip-restored", "roundtrip-restart"):
            compare_snapshots(states["after"], states[label])
        assert not any(table["rows"] for table in states["roundtrip-empty"]["tables"].values())
        assert states["roundtrip-empty"]["preferences_sha256"] == states["after"]["preferences_sha256"]
        archive = folder / "upgraded-export.zip"
        assert verify_export(archive, states["roundtrip-export-source"], metadata) == report["roundtrip_export"]
        for label in ("roundtrip-restored", "roundtrip-restart"):
            verify_export(archive, states[label], metadata)
        instrument_logs(folder, report, ("seed-in-original-app", "verify-repositories", "verify-restart", "export-upgraded-data", "replace-upgraded-data", "restore-upgraded-export", "restart-upgraded-restore", "reopen-in-ui"))
        upgraded.append({"baseline": name, "api": api, "passed": True, "backup_sha256": sha256(archive), "tables": snapshot_summary(states["after"])["tables"]})
        if name in EXPORT_BASELINES:
            source = snapshot(folder / "original-export-source")
            restored = snapshot(folder / "restored-original-backup")
            restarted = snapshot(folder / "restored-original-backup-restart")
            archive = folder / "original-export.zip"
            expected = dict(source, preferences_sha256=states["after-ui"]["preferences_sha256"])
            compare_snapshots(expected, restored)
            compare_snapshots(expected, restarted)
            for state in (source, restored, restarted):
                verify_export(archive, state, report["baseline_build"])
            instrument_logs(folder, report, ("export-in-original-app", "restore-original-export", "restart-original-restore"))
            forwards.append({"source": name, "target": "p3-stable", "api": api, "passed": True, "backup_sha256": sha256(archive)})
    for path in sorted(root.rglob("backup-compatibility-report.json")):
        report, folder = read(path), path.parent
        receiver = report["receiver_baseline"]
        baseline_archive(folder.parent.parent / "baseline", receiver)
        source_dir = folder.parent / "source"
        assert sha256(source_dir / "logs/installed.apk") == metadata["apk_sha256"]
        assert sha256(folder / "logs/installed.apk") == baselines()["baselines"][receiver]["apk_sha256"]
        source = snapshot(source_dir / "database")
        before = snapshot(folder / "before")
        archive = source_dir / "candidate-export.zip"
        compare_snapshots(before, snapshot(folder / "cancelled"))
        assert before["tables"] != source["tables"] and before["preferences_sha256"] != source["preferences_sha256"]
        for state in (source, snapshot(folder / "restored"), snapshot(folder / "restart")):
            verify_export(archive, state, metadata)
        expected = dict(source, preferences_sha256=before["preferences_sha256"])
        compare_snapshots(expected, snapshot(folder / "restored"))
        compare_snapshots(expected, snapshot(folder / "restart"))
        transferred = [row for row in report["commands"] if row["name"] == "readback-transferred-document"]
        assert len(transferred) == 1 and (folder / "logs" / transferred[0]["log"]).read_bytes() == archive.read_bytes()
        instrument_logs(source_dir, read(source_dir / "source-report.json"), ("export-in-candidate",))
        instrument_logs(folder, report, ("seed-in-original-receiver",))
        reverse.append({"source": "p3-stable", "target": receiver, "api": report["device"]["sdk"], "passed": True, "backup_sha256": sha256(archive)})
    assert (len(upgraded), len(forwards), len(reverse)) == (14, 6, 4)
    artifacts = json.loads(gh("api", f"repos/{REPO}/actions/runs/{args.run}/artifacts?per_page=100"))["artifacts"]
    latest = {}
    for artifact in artifacts:
        name = artifact["name"]
        if name not in latest or (artifact["created_at"], artifact["id"]) > (latest[name]["created_at"], latest[name]["id"]):
            latest[name] = artifact
    for artifact in artifacts:
        assert not artifact["expired"]
        historical = artifact["id"] != latest[artifact["name"]]["id"]
        archive = root / ".downloads" / (f"history/{artifact['id']}-{artifact['name']}.zip" if historical else artifact["name"] + ".zip")
        assert artifact["digest"] == "sha256:" + sha256(archive)
        # Preserve failed-attempt archives without mixing them into the passing matrix.
        if not historical:
            with zipfile.ZipFile(archive) as distribution:
                for item in distribution.infolist():
                    if not item.is_dir():
                        extracted = root / artifact["name"] / item.filename
                        assert extracted.resolve().is_relative_to((root / artifact["name"]).resolve())
                        assert hashlib.sha256(distribution.read(item)).hexdigest() == sha256(extracted)
        # GitHub anchors artifact expiry to workflow creation, including time
        # spent queued/building before the individual artifact was uploaded.
        assert (datetime.fromisoformat(artifact["expires_at"].replace("Z", "+00:00")) - datetime.fromisoformat(run["createdAt"].replace("Z", "+00:00"))).total_seconds() >= 90 * 86400
    result = {"passed": True, "recorded_at": datetime.now(timezone.utc).isoformat(), "build": metadata,
              "build_job": build_job["html_url"], "workflow_attempt": run["attempt"],
              "trusted_run": run["url"], "jobs": [{key: job[key] for key in ("name", "conclusion", "url")} for job in run["jobs"]],
              "reading_passages": 12, "reading_questions": 160, "android_python_tests": python_tests,
              "lifecycle_tests": 44, "lifecycle_run": lifecycle["url"],
              "jvm": totals, "lint": lint_counts, "device_executions": device_tests, "devices": validation["devices"],
              "process_interruptions": interruptions, "upgrade_roundtrips": upgraded,
              "forward_file_compatibility": forwards, "reverse_file_compatibility": reverse,
              "kit_entries_verified": len(entries), "original_baselines": baselines()["baselines"],
              "artifact_retention_days": 90, "retention_reference": run["createdAt"],
              "artifacts": [{key: artifact[key] for key in ("name", "id", "digest", "size_in_bytes", "created_at", "expires_at")} for artifact in artifacts],
              "channel": args.channel, "physical": validation["physical_upgrade"],
              "scope": "Review submission only; merge and independent main/Source-to-Base acceptance remain separate."}
    write_json(args.output, result)
    print(json.dumps({"passed": True, "output": str(args.output), "device_executions": device_tests,
                      "upgrades": len(upgraded), "forward_files": len(forwards), "reverse_files": len(reverse)}))


if __name__ == "__main__":
    main()
