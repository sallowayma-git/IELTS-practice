import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from run_recovery_guide_checks import (APK, TEST_APK, SOURCE, RUN, PACKAGE, PREVIEW_CERTIFICATE,
                                       create_invalid_files, validate_originals, Exercise)
from run_device_checks import instrumentation_passed
from upgrade_support import Adb


class RecoveryEvidenceTests(unittest.TestCase):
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


if __name__ == "__main__":
    unittest.main()
