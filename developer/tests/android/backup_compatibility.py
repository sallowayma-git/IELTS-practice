"""Independent archive/database comparisons and unchanged test-provider transport."""
import hashlib
import re
from pathlib import Path

from build_info import PACKAGE, sha256
from upgrade_support import TABLE_KEYS, snapshot_summary
from verify_backup import verify_archive

EXPORT_BASELINES = ("p3-beta3", "p3-beta4", "p3-beta5")
RESTORE_BASELINES = ("p3-beta4", "p3-beta5")
SET_EXPORT_BASELINES = EXPORT_BASELINES + ("p3-stable",)
SET_RESTORE_BASELINES = RESTORE_BASELINES + ("p3-stable",)
MISTAKE_EXPORT_BASELINES = SET_EXPORT_BASELINES + ("p4-beta1",)
MISTAKE_RESTORE_BASELINES = SET_RESTORE_BASELINES + ("p4-beta1",)
VOCABULARY_EXPORT_BASELINES = MISTAKE_EXPORT_BASELINES + ("p4-beta2",)
VOCABULARY_RESTORE_BASELINES = MISTAKE_RESTORE_BASELINES + ("p4-beta2",)
DICTATION_EXPORT_BASELINES = VOCABULARY_EXPORT_BASELINES + ("p4-beta3",)
DICTATION_RESTORE_BASELINES = VOCABULARY_RESTORE_BASELINES + ("p4-beta3",)
STATISTICS_EXPORT_BASELINES = DICTATION_EXPORT_BASELINES + ("p4-beta4",)
STATISTICS_RESTORE_BASELINES = DICTATION_RESTORE_BASELINES + ("p4-beta4",)
TABLE_CATEGORIES = {"drafts": "drafts", "attempts": "attempts",
                    "annotation_versions": "annotationVersions", "annotations": "annotations"}
SET_TABLE_CATEGORIES = dict(TABLE_CATEGORIES, set_drafts="setDrafts", set_attempts="setAttempts")
from mistake_contract import MISTAKE_TABLE_CATEGORIES, validate_backfill
ALL_TABLE_CATEGORIES = dict(SET_TABLE_CATEGORIES, **MISTAKE_TABLE_CATEGORIES)
VOCABULARY_TABLE_CATEGORIES = dict(ALL_TABLE_CATEGORIES, vocabulary_entries="vocabulary")
DICTATION_TABLE_CATEGORIES = dict(VOCABULARY_TABLE_CATEGORIES, dictation_drafts="dictationDrafts", dictation_attempts="dictationAttempts")
STATISTICS_TABLE_CATEGORIES = dict(DICTATION_TABLE_CATEGORIES, vocabulary_study="vocabularyStudy")
TEST_PACKAGE = PACKAGE + ".test"
DOCUMENTS = "cache/test-documents"


def verify_export(path, snapshot, producer):
    manifest, data = verify_archive(path)
    if (manifest.get("applicationId") != PACKAGE or manifest.get("versionName") != producer["version_name"] or
            manifest.get("versionCode") != producer["version_code"]):
        raise ValueError("Archive provenance differs from the actual exporting application")
    schemas = {2: TABLE_CATEGORIES, 3: SET_TABLE_CATEGORIES, 4: ALL_TABLE_CATEGORIES, 5: VOCABULARY_TABLE_CATEGORIES, 6: DICTATION_TABLE_CATEGORIES, 7: STATISTICS_TABLE_CATEGORIES}
    categories = schemas.get(manifest["databaseVersion"])
    if snapshot["room_version"] not in schemas or set(snapshot["tables"]) != set(schemas[snapshot["room_version"]]):
        raise ValueError("Expected the complete schema-2, schema-3, schema-4 or schema-5 database")
    if manifest["databaseVersion"] > snapshot["room_version"]:
        raise ValueError("Backup is newer than the compared database")
    for table, category in categories.items():
        values = snapshot["tables"][table]
        expected = [dict(zip(values["columns"], row)) for row in values["rows"]]
        actual = sorted(data.get(category, []), key=lambda row: row[TABLE_KEYS[table]])
        if actual != expected:
            raise ValueError("Backup changed persisted columns or raw snapshots: " + table)
    if snapshot["room_version"] >= 4 and manifest["databaseVersion"] < 4:
        validate_backfill(snapshot)
    if snapshot["room_version"] >= 5 and manifest["databaseVersion"] < 5 and snapshot["tables"]["vocabulary_entries"]["rows"]:
        raise ValueError("Legacy replacement must clear vocabulary")
    if snapshot["room_version"] >= 6 and manifest["databaseVersion"] < 6:
        if any(snapshot["tables"][table]["rows"] for table in ("dictation_drafts", "dictation_attempts")):
            raise ValueError("Legacy replacement must clear dictation")
    if snapshot["room_version"] >= 7 and manifest["databaseVersion"] < 7 and snapshot["tables"]["vocabulary_study"]["rows"]:
        raise ValueError("Legacy replacement must clear vocabulary timing")
    return {"passed": True, "archive_sha256": sha256(path), "payload_sha256": manifest["payloadSha256"],
            "manifest": manifest, "database": snapshot_summary(snapshot)}


def read_export(adb, path):
    names = adb.run("list-exported-documents", "shell", "run-as", TEST_PACKAGE, "ls", DOCUMENTS).splitlines()
    files = [name for name in names if re.fullmatch(r"file-[A-Za-z0-9-]+", name)]
    if len(files) != 1 or files[0] + ".name" not in names:
        raise ValueError("Expected exactly one original provider export")
    payload = adb.run("read-exported-document", "exec-out", "run-as", TEST_PACKAGE,
                      "cat", DOCUMENTS + "/" + files[0], binary=True)
    Path(path).write_bytes(payload)


def transfer_export(adb, path):
    """Transfer only document bytes into the original test APK's provider storage."""
    payload = Path(path).read_bytes()
    adb.run("create-receiver-provider-folder", "shell", "run-as", TEST_PACKAGE, "mkdir", "-p", DOCUMENTS)
    name = DOCUMENTS + "/file-p303-compatibility"
    for target, value in ((name, payload), (name + ".name", b"P3-03 compatibility.zip")):
        # Shell v2 preserves binary stdin without a PTY and waits for the remote
        # command/exit status. exec-in can close before the private file exists.
        adb.run("transfer-original-document", "shell", "-T", "run-as", TEST_PACKAGE,
                "sh", "-c", "'cat > " + target + "'", input_bytes=value)
    copied = adb.run("readback-transferred-document", "exec-out", "run-as", TEST_PACKAGE, "cat", name, binary=True)
    if copied != payload:
        raise ValueError("Transferred backup differs from the exported archive")
    return hashlib.sha256(copied).hexdigest()
