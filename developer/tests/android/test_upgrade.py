import argparse
from contextlib import closing
import copy
import json
from itertools import product
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, patch

import build_info
import create_beta_kit
import collect_upgrade_evidence
import download_upgrade_baseline
import run_upgrade_checks
import upgrade_support as upgrade
import verify_physical_upgrade_ui
from backup_compatibility import EXPORT_BASELINES, RESTORE_BASELINES, TABLE_CATEGORIES

SCHEMAS = Path(__file__).resolve().parents[3] / "apps/android/app/schemas/org.ielts.evo.android.data.EvoDatabase"


def summary():
    return {"room_version": 2, "room_identity_hash": upgrade.ROOM_IDENTITIES[2], "preferences_sha256": "c" * 64,
            "tables": {table: {"rows": 1, "sha256": "d" * 64} for table in TABLE_CATEGORIES}}


def exported(producer, snapshot=None):
    snapshot = snapshot or summary()
    return {"passed": True, "archive_sha256": "a" * 64, "payload_sha256": "b" * 64, "database": snapshot,
            "manifest": {"applicationId": upgrade.PACKAGE, "versionName": producer["version_name"],
                         "versionCode": producer["version_code"], "format": "evo-learning-backup", "formatVersion": 1,
                         "databaseVersion": 2, "payloadSha256": "b" * 64,
                         "counts": {category: snapshot["tables"][table]["rows"] for table, category in TABLE_CATEGORIES.items()}}}


def reverse_reports(root, metadata):
    root.mkdir()
    for api, receiver in product(("26", "37"), RESTORE_BASELINES):
        source = exported(metadata)
        before = summary()
        before["tables"]["attempts"]["rows"] = 2
        before["preferences_sha256"] = "e" * 64
        expected = dict(source["database"], preferences_sha256=before["preferences_sha256"])
        restored = dict(source, database=expected)
        report = {"passed": True, "device_kind": "emulator", "device": {"sdk": api},
                  "direction": "candidate-to-" + receiver, "receiver_baseline": receiver, "source_build": metadata,
                  "receiver_build": upgrade.baselines()["baselines"][receiver], "source_export": source,
                  "source_report": {"passed": True, "device": {"sdk": api}, "build": metadata, "export": source,
                                    "commands": [{"name": name, "passed": True} for name in ("initial-package", "export-in-candidate")]},
                  "commands": [{"name": name, "passed": True} for name in
                               ("initial-package", "seed-in-original-receiver", "readback-transferred-document")],
                  "transferred_archive_sha256": source["archive_sha256"], "before": before,
                  "cancel_comparison": {"passed": True, "before": before, "after": before},
                  "restore_comparison": {"passed": True, "before": expected, "after": expected},
                  "restart_comparison": {"passed": True, "before": expected, "after": expected},
                  "restored_export": restored, "restart_export": restored}
        directory = root / (api + "-" + receiver)
        directory.mkdir()
        (directory / "backup-compatibility-report.json").write_text(json.dumps(report), encoding="utf-8")


