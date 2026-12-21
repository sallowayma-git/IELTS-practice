#!/usr/bin/env python3
"""Download a pinned, original distributed APK pair through authenticated gh."""
import argparse
import json
from pathlib import Path
import subprocess
import zipfile

from build_info import sha256
from upgrade_support import baselines, validate_baseline, write_json


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", choices=baselines()["baselines"], required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    registry = baselines()
    spec = registry["baselines"][args.baseline]
    endpoint = f"repos/{registry['repository']}/actions/artifacts/{spec['artifact_id']}"
    metadata = json.loads(subprocess.check_output(["gh", "api", endpoint], text=True, encoding="utf-8"))
    if (metadata["id"] != spec["artifact_id"] or metadata["expired"] or metadata["name"] != "android-build" or
            metadata["workflow_run"]["id"] != spec["run_id"] or
            metadata["workflow_run"]["head_sha"] != spec["source_commit"] or
            metadata["digest"] != "sha256:" + spec["artifact_sha256"]):
        raise ValueError("Pinned historical artifact is unavailable or has different provenance")
    args.output.mkdir(parents=True, exist_ok=False)
    archive = args.output / "original-artifact.zip"
    with archive.open("wb") as stream:
        subprocess.run(["gh", "api", endpoint + "/zip"], stdout=stream, check=True, timeout=300)
    if sha256(archive) != spec["artifact_sha256"]:
        raise ValueError("Downloaded artifact archive digest differs from the pinned digest")
    with zipfile.ZipFile(archive) as source:
        for member, name in (("outputs/apk/debug/app-debug.apk", "app-debug.apk"),
                             ("outputs/apk/androidTest/debug/app-debug-androidTest.apk", "app-debug-androidTest.apk")):
            (args.output / name).write_bytes(source.read(member))
    validate_baseline(args.baseline, args.output / "app-debug.apk", args.output / "app-debug-androidTest.apk")
    write_json(args.output / "baseline.json", {"baseline": args.baseline, **spec})
    print(f"Verified original {args.baseline} APK pair from run {spec['run_id']}")


if __name__ == "__main__":
    main()
