#!/usr/bin/env python3
"""Independently inspect an exported v1-v6 archive without printing learning data."""
import argparse
import hashlib
import json
from pathlib import Path
import zipfile


def verify_archive(path):
    with zipfile.ZipFile(path) as archive:
        names = archive.namelist()
        if len(names) != 2 or set(names) != {"manifest.json", "learning-data.json"}:
            raise ValueError("Unexpected archive entries")
        manifest = json.loads(archive.read("manifest.json"))
        payload = archive.read("learning-data.json")
    if (manifest.get("format") != "evo-learning-backup" or (manifest.get("formatVersion"), manifest.get("databaseVersion")) not in {(1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7)}):
        raise ValueError("Unsupported backup format")
    if hashlib.sha256(payload).hexdigest() != manifest.get("payloadSha256"):
        raise ValueError("Payload digest mismatch")
    data = json.loads(payload)
    expected = {"drafts", "attempts", "annotationVersions", "annotations"}
    if manifest["formatVersion"] >= 2:
        expected |= {"setDrafts", "setAttempts"}
    if manifest["formatVersion"] >= 3:
        expected |= {"mistakeSources", "mistakes", "reviewDrafts", "reviewAttempts"}
    if manifest["formatVersion"] >= 4:
        expected.add("vocabulary")
    if manifest["formatVersion"] >= 5:
        expected |= {"dictationDrafts", "dictationAttempts"}
    if manifest["formatVersion"] >= 6:
        expected.add("vocabularyStudy")
    if set(data) != expected or set(manifest.get("counts", {})) != expected:
        raise ValueError("Unexpected learning-data categories")
    for name, rows in data.items():
        if not isinstance(rows, list) or type(manifest["counts"][name]) is not int or len(rows) != manifest["counts"][name]:
            raise ValueError("Record count mismatch")
        key = {"drafts": "assetId", "setDrafts": "setId", "reviewDrafts": "mistakeId"}.get(name, "id")
        if len({row[key] for row in rows}) != len(rows):
            raise ValueError("Duplicate record identity")
    versions = {row["id"] for row in data["annotationVersions"]}
    if any(row["versionId"] not in versions for row in data["annotations"]):
        raise ValueError("Missing annotation version")
    for name, fields in (("drafts", ("draftJson", "assetJson")), ("attempts", ("attemptJson",)), ("annotationVersions", ("assetJson",)),
                         ("setDrafts", ("draftJson", "snapshotJson")), ("setAttempts", ("attemptJson",)),
                         ("mistakeSources", ("snapshotJson",)), ("mistakes", ("entryJson",)),
                         ("reviewDrafts", ("draftJson",)), ("reviewAttempts", ("attemptJson",))):
        for row in data.get(name, []):
            for field in fields:
                if not isinstance(row[field], str) or not isinstance(json.loads(row[field]), dict):
                    raise ValueError("Invalid original JSON snapshot")
    if manifest["formatVersion"] >= 3:
        from mistake_contract import validate_mistakes
        validate_mistakes(data)
    if manifest["formatVersion"] >= 4:
        from vocabulary_contract import validate_vocabulary
        validate_vocabulary(data["vocabulary"])
    if manifest["formatVersion"] >= 5:
        from dictation_contract import validate_dictation
        validate_dictation(data)
    if manifest["formatVersion"] >= 6:
        from statistics_contract import validate_study
        validate_study(data)
    return manifest, data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    manifest, _ = verify_archive(args.archive)
    print(json.dumps({"verified": True, "archive_sha256": hashlib.sha256(args.archive.read_bytes()).hexdigest(),
                      "format_version": manifest["formatVersion"], "counts": manifest["counts"],
                      "version_name": manifest["versionName"], "version_code": manifest["versionCode"]}, indent=2))


if __name__ == "__main__":
    main()
