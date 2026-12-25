#!/usr/bin/env python3
"""Exercise RECOVERY.md with the accepted original APKs on a disposable emulator.

This entry point installs/uninstalls the preview and seeds synthetic records.
It refuses physical devices and never builds an APK. Raw output is synthetic.
"""
import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import subprocess
import time
import xml.etree.ElementTree as ET
import zipfile

from backup_compatibility import verify_export
from build_info import PACKAGE, PREVIEW_CERTIFICATE, apk_manifest, certificate, sha256
from run_device_checks import (instrumentation_passed, interrupt_restore,
                               prepare_rooted_emulator, prepare_emulator_window)
from upgrade_support import Adb, RUNNER, compare_snapshots, snapshot_summary, write_json
from verify_backup import verify_archive
from verify_physical_upgrade_ui import Ui

SOURCE = "98b4527526d850d61867a22e5509ae286bc94513"
RUN = "https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/51619978853"
APK = "26ab6a00fa412a757309daa152bf59125a77330c7769b4d9ca86810420d7ad29"
TEST_APK = "59e5e6f883621358b245a1d8799557bf64878ce3d6e1b6859e48b05952724f3a"
ROOT = Path(__file__).resolve().parents[3]
GUIDE = ROOT / "apps/android/RECOVERY.md"


def validate_originals(apk, test_apk, metadata):
    expected = {"source_commit": SOURCE, "ci_run": RUN, "package": PACKAGE,
                "version_name": "0.2.0", "version_code": 7, "apk_sha256": APK,
                "test_apk_sha256": TEST_APK, "certificate_sha256": PREVIEW_CERTIFICATE,
                "test_certificate_sha256": PREVIEW_CERTIFICATE}
    if any(metadata.get(key) != value for key, value in expected.items()):
        raise ValueError("Evidence must identify the independently accepted original stable build")
    for path, digest, package in ((apk, APK, PACKAGE), (test_apk, TEST_APK, PACKAGE + ".test")):
        if sha256(path) != digest or certificate(path) != PREVIEW_CERTIFICATE:
            raise ValueError("APK differs from the accepted original bytes/signature")
        manifest = apk_manifest(path)
        if manifest["package"] != package:
            raise ValueError("Unexpected APK package")
        if package == PACKAGE and (manifest["version_code"], manifest["version_name"]) != (7, "0.2.0"):
            raise ValueError("Unexpected stable version")


class RecoveryUi(Ui):
    """Retry unavailable observations, never actions or an old coordinate tree."""
    def tree(self):
        for attempt in range(3):
            self.index += 1
            path = f"/sdcard/evo-p305-ui-{self.index}.xml"
            dumped = self.adb.run("ui-dump", "shell", "uiautomator", "dump", path, timeout=30)
            if "dumped to:" in dumped:
                xml = self.adb.run("ui-tree", "exec-out", "cat", path)
                return ET.fromstring(xml)
            # No file is read and no action occurs for an unavailable hierarchy.
            time.sleep(.5)
        raise ValueError("Three fresh UI hierarchies were unavailable; no earlier coordinates were reused")


