#!/usr/bin/env python3
"""Package the tested internal candidate or stable APK after its required evidence passes."""
import argparse
import json
import re
from pathlib import Path
import shutil

from build_info import apk_integrity, sha256
from backup_compatibility import EXPORT_BASELINES, RESTORE_BASELINES, TABLE_CATEGORIES
from upgrade_support import PACKAGE, ROOM_IDENTITIES, baselines as all_baselines, validate_target, write_json

def baselines():
    """Keep the accepted P3 kit's seven original upgrade baselines frozen."""
    catalog = all_baselines()
    names = {"p1", "p2-04", "p2-05", "p2-beta2", "p3-beta3", "p3-beta4", "p3-beta5"}
    return dict(catalog, baselines={k: v for k, v in catalog["baselines"].items() if k in names})


DEVICE_COUNTS = {
    "android-device-26-baseline/phone": 76,
    "android-device-26-phone/adaptation": 6,
    "android-device-37.0-baseline/phone": 76,
    "android-device-37.0-baseline/large-font": 5,
    "android-device-37.0-baseline/tablet": 5,
    **{f"android-device-37.0-{name}/adaptation": 7 if name == "boundary" else 6
       for name in ("phone", "compact", "compact-large-font", "tablet", "tablet-large-font", "boundary")},
    **{f"android-device-37.0-{name}/adaptation": 7
       for name in ("physical-tablet", "physical-tablet-large-font")},
}


def archive_evidence(value, producer):
    manifest = value.get("manifest", {})
    tables = value.get("database", {}).get("tables", {})
    if (not value.get("passed") or not re.fullmatch(r"[0-9a-f]{64}", value.get("archive_sha256", "")) or
            not re.fullmatch(r"[0-9a-f]{64}", value.get("payload_sha256", "")) or
            manifest.get("payloadSha256") != value["payload_sha256"] or
            (manifest.get("applicationId"), manifest.get("versionName"), manifest.get("versionCode")) !=
            (PACKAGE, producer["version_name"], producer["version_code"]) or
            (manifest.get("format"), manifest.get("formatVersion"), manifest.get("databaseVersion")) != ("evo-learning-backup", 1, 2) or
            set(tables) != set(TABLE_CATEGORIES) or
            manifest.get("counts") != {category: tables[table]["rows"] for table, category in TABLE_CATEGORIES.items()}):
        raise ValueError("Missing or mismatched archive/source-database evidence")


def verified_compatibility(root, metadata):
    reports = {}
    for path in Path(root).rglob("backup-compatibility-report.json") if root is not None else []:
        report = json.loads(path.read_text(encoding="utf-8"))
        api = report.get("device", {}).get("sdk")
        receiver = report.get("receiver_baseline")
        key = (api, receiver)
        source = report.get("source_report", {})
        exported = report.get("source_export", {})
        archive_evidence(exported, metadata)
        if (api not in ("26", "37") or receiver not in RESTORE_BASELINES or key in reports or not report.get("passed") or
                report.get("device_kind") != "emulator" or report.get("direction") != "candidate-to-" + str(receiver) or
                report.get("source_build") != metadata or
                report.get("receiver_build") != baselines()["baselines"].get(receiver) or
                not source.get("passed") or source.get("build") != metadata or
                source.get("device", {}).get("sdk") != api or source.get("export") != exported or
                report.get("transferred_archive_sha256") != exported["archive_sha256"]):
            raise ValueError("Missing, duplicate, failed or mismatched reverse compatibility evidence")
        for commands, required in ((source.get("commands", []), {"initial-package", "export-in-candidate"}),
                                   (report.get("commands", []), {"initial-package", "seed-in-original-receiver", "readback-transferred-document"})):
            if not commands or not all(row["passed"] for row in commands) or not required.issubset({row["name"] for row in commands}):
                raise ValueError("Reverse compatibility requires successful executed original-application checks")
        before = report.get("before")
        cancelled = report.get("cancel_comparison", {})
        restored = report.get("restore_comparison", {})
        restarted = report.get("restart_comparison", {})
        expected = dict(exported["database"], preferences_sha256=(before or {}).get("preferences_sha256"))
        if (not before or before["tables"] == expected["tables"] or
                any(not result.get("passed") for result in (cancelled, restored, restarted)) or
                cancelled.get("before") != before or cancelled.get("after") != before or
                restored.get("before") != expected or restored.get("after") != expected or
                restarted.get("before") != expected or restarted.get("after") != expected):
            raise ValueError("Reverse compatibility must preserve cancelled data, restored columns and local preferences after restart")
        for export_key in ("restored_export", "restart_export"):
            actual = report.get(export_key, {})
            archive_evidence(actual, metadata)
            if actual != dict(exported, database=expected):
                raise ValueError("Reverse compatibility archive/database association differs")
        reports[key] = report
    if set(reports) != {(api, receiver) for api in ("26", "37") for receiver in RESTORE_BASELINES}:
        raise ValueError("Both API 26/37 original beta.4/beta.5 reverse compatibility reports are required")
    return [{"api": api, "direction": "candidate-to-" + receiver, "passed": True,
             "archive_sha256": reports[(api, receiver)]["source_export"]["archive_sha256"]}
            for api, receiver in sorted(reports)]


