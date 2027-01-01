#!/usr/bin/env python3
"""Export in the candidate, then verify compatibility or rejection in an original receiver."""
import argparse
import json
from pathlib import Path
import re
import time

from backup_compatibility import STATISTICS_TABLE_CATEGORIES, read_export, transfer_export, verify_export
from learning_data_contract import RECEIVER_BASELINES as RESTORE_BASELINES, receiver_accepts
from run_dictation_checks import instrument
from upgrade_support import (Adb, PACKAGE, baselines, compare_snapshots, database_snapshot,
                             snapshot_summary, validate_baseline, validate_target, write_json)
from verify_physical_upgrade_ui import Ui


class Picker:
    def __init__(self, adb):
        self.adb, self.ui = adb, Ui(adb)

    def find(self, predicate, optional=False):
        for _ in range(3 if optional else 12):
            nodes = [node for node in self.ui.tree().iter("node")
                     if re.fullmatch(r".*documentsui", node.get("package", "")) and predicate(node)]
            if len(nodes) > 1:
                raise ValueError("Document picker target is ambiguous")
            if nodes:
                self.ui.bounds(nodes[0])
                return nodes[0]
            time.sleep(1)
        if not optional:
            raise ValueError("Required system document picker control was not observed")

    def click(self, node):
        x1, y1, x2, y2 = self.ui.bounds(node)
        self.adb.run("picker-tap-observed-node", "shell", "input", "tap", (x1+x2)//2, (y1+y2)//2)

    def select(self):
        # Reopening DocumentsUI can expose the same provider name in its toolbar
        # and breadcrumb. Only the navigation drawer's title is a root choice.
        root_entry = lambda node: (node.get("text") == "EVO backup tests" and
                                   node.get("resource-id") == "android:id/title")
        root = self.find(root_entry, optional=True)
        if root is None:
            self.click(self.find(lambda node: node.get("content-desc", "").lower() in
                                 ("show roots", "open navigation drawer")))
            root = self.find(root_entry)
        self.click(root)
        list_view = self.find(lambda node: node.get("content-desc") == "List view", optional=True)
        if list_view is not None:
            self.click(list_view)
            self.find(lambda node: node.get("content-desc") == "Grid view")
        self.click(self.find(lambda node: node.get("text") == "P3-03 compatibility.zip"))


def counts_description(counts):
    labels = (("drafts", "份单篇草稿"), ("attempts", "条单篇历史"), ("annotations", "条批注"),
              ("annotationVersions", "个文章版本"), ("setDrafts", "份套题草稿"), ("setAttempts", "条套题历史"),
              ("mistakeSources", "份错题来源"), ("mistakes", "条错题"), ("reviewDrafts", "份重练草稿"),
              ("reviewAttempts", "次重练结果"), ("vocabulary", "条词汇"), ("dictationDrafts", "份听写草稿"),
              ("dictationAttempts", "次听写结果"), ("vocabularyStudy", "次词汇计时"))
    return "、".join(f"{counts[key]} {label}" for key, label in labels)


def fresh_install(adb, apk, test_apk, expected_hash):
    if adb.run("initial-package", "shell", "pm", "path", PACKAGE, missing=True):
        raise ValueError("Use a fresh emulator with no application installed; downgrade is forbidden")
    adb.run("install-app", "install", "-t", apk.resolve(), timeout=120)
    adb.run("install-original-tests", "install", "-t", test_apk.resolve(), timeout=120)
    return adb.installed(expected_hash)


def export_candidate(args, adb, report):
    metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
    validate_target(args.apk, metadata, max(spec["version_code"] for spec in baselines()["baselines"].values()), args.test_apk)
    report["build"] = metadata
    report["installed"] = fresh_install(adb, args.apk, args.test_apk, metadata["apk_sha256"])
    report["window_preflight"] = adb.prepare_window(report["device"]["sdk"])
    instrument(adb, "export-in-candidate", "BackupUiTest#systemPickerCancelRecreationAndSavePreserveAllData", learningDataExport="true")
    adb.stop()
    source = adb.snapshot(args.output / "database")
    archive = args.output / "candidate-export.zip"
    read_export(adb, archive)
    report["export"] = verify_export(archive, source, metadata)


def restore_original(args, adb, report):
    source_report = json.loads((args.source / "source-report.json").read_text(encoding="utf-8"))
    source = database_snapshot(args.source / "database")
    metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
    validate_target(args.apk, metadata, max(spec["version_code"] for spec in baselines()["baselines"].values()), args.test_apk)
    if (not source_report.get("passed") or source_report.get("build") != metadata or
            source_report.get("device", {}).get("sdk") != report["device"]["sdk"] or
            not source_report.get("commands") or not all(row["passed"] for row in source_report["commands"])):
        raise ValueError("Candidate export evidence is failed or belongs to another build/API")
    archive = args.source / "candidate-export.zip"
    export = verify_export(archive, source, metadata)
    if source_report["export"] != export:
        raise ValueError("Original export evidence or archive changed after collection")
    receiver = args.receiver_baseline
    spec = validate_baseline(receiver, args.baseline_apk, args.baseline_test_apk)
    report.update(source_build=metadata, receiver_baseline=receiver, receiver_build=spec,
                  direction="candidate-to-" + receiver, source_report=source_report, source_export=export)
    report["installed_receiver"] = fresh_install(adb, args.baseline_apk, args.baseline_test_apk, spec["apk_sha256"])
    report["window_preflight"] = adb.prepare_window(report["device"]["sdk"])
    adb.instrument("seed-in-original-receiver", "org.ielts.evo.android." + (
        "StatisticsProcessTest#seed" if receiver == "p4-beta5" else "ProcessPersistenceTest#seed"), receiver)
    report["transferred_archive_sha256"] = transfer_export(adb, archive)
    ui = Ui(adb)
    adb.launch()
    ui.click("设置")
    ui.click("深色", scroll=True)
    ui.tree()  # A fresh hierarchy after the preference action has settled.
    adb.stop()
    before = adb.snapshot(args.output / "before")
    if (before["tables"] == source["tables"] or before["preferences_sha256"] is None or
            before["preferences_sha256"] == source["preferences_sha256"]):
        raise ValueError("Receiver must have different learning data and local appearance preferences")
    report["before"] = snapshot_summary(before)

    compatible = receiver_accepts(receiver, export["manifest"]["formatVersion"], export["manifest"]["databaseVersion"])
    report["expected_outcome"] = "restored" if compatible else "rejected"
    if compatible and any(not before["tables"][table]["rows"] or before["tables"][table] == source["tables"][table]
                          for table in STATISTICS_TABLE_CATEGORIES):
        raise ValueError("Same-format receiver must distinguish every populated learning category")
    if not compatible:
        if not all(export["manifest"]["counts"][category] > 0 for category in ("setDrafts", "setAttempts", "mistakeSources", "mistakes", "reviewDrafts", "reviewAttempts", "vocabulary", "dictationDrafts", "dictationAttempts", "vocabularyStudy")):
            raise ValueError("New-format rejection must exercise real set and review records")
        adb.launch()
        ui.click("设置")
        ui.click("选择备份并恢复", scroll=True)
        Picker(adb).select()
        message = ("此备份格式或数据库版本不受支持，支持格式 1／数据库 2、格式 2／数据库 3、格式 3／数据库 4、格式 4／数据库 5、格式 5／数据库 6。" if receiver == "p4-beta4" else
                   "此备份格式或数据库版本不受支持，支持格式 1／数据库 2、格式 2／数据库 3、格式 3／数据库 4、格式 4／数据库 5。" if receiver == "p4-beta3" else
                   "此备份格式或数据库版本不受支持，支持格式 1／数据库 2、格式 2／数据库 3、格式 3／数据库 4。" if receiver == "p4-beta2" else
                   "此备份格式或数据库版本不受支持，支持格式 1／数据库 2，以及格式 2／数据库 3。" if receiver == "p4-beta1" else
                   "此备份格式或数据库版本不受支持，当前支持格式 1、数据库 2。")
        ui.nodes(lambda node: message in ui.text(node), scroll=True)
        adb.screenshot(receiver + "-unsupported-format")
        adb.stop()
        rejected = adb.snapshot(args.output / "rejected")
        report["rejection_comparison"] = compare_snapshots(before, rejected, target_version=spec["room_version"])
        report["rejection_observed"] = True
        report["rejection_message"] = message
        adb.launch()
        ui.expect("今天，读懂一篇。")
        adb.stop()
        report["restart_comparison"] = compare_snapshots(before, adb.snapshot(args.output / "restart"), target_version=spec["room_version"])
        return

    def preview():
        adb.launch()
        ui.click("设置")
        ui.click("选择备份并恢复", scroll=True)
        Picker(adb).select()
        ui.expect("备份预览")
        ui.expect(f"来源版本：{metadata['version_name']}（{metadata['version_code']}）")
        manifest = export["manifest"]
        ui.expect(f"兼容：备份格式 {manifest['formatVersion']} · 数据库 {manifest['databaseVersion']}")
        local_counts = {category: len(before["tables"][table]["rows"]) for table, category in STATISTICS_TABLE_CATEGORIES.items()}
        for label, counts in (("备份中", manifest["counts"]), ("将恢复", manifest["counts"]), ("本机当前", local_counts)):
            expected_text = label + "：" + counts_description(counts)
            ui.nodes(lambda node: expected_text in ui.text(node), scroll=True)
        report["preview_counts"] = dict(archive=manifest["counts"], target=manifest["counts"], local=local_counts)
        ui.click("恢复此备份", scroll=True)
        ui.expect("确认完整覆盖学习数据？")

    preview()
    adb.screenshot(receiver + "-confirmation")
    ui.click("返回核对")
    ui.click("取消恢复", scroll=True)
    ui.expect("已取消恢复")
    adb.stop()
    report["cancel_comparison"] = compare_snapshots(before, adb.snapshot(args.output / "cancelled"), target_version=spec["room_version"])
    preview()
    ui.click("确认覆盖并恢复")
    ui.expect("学习数据已完整恢复")
    adb.screenshot(receiver + "-restored")
    adb.stop()
    restored = adb.snapshot(args.output / "restored")
    expected = dict(source, preferences_sha256=before["preferences_sha256"])
    report["restore_comparison"] = compare_snapshots(expected, restored, target_version=spec["room_version"])
    report["restored_export"] = verify_export(archive, restored, metadata)
    adb.launch()
    ui.expect("今天，读懂一篇。")
    adb.stop()
    restarted = adb.snapshot(args.output / "restart")
    report["restart_comparison"] = compare_snapshots(restored, restarted, target_version=spec["room_version"])
    report["restart_export"] = verify_export(archive, restarted, metadata)
    report["restoration_observed"] = True


def execute(args):
    if not args.serial.startswith("emulator-"):
        raise ValueError("Backup compatibility requires an explicitly selected disposable emulator")
    args.output.mkdir(parents=True, exist_ok=False)
    adb = Adb(args.serial, args.output / "logs", args.adb)
    report = {"device_kind": "emulator", "stage": args.stage, "passed": False, "commands": adb.commands}
    try:
        report["device"] = adb.identify("emulator")
        if report["device"]["sdk"] not in ("26", "37"):
            raise ValueError("Compatibility acceptance requires API 26 or API 37")
        if args.stage == "export":
            export_candidate(args, adb, report)
        else:
            restore_original(args, adb, report)
        report["passed"] = True
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
        try:
            adb.screenshot("failure")
        except Exception:
            pass
        raise
    finally:
        try:
            adb.run("logcat", "logcat", "-d", "-t", "1500")
        except Exception as error:
            report["passed"] = False
            report["diagnostic_error"] = str(error)
        name = "source-report.json" if args.stage == "export" else "backup-compatibility-report.json"
        write_json(args.output / name, report)
    if not report["passed"]:
        raise RuntimeError("Compatibility verification or diagnostics failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="stage", required=True)
    for name in ("export", "restore"):
        stage = subparsers.add_parser(name)
        stage.add_argument("--serial", required=True)
        stage.add_argument("--adb")
        for field in ("apk", "test-apk", "build-info", "output"):
            stage.add_argument("--" + field, type=Path, required=True)
        if name == "restore":
            stage.add_argument("--receiver-baseline", choices=RESTORE_BASELINES, default="p3-beta4")
            for field in ("source", "baseline-apk", "baseline-test-apk"):
                stage.add_argument("--" + field, type=Path, required=True)
    execute(parser.parse_args())


if __name__ == "__main__":
    main()
