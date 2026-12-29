#!/usr/bin/env python3
"""Write traceability metadata for the exact application and test APKs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import zipfile

PACKAGE = "org.ielts.evo.android.debug"
PREVIEW_CERTIFICATE = "6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f"


def build_tool(name):
    suffix = ".bat" if name == "apksigner" else ".exe"
    return Path(os.environ["ANDROID_HOME"]) / "build-tools" / "37.0.0" / (name + suffix if os.name == "nt" else name)


def sha256(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def certificate(apk, signer=None):
    if signer is None:
        signer = build_tool("apksigner")
    result = subprocess.run([str(signer), "verify", "--print-certs", str(apk)],
                            capture_output=True, text=True, timeout=60)
    if result.returncode:
        raise RuntimeError("APK signature verification failed: " + result.stdout + result.stderr)
    fingerprints = {value.lower() for value in re.findall(
        r"^(?:Signer #\d+|V\d(?:\.\d+)? Signer):? certificate SHA-256 digest: ([0-9a-fA-F]{64})\s*$",
        result.stdout, re.MULTILINE)}
    if len(fingerprints) != 1:
        raise RuntimeError("Expected exactly one verified APK signer")
    return fingerprints.pop()


def apk_manifest(apk, aapt=None):
    result = subprocess.run([str(aapt or build_tool("aapt2")), "dump", "badging", str(apk)],
                            capture_output=True, text=True, encoding="utf-8", timeout=60, check=True)
    package = re.search(r"^package: name='([^']+)' versionCode='(\d*)' versionName='([^']*)'", result.stdout, re.MULTILINE)
    minimum = re.search(r"^(?:minSdkVersion|sdkVersion):'(\d+)'", result.stdout, re.MULTILINE)
    target = re.search(r"^targetSdkVersion:'(\d+)'", result.stdout, re.MULTILINE)
    if not package or not minimum or not target:
        raise ValueError("APK manifest is missing package or numeric SDK information")
    return {"package": package[1], "version_code": int(package[2]) if package[2] else None,
            "version_name": package[3] or None, "min_sdk": int(minimum[1]), "target_sdk": int(target[1]),
            "permissions": sorted(re.findall(r"^uses-permission(?:-sdk-\d+)?: name='([^']+)'", result.stdout, re.MULTILINE))}


def apk_integrity(apk, assets=None):
    """Verify packaged application assets, including absence of test-only fixtures."""
    assets = assets or Path(__file__).resolve().parents[3] / "apps/android/app/src/main/assets"
    expected = {"assets/" + path.relative_to(assets).as_posix(): path.read_bytes()
                for path in Path(assets).rglob("*") if path.is_file()}
    with zipfile.ZipFile(apk) as archive:
        actual = {name: archive.read(name) for name in archive.namelist()
                  if name.startswith("assets/") and not name.endswith("/")}
    if actual != expected:
        raise ValueError("Packaged assets differ from application assets or contain unexpected fixtures")
    return {"reading_pack_sha256": hashlib.sha256(actual["assets/reading/pack.json"]).hexdigest(),
            "reading_sets_sha256": hashlib.sha256(actual["assets/reading/sets.json"]).hexdigest(),
            "dictionary_sha256": hashlib.sha256(actual["assets/dictionary/ecdict.db.gz"]).hexdigest(),
            "dictionary_inventory_sha256": hashlib.sha256(actual["assets/dictionary/inventory.json"]).hexdigest(),
            "room_version": 5, "backup_format_version": 4, "application_assets": sorted(actual)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apk", type=Path, required=True)
    parser.add_argument("--test-apk", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    repository = os.environ.get("GITHUB_REPOSITORY", "k-undurkhaan-2/EVO-in-Android")
    run_id = os.environ.get("GITHUB_RUN_ID")
    manifest = apk_manifest(args.apk)
    test_manifest = apk_manifest(args.test_apk)
    if manifest["package"] != PACKAGE or test_manifest["package"] != PACKAGE + ".test":
        raise ValueError("Unexpected application or instrumentation package")
    if "android.permission.INTERNET" in manifest["permissions"]:
        raise ValueError("The offline preview must not request Internet permission")
    data = {"source_commit": commit, **manifest, **apk_integrity(args.apk),
            "ci_run": f"https://github.com/{repository}/actions/runs/{run_id}" if run_id else None,
            "run_attempt": os.environ.get("GITHUB_RUN_ATTEMPT"),
            "apk_sha256": sha256(args.apk), "test_apk_sha256": sha256(args.test_apk),
            "certificate_sha256": certificate(args.apk),
            "test_certificate_sha256": certificate(args.test_apk), "test_package": test_manifest["package"]}
    if data["certificate_sha256"] != data["test_certificate_sha256"]:
        raise ValueError("Application and instrumentation APKs have different signers")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(data, indent=2))


if __name__ == "__main__":
    main()
