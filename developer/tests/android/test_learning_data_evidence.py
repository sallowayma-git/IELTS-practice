import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock

from build_info import sha256
from create_learning_data_kit import index_files, verify_index
from learning_data_contract import CONTRACT
from run_device_checks import instrumentation_passed
from run_learning_data_checks import recovery_files
from upgrade_support import DATA_FILES, write_json
from verify_learning_data import (candidate_identity, host_tests, indexed_reports, integration_devices,
                                  raw_command, raw_tests, receiver_outcome, receiver_paths, snapshot_digests)


def passing_log():
    return ("INSTRUMENTATION_STATUS: class=org.ielts.evo.android.LearningDataCompatibilityTest\n"
            "INSTRUMENTATION_STATUS: current=1\nINSTRUMENTATION_STATUS: numtests=1\n"
            "INSTRUMENTATION_STATUS: test=exercise\nINSTRUMENTATION_STATUS_CODE: 1\n"
            "INSTRUMENTATION_STATUS: class=org.ielts.evo.android.LearningDataCompatibilityTest\n"
            "INSTRUMENTATION_STATUS: current=1\nINSTRUMENTATION_STATUS: numtests=1\n"
            "INSTRUMENTATION_STATUS: test=exercise\nINSTRUMENTATION_STATUS_CODE: 0\n"
            "INSTRUMENTATION_RESULT: stream=\nTime: 1\n\nOK (1 test)\n\nINSTRUMENTATION_CODE: -1\n")


class LearningDataEvidenceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(); self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_missing_duplicate_and_unexpected_matrix_results_fail(self):
        expected = {("26", "original"), ("37", "original")}
        key = lambda report: (report["api"], report["baseline"])
        for api in ("26", "37"):
            directory = self.root / api; directory.mkdir()
            write_json(directory / "report.json", dict(api=api, baseline="original"))
        self.assertEqual(2, len(indexed_reports(self.root, "report.json", expected, key)))
        (self.root / "37/report.json").unlink()
        with self.assertRaisesRegex(ValueError, "Missing"): indexed_reports(self.root, "report.json", expected, key)
        write_json(self.root / "37/report.json", dict(api="26", baseline="original"))
        with self.assertRaisesRegex(ValueError, "duplicate"): indexed_reports(self.root, "report.json", expected, key)
        write_json(self.root / "37/report.json", dict(api="37", baseline="reconstructed"))
        with self.assertRaisesRegex(ValueError, "Unexpected"): indexed_reports(self.root, "report.json", expected, key)

    def test_empty_gate_inputs_never_pass(self):
        for verify in (integration_devices, receiver_paths):
            with self.subTest(verifier=verify.__name__), self.assertRaises(ValueError): verify(self.root, {})

    def test_candidate_source_schema_and_version_cannot_be_substituted(self):
        metadata = dict(CONTRACT["candidate"], source_commit="a" * 40)
        candidate_identity(metadata, "a" * 40)
        for field, value in (("source_commit", "b" * 40), ("version_code", 12), ("room_version", 8), ("backup_format_version", 7)):
            with self.subTest(field=field), self.assertRaises(ValueError): candidate_identity(dict(metadata, **{field: value}), "a" * 40)

    def test_success_and_rejection_cannot_be_relabelled(self):
        manifest = dict(formatVersion=6, databaseVersion=7)
        accepted = dict(expected_outcome="restored", restoration_observed=True)
        rejected = dict(expected_outcome="rejected", rejection_observed=True)
        self.assertEqual("restored", receiver_outcome(accepted, manifest, "p4-beta5"))
        self.assertEqual("rejected", receiver_outcome(rejected, manifest, "p4-beta4"))
        for report, receiver in ((accepted, "p4-beta4"), (rejected, "p4-beta5"),
                                  (dict(accepted, rejection_observed=True), "p4-beta5"),
                                  (dict(accepted, restoration_observed=1), "p4-beta5")):
            with self.subTest(report=report, receiver=receiver), self.assertRaises(ValueError): receiver_outcome(report, manifest, receiver)

    def test_raw_test_skip_failure_duplicate_or_missing_log_fails(self):
        (self.root / "logs").mkdir(); log = self.root / "logs/result.txt"
        log.write_text(passing_log())
        row = dict(name="restore", expected_tests=1, passed=True, log="result.txt")
        raw_tests(self.root, dict(tests=[row]), {"restore": 1})
        for changed in (passing_log().replace("INSTRUMENTATION_STATUS_CODE: 0", "INSTRUMENTATION_STATUS_CODE: -3"),
                        passing_log().replace("OK (1 test)", "OK (0 tests)"), "INSTRUMENTATION_FAILED: Process crashed"):
            log.write_text(changed)
            with self.assertRaises(ValueError): raw_tests(self.root, dict(tests=[row]), {"restore": 1})
        log.write_text(passing_log())
        with self.assertRaises(ValueError): raw_tests(self.root, dict(tests=[row, row]), {"restore": 1})
        log.unlink()
        with self.assertRaises(FileNotFoundError): raw_tests(self.root, dict(tests=[row]), {"restore": 1})

    def test_snapshot_byte_mutations_include_wal_and_preferences(self):
        for name in DATA_FILES:
            file = self.root / name; file.parent.mkdir(parents=True, exist_ok=True); file.write_bytes(name.encode())
        write_json(self.root / "SHA256SUMS.json", {name: sha256(self.root / name) for name in DATA_FILES})
        self.assertEqual(1, snapshot_digests([self.root]))
        for name in DATA_FILES:
            file = self.root / name; original = file.read_bytes(); file.write_bytes(original + b"changed")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Modified"): snapshot_digests([self.root])
            file.write_bytes(original)

    def test_download_index_detects_archive_apk_report_and_database_changes(self):
        raw = self.root / "raw"; raw.mkdir()
        for name in ("original-artifact.zip", "candidate-export.zip", "app-debug.apk", "app-debug-androidTest.apk", "database.db", "report.json"):
            (raw / name).write_bytes(name.encode())
        index = index_files([raw]); verify_index(self.root, index)
        for name in (p.name for p in raw.iterdir()):
            file = raw / name; original = file.read_bytes(); file.write_bytes(original + b"modified")
            with self.subTest(name=name), self.assertRaises(ValueError): verify_index(self.root, index)
            file.write_bytes(original)
        (raw / "unindexed.txt").write_bytes(b"extra")
        with self.assertRaises(ValueError): verify_index(self.root, index)
        bad = copy.deepcopy(index); bad["../outside"] = next(iter(index.values()))
        with self.assertRaises(ValueError): verify_index(self.root, bad)

    def test_raw_command_requires_exactly_one_successful_execution(self):
        (self.root / "logs").mkdir(); (self.root / "logs/result.txt").write_text(passing_log())
        row = dict(name="export", passed=True, returncode=0, log="result.txt")
        report = dict(commands=[row]); raw_command(self.root, report, "export", 1)
        for rows in ([], [row, row], [dict(row, returncode=1)], [dict(row, passed=False)]):
            with self.subTest(rows=rows), self.assertRaises(ValueError): raw_command(self.root, dict(commands=rows), "export", 1)
        absent = dict(commands=[dict(row, returncode=1)])
        with self.assertRaises(ValueError): raw_command(self.root, absent, "export", missing=True)
        (self.root / "logs/result.txt").write_bytes(b"")
        self.assertEqual(b"", raw_command(self.root, absent, "export", missing=True))

    def test_host_execution_log_cannot_hide_skips_or_reduce_retained_coverage(self):
        (self.root / "python-tests.txt").write_text("Ran 153 tests in 1s\n\nOK\n")
        (self.root / "lifecycle-tests.txt").write_text("Ran 44 tests in 1s\n\nOK\n")
        (self.root / "content.txt").write_text("Reading pack verified: original contents\n")
        write_json(self.root / "dictionary.txt", dict(rows=770611))
        self.assertEqual(153, host_tests(self.root)["python-tests"])
        for text in ("Ran 152 tests in 1s\nOK\n", "Ran 153 tests in 1s\nOK (skipped=1)\n", "Ran 153 tests in 1s\nFAILED\n"):
            (self.root / "python-tests.txt").write_text(text)
            with self.assertRaises(ValueError): host_tests(self.root)

    def test_recovery_capture_uses_shell_exit_status_and_unquoted_binary_transport(self):
        for present in (True, False):
            adb = Mock(); adb.commands = []
            payload = b'{"fingerprintVersion":6,"before":"before-fingerprint"}'
            def run(label, *args, **kwargs):
                if label.endswith("-exists"):
                    self.assertEqual("shell", args[0]); self.assertTrue(kwargs["missing"])
                    self.assertEqual("'test -f files/restore-operation.json'", args[-1])
                    adb.commands.append(dict(returncode=0 if present else 1)); return ""
                if label.endswith("-journal"):
                    self.assertTrue(present); self.assertEqual(("exec-out", "run-as", "org.ielts.evo.android.debug", "cat", "files/restore-operation.json"), args)
                    return payload
                return ""
            adb.run.side_effect = run
            output = self.root / str(present); recovery_files(adb, output, "checkpoint")
            self.assertEqual(payload if present else b"", (output / "journal.json").read_bytes())


if __name__ == "__main__": unittest.main()