def verified_reports(upgrade_root, device_root, metadata, compatibility_root=None):
    upgrades = {}
    for path in Path(upgrade_root).rglob("upgrade-report.json"):
        report = json.loads(path.read_text(encoding="utf-8"))
        key = (report.get("device", {}).get("sdk"), report.get("baseline"))
        if key in upgrades or key not in {(api, name) for api in ("26", "37") for name in baselines()["baselines"]}:
            raise ValueError("Unexpected or duplicate upgrade report")
        if (not report.get("passed") or report.get("device_kind") != "emulator" or
                report.get("target_build") != metadata or
                report.get("baseline_build") != baselines()["baselines"][key[1]] or
                not report.get("comparison", {}).get("passed") or not report.get("restart_comparison", {}).get("passed")):
            raise ValueError("Missing, failed or mismatched upgrade evidence")
        commands = report.get("commands", [])
        required = {"seed-in-original-app", "verify-repositories", "verify-restart", "reopen-in-ui",
                    "export-upgraded-data", "replace-upgraded-data", "restore-upgraded-export", "restart-upgraded-restore"}
        exported = report.get("roundtrip_export", {})
        archive_evidence(exported, metadata)
        expected = report["comparison"]["after"]
        empty = report.get("roundtrip_empty", {})
        if (exported["database"] != expected or set(empty.get("tables", {})) != set(TABLE_CATEGORIES) or
                any(value["rows"] != 0 for value in empty["tables"].values()) or
                empty.get("preferences_sha256") != expected["preferences_sha256"] or
                any(not report.get(name, {}).get("passed") or report[name].get("before") != expected or
                    report[name].get("after") != expected for name in ("roundtrip_comparison", "roundtrip_restart"))):
            raise ValueError("Every upgrade requires actual export, empty replacement, restoration and restart comparisons")
        if key[1] in EXPORT_BASELINES:
            required |= {"export-in-original-app", "restore-original-export", "restart-original-restore"}
            original = report.get("original_export", {})
            restored = report.get("original_backup_payload", {})
            archive_evidence(original, report["baseline_build"])
            archive_evidence(restored, report["baseline_build"])
            if (not report.get("original_backup_restart", {}).get("passed") or
                    not report.get("original_backup_comparison", {}).get("passed") or
                    original["archive_sha256"] != restored["archive_sha256"] or
                    original["database"]["tables"] != restored["database"]["tables"] or
                    report["original_backup_comparison"].get("after") != restored["database"] or
                    report["original_backup_restart"].get("before") != restored["database"] or
                    report["original_backup_restart"].get("after") != restored["database"]):
                raise ValueError("Original backup export restoration and restart evidence is required")
        if not commands or not all(item["passed"] for item in commands) or not required.issubset({item["name"] for item in commands}):
            raise ValueError("Upgrade report has failed or missing executed checks")
        upgrades[key] = report
    if len(upgrades) != 2 * len(baselines()["baselines"]):
        raise ValueError(f"All {2 * len(baselines()['baselines'])} passing API/baseline upgrade reports are required")
    devices = {}
    for path in Path(device_root).rglob("device-report.json"):
        relative = path.relative_to(device_root).as_posix()
        # Artifacts are uploaded from device-reports/, whose parent structure
        # may be retained when emulator.log is included in the same artifact.
        key = relative.removesuffix("/device-report.json").replace("/device-reports/", "/")
        if key in devices or key not in DEVICE_COUNTS:
            raise ValueError("Unexpected or duplicate device profile: " + key)
        report = json.loads(path.read_text(encoding="utf-8"))
        checks = report.get("checks", [])
        tests = [check for check in checks if "expected_tests" in check]
        if key.endswith("baseline/phone"):
            for stage in ("reading", "transaction", "committed"):
                interrupted = [check for check in checks if check.get("name") == f"restore-{stage}-interruption"]
                restarted = [check for check in tests if check.get("name") == f"restore-{stage}-restart"]
                if (len(interrupted) != 1 or interrupted[0].get("checkpoint_observed") != stage or
                        not interrupted[0].get("process_stopped") or not interrupted[0].get("intentionally_interrupted") or
                        interrupted[0].get("junit_pass") is not False or len(restarted) != 1 or
                        restarted[0].get("expected_tests") != 1):
                    raise ValueError("Observed process interruption and independent restart checks are required")
        if (not report.get("passed") or report.get("device_kind") != "emulator" or report.get("build") != metadata or
                not checks or not all(check["passed"] for check in checks) or
                sum(check["expected_tests"] for check in tests) != DEVICE_COUNTS[key] or
                any(check["completed_tests"] != check["expected_tests"] or check["reported_tests"] != [check["expected_tests"]] for check in tests)):
            raise ValueError("Missing, failed, skipped or mismatched device evidence: " + key)
        devices[key] = DEVICE_COUNTS[key]
    if set(devices) != set(DEVICE_COUNTS):
        raise ValueError(f"The complete {sum(DEVICE_COUNTS.values())}-execution device matrix is required")
    compatibility = verified_compatibility(compatibility_root, metadata)
    return {"source_commit": metadata["source_commit"], "ci_run": metadata["ci_run"],
            "run_attempt": metadata["run_attempt"], "device_executions": sum(devices.values()), "devices": devices,
            "upgrade_paths": [{"api": api, "baseline": name, "passed": True} for api, name in sorted(upgrades)],
            "backup_compatibility": compatibility,
            "physical_upgrade": "pending physical verification; this candidate is not the stable distribution",
            "integration_acceptance": "pending separately authorized merge and main verification"}


