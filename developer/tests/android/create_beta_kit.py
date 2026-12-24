#!/usr/bin/env python3
"""Package a trusted beta only after every required device and upgrade report passes."""
import argparse
import json
from pathlib import Path
import shutil

from build_info import apk_integrity, sha256
from upgrade_support import baselines, validate_target, write_json

DEVICE_COUNTS = {
    "android-device-26-baseline/phone": 73,
    "android-device-26-phone/adaptation": 6,
    "android-device-37.0-baseline/phone": 73,
    "android-device-37.0-baseline/large-font": 5,
    "android-device-37.0-baseline/tablet": 5,
    **{f"android-device-37.0-{name}/adaptation": 7 if name == "boundary" else 6
       for name in ("phone", "compact", "compact-large-font", "tablet", "tablet-large-font", "boundary")},
    **{f"android-device-37.0-{name}/adaptation": 7
       for name in ("physical-tablet", "physical-tablet-large-font")},
}


def verified_reports(upgrade_root, device_root, metadata):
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
        required = {"seed-in-original-app", "verify-repositories", "verify-restart", "reopen-in-ui"}
        if key[1] == "p3-beta3":
            required |= {"export-in-original-beta3", "restore-original-beta3-export", "restart-original-beta3-restore"}
            if not report.get("original_backup_restart", {}).get("passed"):
                raise ValueError("Original beta.3 export restoration and restart evidence is required")
        if not commands or not all(item["passed"] for item in commands) or not required.issubset({item["name"] for item in commands}):
            raise ValueError("Upgrade report has failed or missing executed checks")
        upgrades[key] = report
    if len(upgrades) != 2 * len(baselines()["baselines"]):
        raise ValueError("All ten passing API/baseline upgrade reports are required")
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
    return {"source_commit": metadata["source_commit"], "ci_run": metadata["ci_run"],
            "run_attempt": metadata["run_attempt"], "device_executions": sum(devices.values()), "devices": devices,
            "upgrade_paths": [{"api": api, "baseline": name, "passed": True} for api, name in sorted(upgrades)],
            "physical_upgrade": "pending separate device-bound evidence",
            "integration_acceptance": "pending separately authorized merge and main verification"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("apk", "build-info", "upgrade-reports", "device-reports", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--expected-version-name", required=True)
    parser.add_argument("--expected-version-code", type=int, required=True)
    parser.add_argument("--release-notes", type=Path, required=True)
    parser.add_argument("--upgrade-guide", type=Path, required=True)
    args = parser.parse_args()
    metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
    validate_target(args.apk, metadata, max(value["version_code"] for value in baselines()["baselines"].values()))
    if metadata["version_name"] != args.expected_version_name or metadata["version_code"] != args.expected_version_code:
        raise ValueError("This kit must identify the explicitly approved beta version")
    if not args.release_notes.is_file() or not args.upgrade_guide.is_file():
        raise ValueError("Current release notes and upgrade guide are required")
    integrity = apk_integrity(args.apk)
    if any(metadata.get(key) != value for key, value in integrity.items()):
        raise ValueError("Packaged asset evidence differs from build metadata")
    validation = verified_reports(args.upgrade_reports, args.device_reports, metadata)
    args.output.mkdir(parents=True, exist_ok=False)
    scripts = Path(__file__).resolve().parent
    shutil.copyfile(args.apk, args.output / f"IELTS-EVO-{metadata['version_name']}.apk")
    shutil.copyfile(args.build_info, args.output / "build-info.json")
    for name in ("build_info.py", "upgrade_support.py", "upgrade-baselines.json", "collect_upgrade_evidence.py",
                 "collect_physical_evidence.py", "run_device_checks.py", "verify_physical_upgrade_ui.py"):
        shutil.copyfile(scripts / name, args.output / name)
    shutil.copyfile(args.release_notes, args.output / "RELEASE_NOTES.md")
    shutil.copyfile(args.upgrade_guide, args.output / "UPGRADE.md")
    write_json(args.output / "validation.json", validation)
    (args.output / "README.md").write_text(
        "# IELTS EVO internal reading beta\n\n"
        f"Version: {metadata['version_name']} ({metadata['version_code']})\n\n"
        f"Tested source: `{metadata['source_commit']}`\n\nCI: {metadata['ci_run']}\n\n"
        "Read RELEASE_NOTES.md and UPGRADE.md before updating. Verify SHA256SUMS. "
        "This package uses the existing authorized internal preview certificate. "
        "The application APK is the exact tested APK; it is not rebuilt during packaging.\n\n"
        f"validation.json identifies the {sum(DEVICE_COUNTS.values())} required device executions and ten real APK upgrade paths. "
        "Physical-device and main integration acceptance are recorded separately. "
        "The included run_device_checks.py is a Python dependency; never run its clearing tests on a physical device.\n\n"
        "Actions artifacts are retained for 90 days. Keep a local copy for later verification. "
        "No private signing key or instrumentation APK is included.\n", encoding="utf-8")
    (args.output / "SHA256SUMS").write_text("".join(f"{sha256(path)}  {path.name}\n" for path in sorted(args.output.iterdir())), encoding="utf-8")
    print("Packaged verified beta: " + str(args.output))


if __name__ == "__main__":
    main()