class UpgradeTests(unittest.TestCase):
    def test_physical_ui_rejects_stale_hierarchy_after_failed_dump(self):
        adb = Mock()
        adb.run.return_value = "ERROR: could not get idle state."
        with patch("verify_physical_upgrade_ui.time.sleep"), self.assertRaisesRegex(ValueError, "refusing to reuse"):
            verify_physical_upgrade_ui.Ui(adb).tree()
        self.assertEqual(3, adb.run.call_count)
        self.assertTrue(all(call.args[0] == "ui-dump" for call in adb.run.call_args_list))
        self.assertEqual(3, len({call.args[-1] for call in adb.run.call_args_list}))
        adb.reset_mock()
        adb.run.side_effect = ["ERROR: could not get idle state.",
                              "UI hierarchy dumped to: /sdcard/evo-p205-ui-2.xml", '<hierarchy rotation="0"/>']
        with patch("verify_physical_upgrade_ui.time.sleep"):
            self.assertEqual("0", verify_physical_upgrade_ui.Ui(adb).tree().get("rotation"))
        self.assertEqual(3, adb.run.call_count)
        self.assertEqual(("ui-tree", "exec-out", "cat", "/sdcard/evo-p205-ui-2.xml"), adb.run.call_args_list[2].args)

    def test_physical_ui_selects_an_annotated_content_snapshot(self):
        asset = {"id": "article", "passage": ["original"]}
        revised = {"id": "article", "passage": ["changed"]}
        latest = {"id": "new", "attemptJson": json.dumps({"asset": revised})}
        annotated = {"id": "old", "attemptJson": json.dumps({"asset": asset})}
        versions = {"v1": {"assetJson": json.dumps(asset)}}
        notes = [{"versionId": "v1"}]
        self.assertEqual(annotated, verify_physical_upgrade_ui.annotated_history([latest, annotated], versions, notes))
        self.assertEqual(latest, verify_physical_upgrade_ui.annotated_history([latest], versions, notes))
        with self.assertRaisesRegex(ValueError, "Existing history"):
            verify_physical_upgrade_ui.annotated_history([], versions, notes)

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def database(self, version=2, name="snapshot"):
        directory = self.root / name / "databases"
        directory.mkdir(parents=True)
        database = directory / "evo-reading.db"
        schema = json.loads((SCHEMAS / f"{version}.json").read_text())["database"]
        with closing(sqlite3.connect(database)) as connection, connection:
            for entity in schema["entities"]:
                connection.execute(entity["createSql"].replace("${TABLE_NAME}", entity["tableName"]))
                for index in entity.get("indices", []):
                    connection.execute(index["createSql"].replace("${TABLE_NAME}", entity["tableName"]))
            for query in schema["setupQueries"]:
                connection.execute(query)
            connection.execute(f"PRAGMA user_version={version}")
            connection.execute("INSERT INTO drafts VALUES ('asset', 'draft', 3, 'time', '{\"answers\":{\"q1\":[\"kept\"]}}', '{\"title\":\"Old\"}')")
            connection.execute("INSERT INTO attempts VALUES ('attempt', 'asset', 'Old', 'time', 1, 13, 42000, '{\"score\":1}')")
        return directory.parent

    def test_actual_exported_schema_identities_are_pinned(self):
        for version, identity in upgrade.ROOM_IDENTITIES.items():
            self.assertEqual(identity, json.loads((SCHEMAS / f"{version}.json").read_text())["database"]["identityHash"])

    def test_version_three_preserves_old_columns_and_fingerprints_both_new_tables(self):
        for old in (1, 2):
            before = upgrade.database_snapshot(self.database(old, f"old-{old}"))
            after = upgrade.database_snapshot(self.database(3, f"new-{old}"))
            self.assertTrue(upgrade.compare_snapshots(before, after, target_version=3)["passed"])
            self.assertEqual(set(list(upgrade.TABLE_KEYS)[:6]), set(after["tables"]))
            for table in ("set_drafts", "set_attempts"):
                changed = copy.deepcopy(after)
                changed["tables"][table]["rows"] = [["unexpected"]]
                with self.assertRaises(ValueError):
                    upgrade.compare_snapshots(before, changed, target_version=3)
                with self.assertRaises(ValueError):
                    upgrade.compare_snapshots(after, changed, target_version=3)

    def test_schema_one_upgrade_preserves_every_business_column(self):
        before = upgrade.database_snapshot(self.database(1, "old"))
        after = upgrade.database_snapshot(self.database(2, "new"))
        self.assertTrue(upgrade.compare_snapshots(before, after)["passed"])
        for table, values in before["tables"].items():
            for index in range(len(values["columns"])):
                changed = copy.deepcopy(after)
                changed["tables"][table]["rows"][0][index] = "changed"
                with self.subTest(table=table, column=values["columns"][index]), self.assertRaises(ValueError):
                    upgrade.compare_snapshots(before, changed)

    def test_schema_two_annotations_and_preferences_are_not_ignored(self):
        directory = self.database()
        with closing(sqlite3.connect(directory / "databases/evo-reading.db")) as connection, connection:
            connection.execute("INSERT INTO annotation_versions VALUES ('version', 'asset', 'Old', 'time', '{}')")
            connection.execute("INSERT INTO annotations VALUES ('note', 'version', 0, 0, 4, 'text', 'saved', 'time', 'time', 0)")
        before = upgrade.database_snapshot(directory)
        for table in ("annotations", "annotation_versions"):
            for column in range(len(before["tables"][table]["columns"])):
                after = copy.deepcopy(before)
                after["tables"][table]["rows"][0][column] = "changed"
                with self.subTest(table=table, column=column), self.assertRaises(ValueError):
                    upgrade.compare_snapshots(before, after)
        after = copy.deepcopy(before)
        after["preferences_sha256"] = "changed"
        with self.assertRaises(ValueError):
            upgrade.compare_snapshots(before, after)

    def test_snapshot_includes_uncheckpointed_wal(self):
        directory = self.database()
        connection = sqlite3.connect(directory / "databases/evo-reading.db")
        self.addCleanup(connection.close)
        connection.execute("PRAGMA journal_mode=WAL")
        connection.execute("PRAGMA wal_autocheckpoint=0")
        connection.execute("UPDATE drafts SET revision=99")
        connection.commit()
        snapshot = upgrade.database_snapshot(directory)
        self.assertEqual(99, snapshot["tables"]["drafts"]["rows"][0][2])

    def test_snapshot_reads_files_when_android_requires_shell_builtin_test(self):
        source = self.database()
        adb = upgrade.Adb("emulator-5554", self.root / "logs", "adb")
        def old_android(label, *args, **kwargs):
            entry = {"returncode": 0}
            adb.commands.append(entry)
            if label == "snapshot-stopped":
                return ""
            if label.startswith("exists-"):
                if args[-3:-1] != ("sh", "-c"):
                    raise RuntimeError("run-as: exec failed for test: Permission denied")
                self.assertTrue(args[-1].startswith("'test -f ") and args[-1].endswith("'"))
                relative = args[-1][1:-1].removeprefix("test -f ")
                entry["returncode"] = 0 if (source / relative).exists() else 1
                return ""
            return (source / args[-1]).read_bytes()
        with patch.object(adb, "run", side_effect=old_android):
            result = adb.snapshot(self.root / "copied")
        self.assertEqual(upgrade.database_snapshot(source), result)

    def test_missing_corrupt_and_wrong_schema_snapshots_fail(self):
        with self.assertRaises(ValueError):
            upgrade.database_snapshot(self.root)
        directory = self.database()
        with closing(sqlite3.connect(directory / "databases/evo-reading.db")) as connection, connection:
            connection.execute("PRAGMA user_version=3")
        with self.assertRaises(ValueError):
            upgrade.database_snapshot(directory)
        (directory / "databases/evo-reading.db").write_bytes(b"not sqlite")
        with self.assertRaises(sqlite3.DatabaseError):
            upgrade.database_snapshot(directory)

    def test_manifest_parses_both_build_tools_minimum_sdk_formats(self):
        for minimum in ("sdkVersion", "minSdkVersion"):
            output = "package: name='org.ielts.evo.android.debug' versionCode='2' versionName='0.2.0-beta.1'\n"
            output += f"{minimum}:'26'\ntargetSdkVersion:'37'\n"
            with patch.object(build_info.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, output, "")):
                self.assertEqual(26, build_info.apk_manifest("app.apk", "aapt")["min_sdk"])
        with patch.object(build_info.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, "", "")):
            with self.assertRaises(ValueError):
                build_info.apk_manifest("app.apk", "aapt")

    def test_target_rejects_same_version_downgrade_and_mismatched_manifest(self):
        manifest = {"package": upgrade.PACKAGE, "version_code": 2, "version_name": "0.2.0-beta.1",
                    "min_sdk": 26, "target_sdk": 37, "permissions": []}
        with patch.object(upgrade, "validate_build"), patch.object(upgrade, "apk_manifest", return_value=manifest):
            upgrade.validate_target("apk", manifest, 1)
            for previous in (2, 3):
                with self.assertRaises(ValueError):
                    upgrade.validate_target("apk", manifest, previous)
            for field in manifest:
                with self.subTest(field=field), self.assertRaises(ValueError):
                    upgrade.validate_target("apk", dict(manifest, **{field: "wrong"}), 1)

    def test_historical_apk_requires_original_hash_and_certificate(self):
        spec = upgrade.baselines()["baselines"]["p1"]
        with patch.object(upgrade, "sha256", return_value="wrong"):
            with self.assertRaises(ValueError):
                upgrade.validate_baseline("p1", "apk")
        with patch.object(upgrade, "sha256", return_value=spec["apk_sha256"]), \
             patch.object(upgrade, "apk_manifest", return_value={"package": upgrade.PACKAGE, "version_code": 1, "version_name": "0.1.0-preview"}), \
             patch.object(upgrade, "certificate", return_value="wrong"):
            with self.assertRaises(ValueError):
                upgrade.validate_baseline("p1", "apk")

    def test_adb_failure_is_recorded_and_never_reported_as_pass(self):
        adb = upgrade.Adb("physical", self.root, "adb")
        for label, result in (("install", subprocess.CompletedProcess([], 1, b"Failure", b"")),
                              ("disconnected", subprocess.CompletedProcess([], 1, b"", b"device offline"))):
            with patch.object(upgrade.subprocess, "run", return_value=result), self.assertRaises(RuntimeError):
                adb.run(label, "get-state")
            self.assertFalse(adb.commands[-1]["passed"])

    def test_physical_serial_and_existing_output_rejected_before_upgrade(self):
        with patch.object(run_upgrade_checks, "Adb") as adb:
            with self.assertRaises(ValueError):
                run_upgrade_checks.execute(argparse.Namespace(serial="tablet"))
            with self.assertRaises(FileExistsError):
                run_upgrade_checks.execute(argparse.Namespace(serial="emulator-5554", output=self.root))
            adb.assert_not_called()

    def test_beta_package_rejects_missing_or_failed_upgrade_evidence(self):
        with self.assertRaises(ValueError):
            create_beta_kit.verified_reports(self.root, self.root, {})
        (self.root / "upgrade-report.json").write_text(json.dumps({"device": {"sdk": "26"}, "baseline": "p1", "passed": False}))
        with self.assertRaises(ValueError):
            create_beta_kit.verified_reports(self.root, self.root, {})

    def test_beta_package_requires_physical_size_profiles_with_completed_tests(self):
        metadata = {"source_commit": "a" * 40, "ci_run": "https://github.com/example/run/1", "run_attempt": "1",
                    "version_name": "0.2.0-beta.5", "version_code": 6}
        upgrades, devices = self.root / "upgrades", self.root / "devices"
        for api in ("26", "37"):
            for baseline in create_beta_kit.baselines()["baselines"]:
                directory = upgrades / f"{api}-{baseline}"
                directory.mkdir(parents=True)
                report = {"device": {"sdk": api}, "baseline": baseline, "passed": True,
                          "device_kind": "emulator", "target_build": metadata,
                          "baseline_build": upgrade.baselines()["baselines"][baseline],
                          "comparison": {"passed": True, "after": summary()}, "restart_comparison": {"passed": True},
                          "roundtrip_export": exported(metadata),
                          "roundtrip_empty": dict(summary(), tables={table: {"rows": 0} for table in TABLE_CATEGORIES}),
                          "roundtrip_comparison": {"passed": True, "before": summary(), "after": summary()},
                          "roundtrip_restart": {"passed": True, "before": summary(), "after": summary()},
                          "commands": [{"name": name, "passed": True} for name in
                                       ("seed-in-original-app", "verify-repositories", "verify-restart", "reopen-in-ui",
                                        "export-upgraded-data", "replace-upgraded-data", "restore-upgraded-export", "restart-upgraded-restore")]}
                if baseline in EXPORT_BASELINES:
                    report["commands"] += [{"name": name, "passed": True} for name in
                                           ("export-in-original-app", "restore-original-export", "restart-original-restore")]
                    report["original_export"] = exported(report["baseline_build"])
                    report["original_backup_payload"] = exported(report["baseline_build"])
                    report["original_backup_comparison"] = {"passed": True, "before": summary(), "after": summary()}
                    report["original_backup_restart"] = {"passed": True, "before": summary(), "after": summary()}
                (directory / "upgrade-report.json").write_text(json.dumps(report))
        for name, count in create_beta_kit.DEVICE_COUNTS.items():
            directory = devices / name
            directory.mkdir(parents=True)
            checks = [{"passed": True, "expected_tests": count, "completed_tests": count, "reported_tests": [count]}]
            if name.endswith("baseline/phone"):
                checks[0].update(expected_tests=count - 3, completed_tests=count - 3, reported_tests=[count - 3])
                for stage in ("reading", "transaction", "committed"):
                    checks += [{"name": f"restore-{stage}-interruption", "passed": True, "checkpoint_observed": stage,
                                "process_stopped": True, "intentionally_interrupted": True, "junit_pass": False},
                               {"name": f"restore-{stage}-restart", "passed": True, "expected_tests": 1,
                                "completed_tests": 1, "reported_tests": [1]}]
            (directory / "device-report.json").write_text(json.dumps({
                "passed": True, "device_kind": "emulator", "build": metadata,
                "checks": checks,
            }))
        reverse_reports(self.root / "compatibility", metadata)
        self.assertEqual(219, create_beta_kit.verified_reports(upgrades, devices, metadata, self.root / "compatibility")["device_executions"])
        original_export = upgrades / "26-p3-beta3" / "upgrade-report.json"
        original_text = original_export.read_text()
        incomplete = json.loads(original_text)
        del incomplete["original_backup_restart"]
        original_export.write_text(json.dumps(incomplete))
        with self.assertRaisesRegex(ValueError, "Original backup"):
            create_beta_kit.verified_reports(upgrades, devices, metadata)
        original_export.write_text(original_text)
        process_path = devices / "android-device-26-baseline/phone/device-report.json"
        process_text = process_path.read_text()
        for field, value in (("process_stopped", False), ("checkpoint_observed", "unknown"), ("junit_pass", True)):
            incomplete = json.loads(process_text)
            incomplete["checks"][1][field] = value
            process_path.write_text(json.dumps(incomplete))
            with self.assertRaisesRegex(ValueError, "process interruption"):
                create_beta_kit.verified_reports(upgrades, devices, metadata)
        process_path.write_text(process_text)
        p205 = upgrades / "26-p2-05" / "upgrade-report.json"
        original_p205 = p205.read_text()
        p205.unlink()
        with self.assertRaisesRegex(ValueError, "14 passing"):
            create_beta_kit.verified_reports(upgrades, devices, metadata)
        p205.write_text(original_p205)
        for profile in ("physical-tablet", "physical-tablet-large-font"):
            path = devices / f"android-device-37.0-{profile}/adaptation/device-report.json"
            original = path.read_text()
            path.unlink()
            with self.assertRaisesRegex(ValueError, "complete 219-execution"):
                create_beta_kit.verified_reports(upgrades, devices, metadata)
            incomplete = json.loads(original)
            incomplete["checks"][0]["completed_tests"] -= 1
            path.write_text(json.dumps(incomplete))
            with self.assertRaisesRegex(ValueError, "skipped or mismatched"):
                create_beta_kit.verified_reports(upgrades, devices, metadata)
            path.write_text(original)

    def test_reverse_gate_rejects_missing_or_rewritten_source_and_restored_evidence(self):
        metadata = {"version_name": "0.2.0-beta.5", "version_code": 6, "source_commit": "c" * 40}
        directory = self.root / "compatibility"
        reverse_reports(directory, metadata)
        self.assertEqual(4, len(create_beta_kit.verified_compatibility(directory, metadata)))
        path = directory / "26-p3-beta4/backup-compatibility-report.json"
        original = path.read_text(encoding="utf-8")
        for field in ("source_report", "cancel_comparison", "restore_comparison", "restart_comparison", "restored_export", "restart_export"):
            report = json.loads(original)
            del report[field]
            path.write_text(json.dumps(report), encoding="utf-8")
            with self.subTest(field=field), self.assertRaises(ValueError):
                create_beta_kit.verified_compatibility(directory, metadata)
        for field, value in (("transferred_archive_sha256", "wrong"), ("source_build", {}),
                             ("receiver_build", {}), ("receiver_baseline", "p3-beta3"), ("passed", False)):
            report = json.loads(original)
            report[field] = value
            path.write_text(json.dumps(report), encoding="utf-8")
            with self.subTest(field=field), self.assertRaises(ValueError):
                create_beta_kit.verified_compatibility(directory, metadata)
        report = json.loads(original)
        report["restart_comparison"]["after"]["tables"]["drafts"]["sha256"] = "changed"
        path.write_text(json.dumps(report), encoding="utf-8")
        with self.assertRaises(ValueError):
            create_beta_kit.verified_compatibility(directory, metadata)
        path.unlink()
        with self.assertRaisesRegex(ValueError, "Both API"):
            create_beta_kit.verified_compatibility(directory, metadata)

    def test_physical_upgrade_accepts_only_a_verified_explicit_baseline_pair(self):
        apk, info = self.root / "baseline.apk", self.root / "baseline.json"
        metadata = {"source_commit": "a" * 40, "version_code": 2, "apk_sha256": "b" * 64}
        info.write_text(json.dumps(metadata))
        with self.assertRaisesRegex(ValueError, "both baseline"):
            collect_upgrade_evidence.physical_baseline(argparse.Namespace(baseline_apk=apk))
        with patch.object(collect_upgrade_evidence, "validate_target") as validate:
            label, actual = collect_upgrade_evidence.physical_baseline(argparse.Namespace(baseline_apk=apk, baseline_build_info=info))
            validate.assert_called_once_with(apk, metadata, 0)
            self.assertEqual("installed-build", label)
            self.assertEqual(metadata, actual)
        with patch.object(collect_upgrade_evidence, "validate_target", side_effect=ValueError("Wrong signer")):
            with self.assertRaisesRegex(ValueError, "Wrong signer"):
                collect_upgrade_evidence.physical_baseline(argparse.Namespace(baseline_apk=apk, baseline_build_info=info))
        self.assertEqual("p2-04", collect_upgrade_evidence.physical_baseline(argparse.Namespace())[0])

    def test_expired_baseline_does_not_create_a_replacement_download(self):
        metadata = {"id": upgrade.baselines()["baselines"]["p1"]["artifact_id"], "expired": True}
        output = self.root / "download"
        with patch("sys.argv", ["download", "--baseline", "p1", "--output", str(output)]), \
             patch.object(download_upgrade_baseline.subprocess, "check_output", return_value=json.dumps(metadata)):
            with self.assertRaises(ValueError):
                download_upgrade_baseline.main()
        self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
