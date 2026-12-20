#!/usr/bin/env python3
"""Write traceability metadata for the exact application and test APKs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

PACKAGE = "org.ielts.evo.android.debug"
PREVIEW_CERTIFICATE = "6014300a672e87b66eb394248cc52077a258ac98e556ceafa59b703f730aad1f"


def sha256(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def certificate(apk, signer=None):
    if signer is None:
        suffix = ".bat" if os.name == "nt" else ""
        signer = Path(os.environ["ANDROID_HOME"]) / "build-tools" / "37.0.0" / ("apksigner" + suffix)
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apk", type=Path, required=True)
    parser.add_argument("--test-apk", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    repository = os.environ.get("GITHUB_REPOSITORY", "k-undurkhaan-2/EVO-in-Android")
    run_id = os.environ.get("GITHUB_RUN_ID")
    data = {"source_commit": commit, "package": PACKAGE,
            "ci_run": f"https://github.com/{repository}/actions/runs/{run_id}" if run_id else None,
            "run_attempt": os.environ.get("GITHUB_RUN_ATTEMPT"),
            "apk_sha256": sha256(args.apk), "test_apk_sha256": sha256(args.test_apk),
            "certificate_sha256": certificate(args.apk)}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(data, indent=2))


if __name__ == "__main__":
    main()
