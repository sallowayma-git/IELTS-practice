import argparse
import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch
import zipfile

from backup_compatibility import TABLE_CATEGORIES, read_export, transfer_export, verify_export
from build_info import PACKAGE
import run_backup_compatibility_checks as runner
from upgrade_support import ROOM_IDENTITIES, TABLE_KEYS


class BackupCompatibilityTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        fixtures = Path(__file__).with_name("fixtures")
        self.data = json.loads((fixtures / "backup-v1-learning-data.json").read_text(encoding="utf-8"))
        manifest = json.loads((fixtures / "backup-v1-manifest.json").read_text(encoding="utf-8"))
        self.producer = {"version_name": manifest["versionName"], "version_code": manifest["versionCode"]}
        self.archive = self.root / "export.zip"
        with zipfile.ZipFile(self.archive, "w") as archive:
            archive.write(fixtures / "backup-v1-manifest.json", "manifest.json")
            archive.write(fixtures / "backup-v1-learning-data.json", "learning-data.json")
        self.snapshot = {"room_version": 2, "room_identity_hash": ROOM_IDENTITIES[2], "preferences_sha256": None, "tables": {}}
        for table, category in TABLE_CATEGORIES.items():
            records = sorted(self.data[category], key=lambda row: row[TABLE_KEYS[table]])
            columns = list(records[0])
            self.snapshot["tables"][table] = {"columns": columns, "rows": [[row[column] for column in columns] for row in records]}

    def test_export_matches_every_stored_column_and_raw_snapshot(self):
        self.assertTrue(verify_export(self.archive, self.snapshot, self.producer)["passed"])
        for table, records in self.snapshot["tables"].items():
            for index, column in enumerate(records["columns"]):
                changed = copy.deepcopy(self.snapshot)
                changed["tables"][table]["rows"][0][index] = "changed"
                with self.subTest(table=table, column=column), self.assertRaises(ValueError):
                    verify_export(self.archive, changed, self.producer)

    def test_manifest_must_identify_actual_exporting_version(self):
        for field, value in (("version_name", "0.2.0-beta.5"), ("version_code", 999)):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "provenance"):
                verify_export(self.archive, self.snapshot, dict(self.producer, **{field: value}))

    def test_document_transfer_requires_byte_identical_readback(self):
        adb = Mock()
        adb.run.return_value = b"changed"
        with self.assertRaisesRegex(ValueError, "differs"):
            transfer_export(adb, self.archive)
        adb.run.return_value = self.archive.read_bytes()
        self.assertEqual(64, len(transfer_export(adb, self.archive)))

    def test_original_provider_export_must_be_unambiguous(self):
        adb = Mock()
        for names in ("", "file-one\nfile-one.name\nfile-two\nfile-two.name", "file-one"):
            adb.run.return_value = names
            with self.assertRaisesRegex(ValueError, "exactly one"):
                read_export(adb, self.root / "copied.zip")
        self.assertFalse((self.root / "copied.zip").exists())

    def test_compatibility_never_installs_over_an_existing_application(self):
        adb = Mock()
        adb.run.return_value = "package:/data/app/existing/base.apk"
        with self.assertRaisesRegex(ValueError, "downgrade is forbidden"):
            runner.fresh_install(adb, Path("old.apk"), Path("old-test.apk"), "digest")
        self.assertEqual(1, adb.run.call_count)

    def test_physical_devices_and_reused_output_are_rejected_before_adb(self):
        with patch.object(runner, "Adb") as adb:
            with self.assertRaises(ValueError):
                runner.execute(argparse.Namespace(serial="tablet"))
            with self.assertRaises(FileExistsError):
                runner.execute(argparse.Namespace(serial="emulator-5554", output=self.root))
            adb.assert_not_called()

    def test_picker_rejects_ambiguous_visible_targets_before_tapping(self):
        import xml.etree.ElementTree as ET
        adb = Mock()
        picker = runner.Picker(adb)
        with patch.object(picker.ui, "tree", return_value=ET.fromstring(
                '<hierarchy><node package="com.android.documentsui"/><node package="com.android.documentsui"/></hierarchy>')):
            with self.assertRaisesRegex(ValueError, "ambiguous"):
                picker.find(lambda node: True)
        adb.run.assert_not_called()

    def test_reopened_picker_distinguishes_provider_titles_from_root_entry(self):
        import xml.etree.ElementTree as ET
        package = 'package="com.android.documentsui" bounds="[0,10][100,110]"'
        reopened = ET.fromstring(f'''<hierarchy>
            <node {package} text="EVO backup tests" resource-id=""/>
            <node {package} text="EVO backup tests" resource-id="com.android.documentsui:id/breadcrumb_text"/>
            <node {package} content-desc="Show roots"/>
            <node {package} text="P3-03 compatibility.zip" resource-id="android:id/title"/>
        </hierarchy>''')
        drawer = ET.fromstring(f'''<hierarchy>
            <node {package} text="EVO backup tests" resource-id=""/>
            <node {package} text="EVO backup tests" resource-id="android:id/title"/>
        </hierarchy>''')
        adb = Mock()
        picker = runner.Picker(adb)
        clicks = []
        def clicked(node):
            clicks.append((node.get("text"), node.get("resource-id"), node.get("content-desc")))
        with patch.object(picker.ui, "tree", side_effect=lambda: drawer if len(clicks) == 1 else reopened), \
             patch.object(picker, "click", side_effect=clicked), patch.object(runner.time, "sleep"):
            picker.select()
        self.assertEqual([(None, None, "Show roots"), ("EVO backup tests", "android:id/title", None),
                          ("P3-03 compatibility.zip", "android:id/title", None)], clicks)
