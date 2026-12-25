import json
import hashlib
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from run_recovery_guide_checks import (APK, TEST_APK, SOURCE, RUN, PACKAGE, PREVIEW_CERTIFICATE,
                                       create_invalid_files, validate_originals, Downloads, RecoveryUi, Exercise)
from run_device_checks import instrumentation_passed
from upgrade_support import Adb
from verify_recovery_guide_evidence import exercise
import xml.etree.ElementTree as ET


class RecoveryEvidenceTests(unittest.TestCase):
    def test_preference_wait_observes_durable_change_without_retrying_action(self):
        from types import SimpleNamespace
        from unittest.mock import Mock
        adb = Mock()
        state = SimpleNamespace(adb=adb)
        adb.run.side_effect = [b"before", b"before", b"after"]
        with patch("run_recovery_guide_checks.time.sleep"):
            Exercise.wait_for_preferences_change(state, hashlib.sha256(b"before").hexdigest())
        self.assertEqual(adb.run.call_count, 3)
        self.assertTrue(all(call.args[1:5] == ("exec-out", "run-as", PACKAGE, "cat") for call in adb.run.call_args_list))
        adb.run.side_effect = None
        adb.run.return_value = b"before"
        with patch("run_recovery_guide_checks.time.sleep"), self.assertRaises(ValueError):
            Exercise.wait_for_preferences_change(state, hashlib.sha256(b"before").hexdigest())

    def metadata(self):
        return dict(source_commit=SOURCE, ci_run=RUN, package=PACKAGE, version_name="0.2.0", version_code=7,
                    apk_sha256=APK, test_apk_sha256=TEST_APK, certificate_sha256=PREVIEW_CERTIFICATE,
                    test_certificate_sha256=PREVIEW_CERTIFICATE)

    def test_missing_or_substituted_original_evidence_is_rejected_before_apk_tools(self):
        for field in self.metadata():
            for value in (None, "different"):
                metadata = self.metadata()
                metadata[field] = value
                with self.subTest(field=field, value=value), patch("run_recovery_guide_checks.sha256") as digest:
                    with self.assertRaises(ValueError):
                        validate_originals(Path("app"), Path("test"), metadata)
                    digest.assert_not_called()

    def test_wrong_apk_bytes_and_signer_fail(self):
        with patch("run_recovery_guide_checks.sha256", return_value="wrong"):
            with self.assertRaises(ValueError):
                validate_originals(Path("app"), Path("test"), self.metadata())
        with patch("run_recovery_guide_checks.sha256", return_value=APK), patch("run_recovery_guide_checks.certificate", return_value="wrong"):
            with self.assertRaises(ValueError):
                validate_originals(Path("app"), Path("test"), self.metadata())

    def test_physical_device_cannot_pass_emulator_identity_even_with_emulator_name(self):
        with tempfile.TemporaryDirectory() as temp:
            adb = Adb("emulator-5554", temp)
            with patch.object(adb, "run", side_effect=["device", "0"]) as run:
                with self.assertRaises(ValueError):
                    adb.identify("emulator")
                self.assertEqual(run.call_count, 2)

    def test_failed_and_skipped_instrumentation_are_not_success(self):
        for result in ("OK (1 test)", "INSTRUMENTATION_STATUS_CODE: -2\nOK (1 test)",
                       "INSTRUMENTATION_STATUS_CODE: -3\nOK (1 test)", "FAILURES!!!"):
            self.assertFalse(instrumentation_passed(result, 1))

    def test_failure_inputs_exceed_actual_limits_and_preserve_source(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "source.zip"
            with zipfile.ZipFile(source, "w") as archive:
                archive.writestr("manifest.json", json.dumps({"applicationId": PACKAGE, "formatVersion": 1, "databaseVersion": 2}))
                archive.writestr("learning-data.json", b"{}")
            original = source.read_bytes()
            cases = create_invalid_files(source, root / "invalid")
            self.assertEqual(source.read_bytes(), original)
            self.assertEqual(len(cases), 8)
            self.assertEqual(cases["oversize-archive"].stat().st_size, 32*1024*1024+1)
            for name, entry, maximum in (("oversize-manifest", "manifest.json", 64*1024),
                                         ("oversize-payload", "learning-data.json", 32*1024*1024)):
                with zipfile.ZipFile(cases[name]) as archive:
                    self.assertEqual(len(archive.read(entry)), maximum+1)

    def test_picker_scrolls_only_observed_list_before_selecting_exact_file(self):
        before = ET.fromstring('<hierarchy><node package="com.android.documentsui" resource-id="com.android.documentsui:id/dir_list" scrollable="true" bounds="[0,100][500,900]"/></hierarchy>')
        after = ET.fromstring('<hierarchy><node package="com.android.documentsui" text="chosen.zip" bounds="[0,100][500,180]"/></hierarchy>')
        with tempfile.TemporaryDirectory() as temp:
            adb = Adb("emulator-5554", temp)
            picker = Downloads(adb)
            with patch.object(picker, "downloads"), patch.object(picker.ui, "tree", side_effect=[before, after]), patch.object(adb, "run") as run:
                picker.select("chosen.zip")
                self.assertEqual(run.call_args_list[0].args[:4], ("scroll-document-list", "shell", "input", "swipe"))
                self.assertEqual(run.call_args_list[1].args, ("picker-tap", "shell", "input", "tap", 250, 140))

    def test_picker_refuses_ambiguous_file_without_tapping(self):
        tree = ET.fromstring('<hierarchy><node package="com.android.documentsui" text="chosen.zip"/><node package="com.android.documentsui" text="chosen.zip"/></hierarchy>')
        with tempfile.TemporaryDirectory() as temp:
            adb = Adb("emulator-5554", temp)
            picker = Downloads(adb)
            with patch.object(picker, "downloads"), patch.object(picker.ui, "tree", return_value=tree), patch.object(adb, "run") as run:
                with self.assertRaises(ValueError):
                    picker.select("chosen.zip")
                run.assert_not_called()

    def test_failed_evidence_cannot_be_verified(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "recovery-report.json").write_text(json.dumps({"passed": False}))
            with self.assertRaises(ValueError):
                exercise(root)

    def test_hierarchy_retry_never_reads_stale_file_or_performs_action(self):
        with tempfile.TemporaryDirectory() as temp:
            adb = Adb("emulator-5554", temp)
            ui = RecoveryUi(adb)
            with patch.object(adb, "run", side_effect=["ERROR: null root node", "UI hierarchy dumped to: /sdcard/evo-p305-ui-2.xml", "<hierarchy/>"]) as run, patch("run_recovery_guide_checks.time.sleep"):
                self.assertEqual(ui.tree().tag, "hierarchy")
                self.assertEqual(run.call_args_list[0].args[-1], "/sdcard/evo-p305-ui-1.xml")
                self.assertEqual(run.call_args_list[1].args[-1], "/sdcard/evo-p305-ui-2.xml")
                self.assertEqual(run.call_args_list[2].args, ("ui-tree", "exec-out", "cat", "/sdcard/evo-p305-ui-2.xml"))
            with patch.object(adb, "run", return_value="ERROR: null root node") as run, patch("run_recovery_guide_checks.time.sleep"):
                with self.assertRaises(ValueError):
                    ui.tree()
                self.assertEqual(run.call_count, 3)


if __name__ == "__main__":
    unittest.main()
