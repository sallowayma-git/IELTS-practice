"""Shared, fail-closed validation and local snapshots for preview upgrades."""
import hashlib
from contextlib import closing
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile
import time

from build_info import PACKAGE, PREVIEW_CERTIFICATE, apk_manifest, certificate, sha256
from collect_physical_evidence import png_dimensions, validate_build
from run_device_checks import instrumentation_passed, prepare_emulator_window

COMPONENT = PACKAGE + "/org.ielts.evo.android.MainActivity"
RUNNER = PACKAGE + ".test/androidx.test.runner.AndroidJUnitRunner"
TABLE_KEYS = {"drafts": "assetId", "attempts": "id", "annotation_versions": "id", "annotations": "id", "set_drafts": "setId", "set_attempts": "id",
              "mistake_sources": "id", "mistakes": "id", "review_drafts": "mistakeId", "review_attempts": "id", "vocabulary_entries": "id",
              "dictation_drafts": "id", "dictation_attempts": "id", "vocabulary_study": "id"}
ROOM_IDENTITIES = {1: "beae3698320df9dd1e1c4fbbd0b65217", 2: "fa6cd4a16a29f7974c7ab37b5dbc7b8b", 3: "7b3d393a56707134e7be8c27e09e61a9",
                   4: "1c8770256c902348d89bc92d3073b334", 5: "ec20a752ed9606f1ee248c511b4468e4", 6: "13af8a984597931b46f324c11a38942d", 7: "315a68a45f965f9586b4b3b3f6639000"}
DATA_FILES = ("databases/evo-reading.db", "databases/evo-reading.db-wal", "databases/evo-reading.db-shm",
              "files/datastore/display.preferences_pb")


def write_json(path, data):
    Path(path).write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def baselines():
    return json.loads(Path(__file__).with_name("upgrade-baselines.json").read_text(encoding="utf-8"))


def validate_baseline(name, apk, test_apk=None):
    spec = baselines()["baselines"][name]
    if sha256(apk) != spec["apk_sha256"]:
        raise ValueError("Historical APK does not match the pinned distributed artifact")
    manifest = apk_manifest(apk)
    if (manifest["package"] != PACKAGE or manifest["version_code"] != spec["version_code"] or
            manifest["version_name"] != spec["version_name"] or certificate(apk) != PREVIEW_CERTIFICATE):
        raise ValueError("Historical APK package, version or preview certificate is incorrect")
    if test_apk is not None:
        if (sha256(test_apk) != spec["test_apk_sha256"] or certificate(test_apk) != PREVIEW_CERTIFICATE or
                apk_manifest(test_apk)["package"] != PACKAGE + ".test"):
            raise ValueError("Historical instrumentation APK is not the pinned signed artifact")
    return spec


def validate_target(apk, metadata, previous_version, test_apk=None):
    validate_build(apk, metadata)
    manifest = apk_manifest(apk)
    for key in ("package", "version_code", "version_name", "min_sdk", "target_sdk", "permissions"):
        if metadata.get(key) != manifest[key]:
            raise ValueError("Target manifest differs from build metadata: " + key)
    if not isinstance(manifest["version_code"], int) or manifest["version_code"] <= previous_version:
        raise ValueError("Target version code must increase; reinstall/downgrade is not an upgrade")
    if "android.permission.INTERNET" in manifest["permissions"]:
        raise ValueError("Offline preview unexpectedly requests Internet permission")
    if test_apk is not None:
        if (sha256(test_apk) != metadata.get("test_apk_sha256") or certificate(test_apk) != PREVIEW_CERTIFICATE or
                metadata.get("test_certificate_sha256") != PREVIEW_CERTIFICATE or
                apk_manifest(test_apk)["package"] != PACKAGE + ".test"):
            raise ValueError("Target instrumentation APK differs from the trusted build")
    return manifest