PHYSICAL_CHECKS = {
    "export_matches_stopped_database", "export_preserved_every_column_and_preferences",
    "preserving_candidate_update", "candidate_update_restart", "preview_source_and_four_backup_local_counts",
    "preview_both_orientations", "cancel_after_confirmation_preserved_every_column_and_preferences",
    "confirmed_same_source_restore", "restore_preserved_every_column_and_preferences",
    "restore_restart_preserved_every_column_and_preferences",
    *{f"{orientation}-{category}-reopened" for orientation in ("portrait", "landscape")
      for category in ("draft", "history", "annotations")},
}
PHYSICAL_COMPARISONS = {"export", "upgrade", "upgrade_restart", "cancel", "restore", "restore_restart"}


def verified_physical(path, metadata):
    """Bind sanitized physical evidence to APK bytes, including documentation-only rebuilds."""
    if path is None or not Path(path).is_file():
        raise ValueError("Stable distribution requires a passing physical evidence file")
    report = json.loads(Path(path).read_text(encoding="utf-8"))
    build, baseline = report.get("build", {}), report.get("baseline", {})
    identity = ("apk_sha256", "package", "version_name", "version_code", "certificate_sha256", "reading_pack_sha256")
    if (report.get("passed") is not True or report.get("device_kind") != "physical" or
            report.get("model") != "HONOR ELN-W09" or report.get("api") != "33" or
            any(build.get(key) != metadata.get(key) or metadata.get(key) is None for key in identity) or
            not re.fullmatch(r"[0-9a-f]{40}", build.get("source_commit", "")) or
            not re.fullmatch(r"https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/\d+", build.get("ci_run", "")) or
            baseline.get("package") != PACKAGE or baseline.get("certificate_sha256") != metadata["certificate_sha256"] or
            not isinstance(baseline.get("version_code"), int) or not 0 < baseline["version_code"] < metadata["version_code"] or
            not re.fullmatch(r"[0-9a-f]{64}", baseline.get("apk_sha256", ""))):
        raise ValueError("Physical evidence does not identify the exact stable APK and preserving upgrade")
    original = [value for value in baselines()["baselines"].values()
                if value["apk_sha256"] == baseline["apk_sha256"]]
    if len(original) != 1 or any(baseline.get(key) != original[0][key]
                                 for key in ("source_commit", "version_name", "version_code")):
        raise ValueError("Physical baseline must identify a pinned independently accepted original APK")
    before = report.get("stopped_baseline", {})
    tables = before.get("tables", {})
    if (before.get("room_version") != 2 or before.get("room_identity_hash") != ROOM_IDENTITIES[2] or
            set(tables) != set(TABLE_CATEGORIES) or
            not re.fullmatch(r"[0-9a-f]{64}", before.get("preferences_sha256", "")) or
            any(not isinstance(value.get("rows"), int) or value["rows"] < 1 or
                not re.fullmatch(r"[0-9a-f]{64}", value.get("sha256", "")) for value in tables.values())):
        raise ValueError("Physical evidence requires populated four-table snapshots and local preferences")
    backup = report.get("backup", {})
    archive_evidence(backup, baseline)
    if backup["database"] != before:
        raise ValueError("Physical backup differs from the stopped baseline")
    comparisons, checks = report.get("comparisons", {}), report.get("checks", {})
    if (set(comparisons) != PHYSICAL_COMPARISONS or set(checks) != PHYSICAL_CHECKS or
            any(value is not True for value in checks.values()) or
            any(value.get("passed") is not True or value.get("before") != before or value.get("after") != before
                for value in comparisons.values())):
        raise ValueError("Physical upgrade, cancellation, restore, restart or orientation evidence is incomplete")
    return {"passed": True, "report_sha256": sha256(path), "apk_sha256": metadata["apk_sha256"],
            "model": report["model"], "api": report["api"], "checks": len(checks),
            "tested_source": build["source_commit"], "tested_ci_run": build["ci_run"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("apk", "build-info", "upgrade-reports", "device-reports", "compatibility-reports", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--expected-version-name", required=True)
    parser.add_argument("--expected-version-code", type=int, required=True)
    parser.add_argument("--release-notes", type=Path, required=True)
    parser.add_argument("--upgrade-guide", type=Path, required=True)
    parser.add_argument("--channel", choices=("beta", "stable"), default="beta")
    parser.add_argument("--physical-report", type=Path)
    args = parser.parse_args()
    metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
    validate_target(args.apk, metadata, max(value["version_code"] for value in baselines()["baselines"].values()))
    if metadata["version_name"] != args.expected_version_name or metadata["version_code"] != args.expected_version_code:
        raise ValueError("This kit must identify the explicitly approved version")
    if not args.release_notes.is_file() or not args.upgrade_guide.is_file():
        raise ValueError("Current release notes and upgrade guide are required")
    integrity = apk_integrity(args.apk)
    if any(metadata.get(key) != value for key, value in integrity.items()):
        raise ValueError("Packaged asset evidence differs from build metadata")
    validation = verified_reports(args.upgrade_reports, args.device_reports, metadata, args.compatibility_reports)
    validation["channel"] = args.channel
    if args.channel == "stable":
        validation["physical_upgrade"] = verified_physical(args.physical_report, metadata)
    args.output.mkdir(parents=True, exist_ok=False)
    scripts = Path(__file__).resolve().parent
    shutil.copyfile(args.apk, args.output / f"IELTS-EVO-{metadata['version_name']}.apk")
    shutil.copyfile(args.build_info, args.output / "build-info.json")
    for name in ("build_info.py", "upgrade_support.py", "upgrade-baselines.json", "collect_upgrade_evidence.py",
                 "collect_physical_evidence.py", "run_device_checks.py", "verify_physical_upgrade_ui.py"):
        shutil.copyfile(scripts / name, args.output / name)
    shutil.copyfile(args.release_notes, args.output / "RELEASE_NOTES.md")
    shutil.copyfile(args.upgrade_guide, args.output / "UPGRADE.md")
    if args.channel == "stable":
        shutil.copyfile(args.physical_report, args.output / "physical-verification.json")
    write_json(args.output / "validation.json", validation)
    (args.output / "README.md").write_text(
        f"# IELTS EVO internal reading {'stable release' if args.channel == 'stable' else 'validation candidate'}\n\n"
        f"Version: {metadata['version_name']} ({metadata['version_code']})\n\n"
        f"Tested source: `{metadata['source_commit']}`\n\nCI: {metadata['ci_run']}\n\n"
        "Read RELEASE_NOTES.md and UPGRADE.md before updating. Verify SHA256SUMS. "
        "This package uses the existing authorized internal preview certificate. "
        "The application APK is the exact tested APK; it is not rebuilt during packaging.\n\n"
        f"validation.json identifies the {sum(DEVICE_COUNTS.values())} required device executions, "
        f"{len(validation['upgrade_paths'])} real APK upgrade paths and {len(validation['backup_compatibility'])} reverse compatibility paths. "
        + ("The included physical evidence is bound to this exact application APK. " if args.channel == "stable" else
         "Physical-device verification is pending; this candidate is not the stable distribution. ") +
        "Main integration acceptance requires a separately authorized merge and fresh verification. "
        "The included run_device_checks.py is a Python dependency; never run its clearing tests on a physical device.\n\n"
        "Actions artifacts are retained for 90 days. Keep a local copy for later verification. "
        "No private signing key or instrumentation APK is included.\n", encoding="utf-8")
    (args.output / "SHA256SUMS").write_text("".join(f"{sha256(path)}  {path.name}\n" for path in sorted(args.output.iterdir())), encoding="utf-8")
    print("Packaged verified " + args.channel + ": " + str(args.output))


if __name__ == "__main__":
    main()
