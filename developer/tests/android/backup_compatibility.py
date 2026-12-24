"""Independent archive/database comparisons and unchanged test-provider transport."""
import hashlib
import re
from pathlib import Path

from build_info import PACKAGE, sha256
from upgrade_support import TABLE_KEYS, snapshot_summary
from verify_backup import verify_archive

EXPORT_BASELINES = ("p3-beta3", "p3-beta4", "p3-beta5")
RESTORE_BASELINES = ("p3-beta4", "p3-beta5")
TABLE_CATEGORIES = {"drafts": "drafts", "attempts": "attempts",
                    "annotation_versions": "annotationVersions", "annotations": "annotations"}
TEST_PACKAGE = PACKAGE + ".test"
DOCUMENTS = "cache/test-documents"


def verify_export(path, snapshot, producer):
    manifest, data = verify_archive(path)
    if (manifest.get("applicationId") != PACKAGE or manifest.get("versionName") != producer["version_name"] or
            manifest.get("versionCode") != producer["version_code"]):
        raise ValueError("Archive provenance differs from the actual exporting application")
    if snapshot["room_version"] != 2 or set(snapshot["tables"]) != set(TABLE_CATEGORIES):
        raise ValueError("Expected the complete exporting schema-2 database")
    for table, category in TABLE_CATEGORIES.items():
        values = snapshot["tables"][table]
        expected = [dict(zip(values["columns"], row)) for row in values["rows"]]
        actual = sorted(data[category], key=lambda row: row[TABLE_KEYS[table]])
        if actual != expected:
            raise ValueError("Backup changed persisted columns or raw snapshots: " + table)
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