def database_snapshot(directory):
    """Read a stopped-app copy including WAL, without changing the preserved files."""
    directory = Path(directory)
    if not (directory / DATA_FILES[0]).is_file():
        raise ValueError("Database snapshot is missing the database file")
    with tempfile.TemporaryDirectory() as temporary:
        working = Path(temporary)
        for source in (directory / "databases").iterdir():
            shutil.copyfile(source, working / source.name)
        database = working / "evo-reading.db"
        with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as connection:
            if connection.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
                raise ValueError("Database integrity check failed")
            if connection.execute("PRAGMA foreign_key_check").fetchall():
                raise ValueError("Database contains invalid annotation references")
            version = connection.execute("PRAGMA user_version").fetchone()[0]
            identity = connection.execute("SELECT identity_hash FROM room_master_table WHERE id=42").fetchone()
            if version not in ROOM_IDENTITIES or identity != (ROOM_IDENTITIES[version],):
                raise ValueError("Unexpected Room version or schema identity")
            tables = {}
            names = {row[0] for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table'")}
            required = list(TABLE_KEYS)[:{1: 2, 2: 4, 3: 6, 4: 10, 5: 11, 6: 13, 7: 14}[version]]
            if not set(required).issubset(names):
                raise ValueError("Database snapshot is missing required tables")
            for table in required:
                cursor = connection.execute(f'SELECT * FROM "{table}" ORDER BY "{TABLE_KEYS[table]}"')
                columns = [column[0] for column in cursor.description]
                tables[table] = {"columns": columns, "rows": [list(row) for row in cursor.fetchall()]}
    preference = directory / DATA_FILES[-1]
    return {"room_version": version, "room_identity_hash": identity[0], "tables": tables,
            "preferences_sha256": sha256(preference) if preference.exists() else None}


def snapshot_summary(snapshot):
    return {"room_version": snapshot["room_version"], "room_identity_hash": snapshot["room_identity_hash"],
            "preferences_sha256": snapshot["preferences_sha256"],
            "tables": {table: {"rows": len(value["rows"]), "sha256": hashlib.sha256(
                json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()).hexdigest()}
                       for table, value in snapshot["tables"].items()}}


def compare_snapshots(before, after, target_version=2):
    if target_version not in ROOM_IDENTITIES or after["room_version"] != target_version or after["room_identity_hash"] != ROOM_IDENTITIES[target_version]:
        raise ValueError(f"Target did not open the expected Room schema {target_version}")
    changed = [table for table, value in before["tables"].items() if after["tables"].get(table) != value]
    if changed:
        raise ValueError("Upgrade changed existing rows or columns: " + ", ".join(changed))
    if before["room_version"] == 1:
        if any(after["tables"].get(table, {}).get("rows") != [] for table in ("annotations", "annotation_versions")):
            raise ValueError("Room 1-to-2 migration must create empty annotation tables")
    if target_version >= 3 and before["room_version"] < 3:
        if any(after["tables"].get(table, {}).get("rows") != [] for table in ("set_drafts", "set_attempts")):
            raise ValueError("Room migration must create empty set tables")
    if target_version >= 4 and before["room_version"] < 4:
        from mistake_contract import validate_backfill
        validate_backfill(after)
    if target_version >= 5 and before["room_version"] < 5 and after["tables"].get("vocabulary_entries", {}).get("rows") != []:
        raise ValueError("Room migration must create an empty vocabulary table")
    if target_version >= 6 and before["room_version"] < 6:
        if any(after["tables"].get(table, {}).get("rows") != [] for table in ("dictation_drafts", "dictation_attempts")):
            raise ValueError("Room migration must create empty dictation tables")
    if target_version >= 7 and before["room_version"] < 7 and after["tables"].get("vocabulary_study", {}).get("rows") != []:
        raise ValueError("Room migration must not invent historical vocabulary timing")
    if before["preferences_sha256"] != after["preferences_sha256"]:
        raise ValueError("Upgrade changed display preferences")
    return {"passed": True, "before": snapshot_summary(before), "after": snapshot_summary(after)}


class Adb:
    def __init__(self, serial, directory, executable=None):
        self.serial = serial
        self.directory = Path(directory)
        self.directory.mkdir(parents=True, exist_ok=True)
        self.executable = executable or (str(Path(os.environ["ANDROID_HOME"]) / "platform-tools" /
                                            ("adb.exe" if os.name == "nt" else "adb")) if os.environ.get("ANDROID_HOME") else "adb")
        self.commands = []

    def run(self, label, *args, binary=False, timeout=60, missing=False, input_bytes=None):
        path = self.directory / f"{len(self.commands):03d}-{label}{'.bin' if binary else '.txt'}"
        entry = {"name": label, "passed": False, "log": path.name}
        self.commands.append(entry)
        try:
            result = subprocess.run([self.executable, "-s", self.serial, *map(str, args)], input=input_bytes, capture_output=True, timeout=timeout)
        except (OSError, subprocess.TimeoutExpired) as error:
            path.with_suffix(".txt").write_text(str(error), encoding="utf-8")
            raise RuntimeError(label + ": ADB failed or timed out") from error
        path.write_bytes(result.stdout if binary else result.stdout + result.stderr)
        if binary and result.stderr:
            path.with_suffix(".stderr.txt").write_bytes(result.stderr)
        entry["returncode"] = result.returncode
        entry["passed"] = result.returncode == 0 or (missing and result.returncode == 1 and not result.stdout and not result.stderr)
        if not entry["passed"]:
            raise RuntimeError(label + f": ADB exited {result.returncode}; see {path.name}")
        return result.stdout if binary else result.stdout.decode("utf-8", errors="strict").strip()

    def identify(self, kind):
        if self.run("device-state", "get-state") != "device":
            raise ValueError("Select one connected, authorized device")
        emulated = self.run("qemu", "shell", "getprop", "ro.kernel.qemu") == "1"
        if (kind == "emulator") != emulated or (kind == "emulator" and not self.serial.startswith("emulator-")):
            raise ValueError("Device kind differs from the requested evidence kind")
        info = {key: self.run("device-" + key, "shell", "getprop", prop) for key, prop in {
            "model": "ro.product.model", "sdk": "ro.build.version.sdk", "fingerprint": "ro.build.fingerprint"}.items()}
        if not all(info.values()) or int(info["sdk"]) < 26:
            raise ValueError("Missing device identity or unsupported Android version")
        return info

    def stop(self):
        self.run("force-stop", "shell", "am", "force-stop", PACKAGE)
        # ActivityManager may still reap same-UID processes after the main PID
        # disappears. Let that cleanup finish before starting run-as readers.
        time.sleep(0.5)
        if self.run("verify-stopped", "shell", "pidof", PACKAGE, missing=True):
            raise ValueError("Application must be stopped for a consistent snapshot")

    def prepare_window(self, sdk):
        record = {}
        prepare_emulator_window(self.run, sdk, record)
        self.stop()
        return record

    def snapshot(self, directory):
        if self.run("snapshot-stopped", "shell", "pidof", PACKAGE, missing=True):
            raise ValueError("Stop the application before taking a snapshot")
        directory = Path(directory)
        directory.mkdir(parents=True, exist_ok=False)
        for relative in DATA_FILES:
            # Android 8 does not expose an executable test to run-as. Invoke the
            # shell builtin. adb joins shell arguments, so retain quotes around
            # its command; relative comes only from the fixed DATA_FILES list.
            self.run("exists-" + Path(relative).name, "shell", "run-as", PACKAGE, "sh", "-c",
                     "'test -f " + relative + "'", missing=True)
            if self.commands[-1]["returncode"] == 1:
                if relative == DATA_FILES[0]:
                    raise ValueError("Installed application has no database to verify")
                continue
            payload = self.run("copy-" + Path(relative).name, "exec-out", "run-as", PACKAGE, "cat", relative, binary=True)
            target = directory / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(payload)
        snapshot = database_snapshot(directory)
        write_json(directory / "rows.json", snapshot)
        write_json(directory / "SHA256SUMS.json", {name: sha256(directory / name) for name in DATA_FILES if (directory / name).exists()})
        return snapshot

    def installed(self, expected_hash):
        paths = self.run("package-path", "shell", "pm", "path", PACKAGE).splitlines()
        if len(paths) != 1 or not paths[0].startswith("package:/data/app/"):
            raise ValueError("Expected exactly one installed preview APK")
        payload = self.run("installed-apk", "exec-out", "cat", paths[0][8:], binary=True)
        path = self.directory / "installed.apk"
        path.write_bytes(payload)
        if sha256(path) != expected_hash or certificate(path) != PREVIEW_CERTIFICATE:
            raise ValueError("Installed application differs from the expected authorized APK")
        return apk_manifest(path)

    def instrument(self, label, method, baseline):
        output = self.run(label, "shell", "am", "instrument", "-w", "-r", "-e", "class", method,
                          "-e", "upgradeBaseline", baseline, RUNNER, timeout=300)
        if not instrumentation_passed(output, 1):
            self.commands[-1]["passed"] = False
            raise ValueError(label + ": expected exactly one executed, passing test")

    def screenshot(self, name):
        payload = self.run(name, "exec-out", "screencap", "-p", binary=True)
        png_dimensions(payload)
        path = self.directory / (name + ".png")
        path.write_bytes(payload)
        return path

    def launch(self):
        self.run("launch", "shell", "am", "start", "-W", "-n", COMPONENT)

    def wait_for_schema(self, timeout=30):
        # Opening the library observes Room-backed history/draft flows. Require
        # an actual foreground activity and allow the asynchronous load to settle.
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            state = self.run("activity-state", "shell", "dumpsys", "activity", "activities")
            if any(PACKAGE in line and ("mResumedActivity" in line or "topResumedActivity" in line) for line in state.splitlines()):
                time.sleep(2)
                return
            time.sleep(1)
        raise RuntimeError("Preview activity did not become foreground")
