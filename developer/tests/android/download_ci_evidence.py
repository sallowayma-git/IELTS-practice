#!/usr/bin/env python3
"""Download the newest evidence by creation time, retaining older Actions artifacts."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime
from fnmatch import fnmatchcase
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import subprocess
import tempfile
import zipfile


def gh(*args):
    return json.loads(subprocess.check_output(["gh", *args], text=True, encoding="utf-8"))


def creation_key(item):
    created = datetime.fromisoformat(item["created_at"].replace("Z", "+00:00"))
    if created.tzinfo is None:
        raise ValueError("Artifact creation time must include a timezone")
    return created, item["id"]


def select_artifacts(artifacts, pattern, run_id, source):
    matching = [item for item in artifacts if fnmatchcase(item["name"], pattern)]
    if not matching:
        raise ValueError(f"No artifacts match {pattern}")
    latest, ids = {}, set()
    for item in matching:
        if not isinstance(item["id"], int) or item["id"] <= 0 or item["id"] in ids:
            raise ValueError("Invalid or duplicate artifact ID")
        ids.add(item["id"])
        if not re.fullmatch(r"android-[A-Za-z0-9_.-]+", item["name"]):
            raise ValueError("Unsafe artifact name")
        if item["workflow_run"]["id"] != run_id or item["workflow_run"]["head_sha"] != source:
            raise ValueError("Artifact belongs to another run or source")
        key = creation_key(item)
        previous = latest.get(item["name"])
        if previous is None or key > creation_key(previous):
            latest[item["name"]] = item
    selected = [latest[name] for name in sorted(latest)]
    for item in selected:
        if item["expired"]:
            raise ValueError("Newest artifact expired; refusing to fall back to an older attempt")
        if not re.fullmatch(r"sha256:[0-9a-f]{64}", item.get("digest") or ""):
            raise ValueError("Newest artifact has no valid archive digest")
    selected_ids = {item["id"] for item in selected}
    superseded = sorted(ids - selected_ids)
    return selected, superseded


def extract_verified(archive, target, expected_digest):
    with archive.open("rb") as stream:
        actual = "sha256:" + hashlib.file_digest(stream, "sha256").hexdigest()
    if actual != expected_digest:
        raise ValueError("Downloaded archive differs from GitHub's digest")
    if target.exists():
        raise ValueError("Evidence destination already exists; preserve it and use a fresh directory")
    with zipfile.ZipFile(archive) as source:
        paths = set()
        for entry in source.infolist():
            original_name = entry.orig_filename
            path = PurePosixPath(original_name)
            if (path.is_absolute() or ".." in path.parts or "\\" in original_name
                    or ":" in original_name or stat.S_ISLNK(entry.external_attr >> 16)):
                raise ValueError("Unsafe archive member")
            normalized = str(path).casefold()
            if normalized in paths:
                raise ValueError("Duplicate archive member")
            paths.add(normalized)
        target.mkdir(parents=True)
        for entry in source.infolist():
            path = target / entry.filename
            if entry.is_dir():
                path.mkdir(parents=True, exist_ok=True)
            else:
                path.parent.mkdir(parents=True, exist_ok=True)
                with source.open(entry) as original, path.open("xb") as output:
                    shutil.copyfileobj(original, output)


def download(repository, item, target):
    print(f"Downloading {item['name']} (ID {item['id']}, created {item['created_at']})", flush=True)
    with tempfile.TemporaryDirectory(prefix="android-evidence-") as directory:
        archive = Path(directory) / "artifact.zip"
        with archive.open("xb") as output:
            subprocess.run(["gh", "api", f"repos/{repository}/actions/artifacts/{item['id']}/zip"],
                           stdout=output, check=True, timeout=600)
        extract_verified(archive, target, item["digest"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--run", type=int, required=True)
    parser.add_argument("--source", required=True)
    parser.add_argument("--single", nargs=2, action="append", default=[], metavar=("NAME", "DIRECTORY"))
    parser.add_argument("--group", nargs=2, action="append", default=[], metavar=("PATTERN", "DIRECTORY"))
    parser.add_argument("--report", type=Path, required=True)
    args = parser.parse_args()
    run = gh("api", f"repos/{args.repository}/actions/runs/{args.run}")
    if run["id"] != args.run or run["head_sha"] != args.source:
        raise ValueError("Workflow run does not match the expected source")
    pages = gh("api", f"repos/{args.repository}/actions/runs/{args.run}/artifacts?per_page=100",
               "--paginate", "--slurp")
    artifacts = [item for page in pages for item in page["artifacts"]]
    jobs, groups, ids, destinations = [], [], set(), set()
    for flat, requests in ((True, args.single), (False, args.group)):
        for pattern, directory in requests:
            selected, superseded = select_artifacts(artifacts, pattern, args.run, args.source)
            if flat and (len(selected) != 1 or selected[0]["name"] != pattern):
                raise ValueError("A single artifact requires an exact name")
            for item in selected:
                target = Path(directory) if flat else Path(directory) / item["name"]
                resolved = target.resolve()
                if item["id"] in ids or any(resolved == p or resolved in p.parents or p in resolved.parents
                                             for p in destinations):
                    raise ValueError("Overlapping artifact selections or destinations")
                ids.add(item["id"])
                destinations.add(resolved)
                jobs.append((item, target))
            groups.append(dict(pattern=pattern, directory=directory, selected=selected,
                               superseded_artifact_ids=superseded))
    if not jobs:
        raise ValueError("At least one artifact selection is required")
    report = dict(repository=args.repository, run_id=args.run, source_commit=args.source,
                  selection="newest created_at, then ID; never test outcome", groups=groups, passed=False)
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    with ThreadPoolExecutor(max_workers=4) as pool:
        list(pool.map(lambda job: download(args.repository, *job), jobs))
    report["passed"] = True
    args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