class Downloads:
    """Use only freshly observed, unambiguous system-picker controls."""
    def __init__(self, adb):
        self.adb, self.ui = adb, RecoveryUi(adb)

    def find(self, predicate, optional=False):
        for _ in range(2 if optional else 10):
            tree = self.ui.tree()
            nodes = [node for node in tree.iter("node")
                     if re.fullmatch(r".*documentsui", node.get("package", "")) and predicate(node)]
            if len(nodes) > 1:
                raise ValueError("Ambiguous document picker target")
            if nodes:
                self.ui.bounds(nodes[0])
                return nodes[0]
            time.sleep(.5)
        if not optional:
            raise ValueError("Document picker target was not observed")

    def click(self, node):
        x1, y1, x2, y2 = self.ui.bounds(node)
        self.adb.run("picker-tap", "shell", "input", "tap", (x1+x2)//2, (y1+y2)//2)

    def downloads(self):
        root = lambda node: node.get("text") in ("Downloads", "下载") and node.get("resource-id") == "android:id/title"
        node = self.find(root, optional=True)
        if node is None:
            self.click(self.find(lambda n: n.get("content-desc", "").lower() in
                                ("show roots", "open navigation drawer", "显示根目录", "打开导航抽屉")))
            node = self.find(root)
        self.click(node)
        listing = self.find(lambda n: n.get("content-desc") in ("List view", "列表视图"), optional=True)
        if listing is not None:
            self.click(listing)

    def save(self):
        self.downloads()
        name = self.find(lambda n: n.get("class") == "android.widget.EditText").get("text", "")
        if not re.fullmatch(r"[A-Za-z0-9._-]+\.zip", name):
            raise ValueError("Unexpected export filename; no guessed path is used")
        self.click(self.find(lambda n: n.get("text", "").lower() in ("save", "保存") and n.get("clickable") == "true"))
        return "/sdcard/Download/" + name

    def select(self, filename):
        self.downloads()
        for _ in range(20):
            tree = self.ui.tree()
            nodes = [n for n in tree.iter("node") if re.fullmatch(r".*documentsui", n.get("package", ""))]
            matches = [n for n in nodes if n.get("text") == filename]
            if len(matches) > 1:
                raise ValueError("Ambiguous backup filename")
            if matches:
                self.click(matches[0])
                return
            panes = [n for n in nodes if n.get("scrollable") == "true" and
                     n.get("resource-id", "").endswith(":id/dir_list")]
            if len(panes) != 1:
                raise ValueError("Cannot identify one document list to scroll")
            x1, y1, x2, y2 = self.ui.bounds(panes[0])
            self.adb.run("scroll-document-list", "shell", "input", "swipe", (x1+x2)//2,
                         int(y1+(y2-y1)*.85), (x1+x2)//2, int(y1+(y2-y1)*.2), "400")
        raise ValueError("Backup filename was not observed after scrolling")


def create_invalid_files(source, directory):
    """Synthetic test inputs only; never a recovery or repair operation."""
    directory.mkdir()
    with zipfile.ZipFile(source) as archive:
        manifest = json.loads(archive.read("manifest.json"))
        payload = archive.read("learning-data.json")
    cases = {}
    for name, update in (("wrong-package", {"applicationId": "invalid.example"}),
                         ("wrong-format", {"formatVersion": 99}),
                         ("wrong-database", {"databaseVersion": 99}),
                         ("wrong-checksum", {"payloadSha256": "0" * 64}),
                         ("oversize-manifest", {}), ("oversize-payload", {})):
        current = dict(manifest, **update)
        data = payload + b" " * (32 * 1024 * 1024 + 1 - len(payload)) if name == "oversize-payload" else payload
        if name == "oversize-payload":
            current["payloadSha256"] = hashlib.sha256(data).hexdigest()
        raw = json.dumps(current).encode()
        if name == "oversize-manifest":
            raw += b" " * (64 * 1024 + 1 - len(raw))
        path = directory / (name + ".zip")
        with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            archive.writestr("manifest.json", raw)
            archive.writestr("learning-data.json", data)
        cases[name] = path
    truncated = directory / "truncated.zip"
    truncated.write_bytes(source.read_bytes()[:32])
    cases["truncated"] = truncated
    oversized = directory / "oversize-archive.zip"
    with oversized.open("wb") as stream:
        stream.write(source.read_bytes())
        stream.truncate(32 * 1024 * 1024 + 1)
    cases["oversize-archive"] = oversized
    return cases


class Exercise:
    def __init__(self, args, metadata):
        self.args, self.build = args, metadata
        self.adb = Adb(args.serial, args.output / "commands", args.adb)
        self.ui, self.picker = RecoveryUi(self.adb), Downloads(self.adb)
        self.report = {"passed": False, "device_kind": "emulator", "build": metadata,
                       "recorded_at": datetime.now(timezone.utc).isoformat(),
                       "guide_sha256": sha256(GUIDE), "scenarios": [], "commands": self.adb.commands}

    def record(self, name, kind, **evidence):
        self.report["scenarios"].append(dict(name=name, kind=kind, passed=True, **evidence))
        write_json(self.args.output / "progress.json", self.report)
        print(name + ": passed", flush=True)

    def snapshot(self, name):
        self.adb.stop()
        return self.adb.snapshot(self.args.output / name)

    def settings(self):
        self.adb.launch()
        self.ui.click("设置")

    def wait_for_preferences_change(self, previous):
        # The UI launches an asynchronous DataStore write. Do not force-stop it
        # immediately after the tap, or retry the tap to manufacture a result.
        for _ in range(40):
            current = self.adb.run("observe-preferences-write", "exec-out", "run-as", PACKAGE,
                                   "cat", "files/datastore/display.preferences_pb", binary=True)
            if hashlib.sha256(current).hexdigest() != previous:
                return
            time.sleep(.25)
        raise ValueError("Receiver display preference did not persist after the observed tap")

    def instrument(self, name, methods, expected=1, extra=()):
        output = self.adb.run(name, "shell", "am", "instrument", "-w", "-r", "-e", "class",
                              methods, *extra, RUNNER, timeout=600)
        if not instrumentation_passed(output, expected):
            self.adb.commands[-1]["passed"] = False
            raise ValueError(name + ": missing, failed or skipped instrumentation")
        self.record(name, "instrumentation", tests=expected, log=self.adb.commands[-1]["log"])

    def preview(self, archive, source, local):
        self.adb.run("copy-synthetic-backup", "push", archive, "/sdcard/Download/p305-recovery.zip")
        copied = self.adb.run("verify-copied-backup", "exec-out", "cat", "/sdcard/Download/p305-recovery.zip", binary=True)
        if hashlib.sha256(copied).hexdigest() != sha256(archive):
            raise ValueError("Selected file differs from retained backup")
        self.settings()
        self.ui.click("选择备份并恢复", scroll=True)
        self.picker.select("p305-recovery.zip")
        self.ui.expect("备份预览")
        self.ui.expect("来源版本：0.2.0（7）")
        self.ui.expect("兼容：备份格式 1 · 数据库 2")
        manifest, _ = verify_archive(archive)
        for label, counts in (("备份中", manifest["counts"]), ("本机当前", {
                "drafts": len(local["tables"]["drafts"]["rows"]), "attempts": len(local["tables"]["attempts"]["rows"]),
                "annotations": len(local["tables"]["annotations"]["rows"]),
                "annotationVersions": len(local["tables"]["annotation_versions"]["rows"])})):
            self.ui.expect(f"{label}：{counts['drafts']} 份草稿、{counts['attempts']} 条历史、{counts['annotations']} 条批注、{counts['annotationVersions']} 个文章版本")
        return dict(source, preferences_sha256=local["preferences_sha256"])

    def restore(self, name, archive, source, local):
        expected = self.preview(archive, source, local)
        self.ui.click("恢复此备份", scroll=True)
        self.ui.expect("确认完整覆盖学习数据？")
        self.ui.click("确认覆盖并恢复")
        self.ui.expect("学习数据已完整恢复")
        self.adb.screenshot(name)
        restored = self.snapshot(name + "-database")
        comparison = compare_snapshots(expected, restored)
        verify_export(archive, restored, self.build)
        self.adb.launch()
        self.ui.expect("今天，读懂一篇。")
        restarted = self.snapshot(name + "-restart")
        self.record(name, "system-picker", guide_steps=["G5", "G6", "G7", "G8"],
                    comparison=comparison, restart=compare_snapshots(restored, restarted), archive_sha256=sha256(archive))
        return restarted

    def journey(self):
        self.instrument("seed-and-test-provider-export", "org.ielts.evo.android.BackupUiTest#systemPickerCancelRecreationAndSavePreserveAllData")
        before = self.snapshot("source-before-export")
        self.settings()
        self.ui.click("导出备份", scroll=True)
        location = self.picker.save()
        self.ui.expect("备份已保存并验证")
        self.adb.screenshot("downloads-export-verified")
        archive = self.args.output / "stable-export.zip"
        archive.write_bytes(self.adb.run("read-downloads-export", "exec-out", "cat", location, binary=True))
        source = self.snapshot("source")
        self.record("downloads-export", "system-picker", guide_steps=["G1", "G2", "G3", "G4"],
                    export=verify_export(archive, source, self.build), comparison=compare_snapshots(before, source))
        self.instrument("different-local-seed", "org.ielts.evo.android.ProcessPersistenceTest#seed")
        self.settings()
        self.ui.click("深色", scroll=True)
        self.wait_for_preferences_change(source["preferences_sha256"])
        local = self.snapshot("different-local")
        if local["tables"] == source["tables"] or local["preferences_sha256"] == source["preferences_sha256"]:
            raise ValueError("Recovery must exercise different local data and preferences")
        self.preview(archive, source, local)
        self.ui.click("恢复此备份", scroll=True)
        self.ui.click("返回核对")
        self.ui.click("取消恢复", scroll=True)
        self.ui.expect("已取消恢复")
        cancelled = self.snapshot("cancelled")
        self.record("preview-and-confirmation-cancel", "system-picker", guide_steps=["G5", "G6"], comparison=compare_snapshots(local, cancelled))
        restored = self.restore("different-local-restore", archive, source, local)
        self.restore("idempotent-restore", archive, source, restored)
        # This emulator was verified before any install/seed; never target a real device.
        self.adb.run("remove-test-owned-app", "uninstall", PACKAGE)
        self.adb.run("fresh-stable-install", "install", "-t", self.args.apk.resolve(), timeout=120)
        self.adb.installed(APK)
        self.settings()
        fresh = self.snapshot("fresh-install")
        if any(table["rows"] for table in fresh["tables"].values()):
            raise ValueError("Fresh installation must contain no learning data")
        restored = self.restore("fresh-install-restore", archive, source, fresh)
        for name, path in create_invalid_files(archive, self.args.output / "invalid-inputs").items():
            filename = "p305-" + name + ".zip"
            destination = "/sdcard/Download/" + filename
            self.adb.run("push-invalid-backup", "push", path, destination)
            transferred = self.adb.run("readback-invalid-backup", "exec-out", "cat", destination, binary=True)
            transferred_digest = hashlib.sha256(transferred).hexdigest()
            if transferred_digest != sha256(path):
                raise ValueError("Rejected file transport differs from the intended test input")
            self.settings()
            self.ui.click("选择备份并恢复", scroll=True)
            self.picker.select(filename)
            self.ui.expect("学习数据未改变")
            expected_message = ("超过当前恢复大小上限" if name.startswith("oversize") else
                                "此备份来自其他应用包" if name == "wrong-package" else
                                "此备份格式或数据库版本不受支持" if name in ("wrong-format", "wrong-database") else
                                "备份无法读取或内容无效")
            self.ui.expect(expected_message)
            after = self.snapshot("reject-" + name)
            self.record("reject-" + name, "system-picker", input_sha256=sha256(path),
                        transferred_sha256=transferred_digest, message=expected_message, comparison=compare_snapshots(restored, after))

    def faults(self):
        for name, class_name, count in (("export-faults", "BackupViewModelTest", 4),
                                       ("restore-coordination", "RestoreViewModelTest", 7),
                                       ("transaction-failures", "RestoreRepositoryTest", 5),
                                       ("restore-picker-empty-and-failures", "RestoreUiTest", 3)):
            self.instrument(name, "org.ielts.evo.android." + class_name, count)
        self.instrument("export-provider-failures", "org.ielts.evo.android.BackupUiTest#providerFailuresRemainRetryableAndNeverAlterLearningData")
        for stage in ("reading", "transaction", "committed"):
            extra = ("-e", "restoreStage", stage)
            self.instrument(stage + "-seed", "org.ielts.evo.android.RestoreProcessTest#seed", extra=extra)
            self.adb.stop()
            def run(label, *command):
                return self.adb.run(label, *command)
            observation = interrupt_restore(self.adb.executable, self.args.serial, self.args.output, stage, run)
            self.record(stage + "-interruption", "observed-process-termination", observation=observation)
            self.instrument(stage + "-independent-restart", "org.ielts.evo.android.RestoreProcessTest#verifyRestart", extra=extra)

    def layout(self):
        original = self.adb.run("font-before", "shell", "settings", "get", "system", "font_scale")
        try:
            self.adb.run("large-font", "shell", "settings", "put", "system", "font_scale", "2.0")
            self.instrument("dark-large-font-both-orientations", ",".join("org.ielts.evo.android." + name for name in (
                "BackupUiTest#backupControlsRemainUsable", "RestoreUiTest#restoreControlsRemainUsable")), 2)
        finally:
            command = ("delete", "system", "font_scale") if original == "null" else ("put", "system", "font_scale", original)
            self.adb.run("restore-font", "shell", "settings", *command)
            if self.adb.run("verify-font", "shell", "settings", "get", "system", "font_scale") != original:
                raise ValueError("Font setting cleanup failed")

    def recovery_warnings(self):
        # Synthetic fault injection only, after execute() has verified a fresh
        # emulator. No user backup is edited and no application code is changed.
        before = self.snapshot("warning-baseline")
        for name, payload, message in (
                ("unknown-operation-state", json.dumps({"id": "p305-unknown", "before": "0"*64, "after": "1"*64}),
                 "当前数据与操作记录不同"),
                ("unreadable-operation-record", "{invalid", "无法核验上次恢复或清理临时文件")):
            self.adb.run("inject-" + name, "shell", "run-as", PACKAGE, "sh", "-c",
                         "'cat > files/restore-operation.json'", input_bytes=payload.encode())
            try:
                self.adb.launch()
                if name == "unknown-operation-state":
                    self.ui.expect(message)
                    self.ui.click("前往备份设置")
                else:
                    self.ui.click("设置")
                self.ui.nodes(lambda node: message in self.ui.text(node), scroll=True)
                self.adb.screenshot(name)
                after = self.snapshot(name)
                self.record(name, "fault-injection", message=message, comparison=compare_snapshots(before, after))
            finally:
                self.adb.stop()
                self.adb.run("remove-synthetic-operation-record", "shell", "run-as", PACKAGE,
                             "rm", "-f", "files/restore-operation.json")
        source = snapshot_summary(before)  # Keep this evidence distinct from a normal restore.
        archive = self.args.output / "stable-export.zip"
        original = json.loads((self.args.output / "source/rows.json").read_text(encoding="utf-8"))
        expected = self.preview(archive, original, before)
        directory = "cache/learning-restore-staging"
        mode = self.adb.run("staging-mode", "shell", "run-as", PACKAGE, "stat", "-c", "%a", directory)
        if not re.fullmatch(r"[0-7]{3,4}", mode):
            raise ValueError("Cannot preserve staging directory permissions")
        app_directory = self.adb.run("staging-app-directory", "shell", "run-as", PACKAGE, "pwd")
        if app_directory not in ("/data/data/" + PACKAGE, "/data/user/0/" + PACKAGE):
            raise ValueError("Unexpected test application directory")
        try:
            self.adb.run("inject-staging-cleanup-denial", "shell", "run-as", PACKAGE, "chmod", "500", directory)
            self.ui.click("恢复此备份", scroll=True)
            self.ui.click("确认覆盖并恢复")
            self.ui.expect("学习数据已完整恢复")
            self.ui.expect("临时文件未能清理")
            self.adb.screenshot("committed-cleanup-warning")
            restored = self.snapshot("committed-cleanup-warning")
            comparison = compare_snapshots(expected, restored)
        finally:
            # Android cache directories can inherit setgid (e.g. 2700). The
            # verified rooted emulator restores those bits as well as rwx bits.
            self.adb.run("restore-staging-mode", "shell", "chmod", mode, app_directory + "/" + directory)
            if self.adb.run("verify-staging-mode", "shell", "run-as", PACKAGE, "stat", "-c", "%a", directory) != mode:
                raise ValueError("Staging permission cleanup failed")
        self.settings()
        self.ui.nodes(self.ui.text_is("选择备份并恢复"), scroll=True)
        if self.adb.run("verify-staging-cleaned", "shell", "run-as", PACKAGE, "ls", "-A", directory):
            raise ValueError("Restart did not clean the retained staging file")
        restarted = self.snapshot("cleanup-warning-restart")
        self.record("committed-cleanup-warning", "fault-injection", before=source,
                    comparison=comparison, restart=compare_snapshots(restored, restarted))

    def execute(self):
        try:
            self.report["device"] = self.adb.identify("emulator")
            if self.report["device"]["sdk"] not in ("26", "37"):
                raise ValueError("This guide exercise requires API 26 or 37")
            preparation = prepare_rooted_emulator(self.adb.executable, self.args.serial, self.args.output)
            self.report["preparation"] = preparation
            if not preparation["passed"]:
                raise ValueError("Disposable emulator preparation failed")
            if self.adb.run("initial-package", "shell", "pm", "path", PACKAGE, missing=True):
                raise ValueError("Start with a fresh disposable emulator without the preview installed")
            self.adb.run("install-stable", "install", "-t", self.args.apk.resolve(), timeout=120)
            self.adb.run("install-original-tests", "install", "-t", self.args.test_apk.resolve(), timeout=120)
            self.adb.installed(APK)
            window = {"name": "emulator-window", "passed": False}
            self.report["window"] = window
            prepare_emulator_window(lambda label, *cmd: self.adb.run(label, *cmd), self.report["device"]["sdk"], window)
            self.journey()
            self.faults()
            self.recovery_warnings()
            self.layout()
            self.adb.run("test-screenshots", "pull", f"/sdcard/Android/data/{PACKAGE}/files/screenshots", self.args.output)
            self.report["passed"] = all(item["passed"] for item in self.adb.commands)
        except Exception as error:
            self.report["error"] = f"{type(error).__name__}: {error}"
            try:
                self.adb.screenshot("failure")
            except Exception:
                pass
            raise
        finally:
            self.report["guide_sha256_after"] = sha256(GUIDE)
            if self.report["guide_sha256_after"] != self.report["guide_sha256"]:
                self.report["passed"] = False
                self.report["error"] = "Guide changed during the exercise; review and repeat the affected steps"
            write_json(self.args.output / "recovery-report.json", self.report)
        if not self.report["passed"]:
            raise RuntimeError("Recovery evidence is incomplete or failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    parser.add_argument("--adb")
    for name in ("apk", "test-apk", "build-info", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"emulator-\d+", args.serial):
        parser.error("Only an explicitly selected disposable emulator is allowed")
    metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
    validate_originals(args.apk, args.test_apk, metadata)
    args.output.mkdir(parents=True, exist_ok=False)
    Exercise(args, metadata).execute()


if __name__ == "__main__":
    main()
