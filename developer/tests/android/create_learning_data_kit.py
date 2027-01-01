#!/usr/bin/env python3
"""Copy the exact tested APK pair and index every retained evidence byte."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess

from build_info import sha256
from upgrade_support import baselines, write_json
from verify_vocabulary import read, require


def index_files(roots):
    result = {}
    for root in roots:
        root = Path(root)
        require(root.is_dir(), "Missing raw evidence directory")
        for path in sorted(root.rglob("*")):
            if path.is_file():
                key = root.name + "/" + path.relative_to(root).as_posix()
                require(key not in result, "Duplicate evidence index path")
                result[key] = dict(bytes=path.stat().st_size, sha256=sha256(path))
    require(result, "Cannot package empty evidence")
    return result


def verify_index(root, index):
    root = Path(root).resolve()
    for name, spec in index.items():
        path = (root / name).resolve()
        require(path.is_relative_to(root) and path.is_file(), "Missing or invalid evidence index path")
        require(path.stat().st_size == spec["bytes"] and sha256(path) == spec["sha256"], "Downloaded raw evidence bytes differ: " + name)
    names = {name.split("/", 1)[0] for name in index}
    actual = {p.relative_to(root).as_posix() for name in names for p in (root / name).rglob("*") if p.is_file()}
    require(actual == set(index), "Downloaded evidence contains unindexed files")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build-root", type=Path, required=True)
    parser.add_argument("--raw-root", type=Path, nargs="+", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--run-id", required=True)
    args = parser.parse_args()
    verification = read(args.output / "verification.json"); metadata = read(args.build_root / "reports/build-info.json")
    require(verification.get("passed") and verification.get("build") == metadata, "Package requires a verified identical build")
    repository = "k-undurkhaan-2/EVO-in-Android"
    run = json.loads(subprocess.check_output(["gh", "api", f"repos/{repository}/actions/runs/{args.run_id}"], text=True))
    require(run["head_sha"] == metadata["source_commit"] and metadata["ci_run"] == run["html_url"], "Artifact run differs from the tested source")
    artifacts = json.loads(subprocess.check_output(["gh", "api", f"repos/{repository}/actions/runs/{args.run_id}/artifacts?per_page=100"], text=True))
    require(artifacts["total_count"] == len(artifacts["artifacts"]), "Artifact index requires complete pagination")
    for source, name, key in ((args.build_root / "outputs/apk/debug/app-debug.apk", "app-debug.apk", "apk_sha256"),
                               (args.build_root / "outputs/apk/androidTest/debug/app-debug-androidTest.apk", "app-debug-androidTest.apk", "test_apk_sha256")):
        require(sha256(source) == metadata[key], "Tested APK changed before packaging")
        shutil.copyfile(source, args.output / name)
        require(sha256(args.output / name) == metadata[key], "Copied APK differs")
    shutil.copyfile(args.build_root / "reports/build-info.json", args.output / "build-info.json")
    for source, name in (("learning-data-compatibility.json", "compatibility-matrix.json"),
                         ("LEARNING_DATA_COMPATIBILITY.md", "DATA_CONTRACT.md"), ("LEARNING_DATA_RECOVERY.md", "README.md")):
        shutil.copyfile(Path(__file__).with_name(source), args.output / name)
    write_json(args.output / "raw-evidence-index.json", index_files([args.build_root, *args.raw_root]))
    write_json(args.output / "evidence-origins.json", dict(source_commit=metadata["source_commit"], run_url=run["html_url"],
        run_attempt=run["run_attempt"], original_baselines=baselines(), retention_days=90,
        artifacts=[{k: row[k] for k in ("id", "name", "size_in_bytes", "digest", "created_at", "expires_at")} for row in artifacts["artifacts"]]))
    files = [p for p in sorted(args.output.iterdir()) if p.is_file() and p.name != "SHA256SUMS"]
    (args.output / "SHA256SUMS").write_text("".join(f"{sha256(p)}  {p.name}\n" for p in files), encoding="utf-8", newline="\n")
    print("Packaged exact tested application and instrumentation APKs with independently replayable raw evidence")


if __name__ == "__main__": main()
