#!/usr/bin/env python3
"""Retain original Actions archives and verify downloaded bytes with GitHub digests."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import re
import subprocess
import zipfile

REPO = "k-undurkhaan-2/EVO-in-Android"


def digest(path):
    with path.open("rb") as source:
        return "sha256:" + hashlib.file_digest(source, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run", type=int, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--name", help="Optional exact artifact name; omit for independent full verification")
    args = parser.parse_args()
    root = args.output
    archives = root / ".downloads"
    archives.mkdir(parents=True, exist_ok=True)
    artifacts = json.loads(subprocess.check_output(
        ["gh", "api", f"repos/{REPO}/actions/runs/{args.run}/artifacts?per_page=100"],
        encoding="utf-8"))["artifacts"]
    if args.name:
        artifacts = [item for item in artifacts if item["name"] == args.name]
    if not artifacts:
        raise ValueError("No matching artifacts exist for this run")
    latest = {}
    for item in artifacts:
        name = item["name"]
        if name not in latest or (item["created_at"], item["id"]) > (latest[name]["created_at"], latest[name]["id"]):
            latest[name] = item

    def download(item):
        if item["expired"] or item["workflow_run"]["id"] != args.run:
            raise ValueError("Artifact has expired or belongs to another workflow run")
        name = item["name"]
        if not re.fullmatch(r"android-[A-Za-z0-9_.-]+", name):
            raise ValueError("Unsafe artifact name")
        historical = item["id"] != latest[name]["id"]
        directory = archives / "history" if historical else archives
        directory.mkdir(exist_ok=True)
        archive_name = f"{item['id']}-{name}" if historical else name
        archive = directory / (archive_name + ".zip")
        target = root / name
        if archive.exists():
            if digest(archive) != item["digest"]:
                raise ValueError("An existing archive differs; preserve and inspect it before retrying: " + str(archive))
        else:
            temporary = directory / (archive_name + ".partial")
            if temporary.exists():
                raise ValueError("Inspect the earlier partial download before retrying: " + str(temporary))
            print("Downloading " + archive_name, flush=True)
            with temporary.open("xb") as output:
                subprocess.run(["gh", "api", f"repos/{REPO}/actions/artifacts/{item['id']}/zip"],
                               stdout=output, check=True, timeout=600)
            if digest(temporary) != item["digest"]:
                raise ValueError("Downloaded archive differs from GitHub's digest: " + str(temporary))
            temporary.rename(archive)
        if not historical:
            with zipfile.ZipFile(archive) as source:
                for entry in source.infolist():
                    if entry.is_dir():
                        continue
                    path = target / entry.filename
                    if not path.resolve().is_relative_to(target.resolve()):
                        raise ValueError("Archive member escapes its artifact directory")
                    payload = source.read(entry)
                    if path.exists():
                        if path.read_bytes() != payload:
                            raise ValueError("Existing extracted bytes differ: " + str(path))
                    else:
                        path.parent.mkdir(parents=True, exist_ok=True)
                        path.write_bytes(payload)
        (directory / (archive_name + ".json")).write_text(json.dumps(item, indent=2) + "\n", encoding="utf-8")
        print(("Preserved superseded " if historical else "Verified ") + archive_name, flush=True)

    with ThreadPoolExecutor(max_workers=3) as pool:
        list(pool.map(download, artifacts))
    print(json.dumps({"verified_artifacts": len(artifacts), "directory": str(root)}))


if __name__ == "__main__":
    main()
