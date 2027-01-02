import copy
import json
from pathlib import Path
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

from backup_compatibility import STATISTICS_TABLE_CATEGORIES
from build_info import sha256
from run_study_workflow_checks import ACCESSIBILITY, MATRIX, STAGES, execute
from upgrade_support import TABLE_KEYS
from verify_study_workflows import (actual_export, candidate, checkpoint_matches,
                                    effective_display, executed_tests, journey_statistics, reports, stored_theme)


class StudyEvidenceTest(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        (self.root / "logs").mkdir()
        self.report = {"tests": []}
        for index, name in enumerate(STAGES + ACCESSIBILITY):
            log = f"{index}.txt"
            cls = "StudyWorkflowTest" if name in STAGES else "StudyAccessibilityTest"
            (self.root / "logs" / log).write_text(f"INSTRUMENTATION_STATUS: class=org.ielts.evo.android.{cls}\nINSTRUMENTATION_STATUS: test={name}\nINSTRUMENTATION_STATUS_CODE: 1\nINSTRUMENTATION_STATUS_CODE: 0\nOK (1 test)\n", encoding="utf-8")
            self.report["tests"].append(dict(name=name, passed=True, expected_tests=1, log=log))

    def test_accepts_exact_executed_stages(self):
        self.assertEqual(6, executed_tests(self.root, self.report))

    def test_physical_device_is_rejected_before_install_clear_root_or_settings(self):
        class PhysicalAdb:
            def __init__(self, *args): self.commands = []
            def identify(self, kind):
                assert kind == "emulator"
                raise ValueError("Physical device rejected")
            def screenshot(self, name): pass
            def run(self, name, *args, **kwargs):
                # Read-only diagnostics are permitted after refusal; no mutation is.
                if name != "logcat": raise AssertionError("Mutated rejected device: " + name)
        args = SimpleNamespace(output=self.root / "refusal", serial="physical", profile="phone", adb=None)
        with patch("run_study_workflow_checks.Adb", PhysicalAdb), self.assertRaisesRegex(ValueError, "Physical device"):
            execute(args)
        self.assertFalse(json.loads((args.output / "study-workflow-report.json").read_text())["passed"])

    def test_rejects_missing_duplicated_and_reordered_stages(self):
        for transform in (lambda rows: rows[:-1], lambda rows: rows + [rows[0]], lambda rows: list(reversed(rows))):
            with self.subTest(transform=transform):
                report = copy.deepcopy(self.report); report["tests"] = transform(report["tests"])
                with self.assertRaises(ValueError): executed_tests(self.root, report)

    def test_rejects_skipped_failed_and_false_success_logs(self):
        for text in ("OK (1 test)\n", "INSTRUMENTATION_STATUS_CODE: -3\nOK (1 test)\n",
                     "INSTRUMENTATION_STATUS_CODE: 0\nOK (1 test)\nFAILURES!!!\n", "OK (0 tests)\n"):
            with self.subTest(text=text):
                (self.root / "logs/0.txt").write_text(text, encoding="utf-8")
                with self.assertRaises(ValueError): executed_tests(self.root, self.report)

    def test_rejects_log_path_escape(self):
        self.report["tests"][0]["log"] = "../outside.txt"
        with self.assertRaises(ValueError): executed_tests(self.root, self.report)

    def test_rejects_substituted_passing_test(self):
        log = self.root / "logs/0.txt"
        log.write_text(log.read_text(encoding="utf-8").replace("prepareReading", "unrelatedPassingTest"), encoding="utf-8")
        with self.assertRaises(ValueError): executed_tests(self.root, self.report)

    def test_rejects_reported_failure_and_wrong_count(self):
        for changes in ({"passed": False}, {"expected_tests": 2}):
            report = copy.deepcopy(self.report); report["tests"][0].update(changes)
            with self.assertRaises(ValueError): executed_tests(self.root, report)

    def write_profile(self, index, api, profile):
        directory = self.root / str(index); directory.mkdir()
        (directory / "study-workflow-report.json").write_text(json.dumps(dict(device=dict(sdk=api), profile=profile)), encoding="utf-8")

    def test_requires_every_api_profile(self):
        for index, (api, profile) in enumerate(MATRIX): self.write_profile(index, api, profile)
        self.assertEqual(set(MATRIX), set(reports(self.root)))
        (self.root / "0/study-workflow-report.json").unlink()
        with self.assertRaises(ValueError): reports(self.root)

    def test_rejects_duplicate_profile(self):
        for index, (api, profile) in enumerate(MATRIX): self.write_profile(index, api, profile)
        self.write_profile("duplicate", *MATRIX[0])
        with self.assertRaises(ValueError): reports(self.root)

    def test_rejects_unknown_profile(self):
        self.write_profile(0, "33", "physical")
        with self.assertRaises(ValueError): reports(self.root)

    def test_wrong_source_and_modified_apk_bytes_fail_before_device_evidence(self):
        metadata = dict(version_name="0.3.0-beta.6", version_code=13, room_version=7,
                        backup_format_version=6, source_commit="a" * 40)
        paths = {"apk_sha256": self.root / "outputs/apk/debug/app-debug.apk",
                 "test_apk_sha256": self.root / "outputs/apk/androidTest/debug/app-debug-androidTest.apk"}
        for field, path in paths.items():
            path.parent.mkdir(parents=True, exist_ok=True); path.write_bytes(field.encode())
            metadata[field] = sha256(path)
        (self.root / "reports").mkdir()
        (self.root / "reports/build-info.json").write_text(json.dumps(metadata), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "another source"): candidate(self.root, "b" * 40)
        for path in paths.values():
            original = path.read_bytes(); path.write_bytes(original + b"modified")
            with self.subTest(apk=path.name), self.assertRaisesRegex(ValueError, "APK bytes"):
                candidate(self.root, "a" * 40)
            path.write_bytes(original)

    def test_every_checkpoint_category_and_original_field_must_match_database(self):
        data = {category: [{TABLE_KEYS[table]: "original", "rawJson": '{"untouched":true}'}]
                for table, category in STATISTICS_TABLE_CATEGORIES.items()}
        checkpoint_matches(copy.deepcopy(data), data)
        for category in data:
            for change in ("missing", "field"):
                checkpoint = copy.deepcopy(data)
                if change == "missing": checkpoint.pop(category)
                else: checkpoint[category][0]["rawJson"] = '{"untouched":false}'
                with self.subTest(category=category, change=change), self.assertRaisesRegex(ValueError, "stopped database"):
                    checkpoint_matches(checkpoint, data)
        with self.assertRaisesRegex(ValueError, "Unexpected"):
            checkpoint_matches(dict(data, unrelated=[]), data)

    def test_changed_export_bytes_cannot_be_substituted_for_actual_capture(self):
        original = b"actual exported archive"
        (self.root / "logs/export.bin").write_bytes(original)
        (self.root / "export.zip").write_bytes(original)
        report = dict(commands=[dict(name="actual-export", passed=True, returncode=0, log="export.bin")])
        self.assertEqual(self.root / "export.zip", actual_export(self.root, report))
        (self.root / "export.zip").write_bytes(original + b"changed")
        with self.assertRaisesRegex(ValueError, "Changed actual export"): actual_export(self.root, report)

    def test_appearance_must_match_the_actual_persisted_preference(self):
        preferences = self.root / "files/datastore/display.preferences_pb"
        preferences.parent.mkdir(parents=True)
        preferences.write_bytes(bytes.fromhex("0a100a057468656d6512072a056c69676874"))
        stored_theme(self.root, "light")
        with self.assertRaisesRegex(ValueError, "Stored appearance"): stored_theme(self.root, "dark")
        preferences.write_bytes(bytes.fromhex("0a0f0a057468656d6512062a046461726b"))
        stored_theme(self.root, "dark")
        preferences.write_bytes(preferences.read_bytes() + b"changed")
        with self.assertRaisesRegex(ValueError, "Stored appearance"): stored_theme(self.root, "dark")

    def test_effective_display_accepts_native_or_overridden_target_values(self):
        for kind, native, override in (("size", "1080x2400", "1200x2000"), ("density", "420", "280")):
            with self.subTest(kind=kind):
                effective_display(f"Physical {kind}: {native}\n".encode(), kind, native)
                effective_display(f"Physical {kind}: {native}\r\nOverride {kind}: {override}\r\n".encode(), kind, override)

    def test_effective_display_rejects_wrong_overrides_missing_or_ambiguous_records(self):
        for kind, target, other in (("size", "1080x2400", "1200x2000"), ("density", "420", "280")):
            valid = f"Physical {kind}: {target}\n"
            for raw in ("", f"Override {kind}: {target}\n", f"Physical {kind}: {other}\n",
                        valid + f"Override {kind}: {other}\n", valid + valid,
                        valid + f"Override {kind}: {target}\nOverride {kind}: {target}\n",
                        valid + "unexpected output\n", f"Physical {kind}: invalid\n"):
                with self.subTest(kind=kind, raw=raw), self.assertRaises(ValueError):
                    effective_display(raw.encode(), kind, target)

    def test_recomputes_full_forty_question_journey_and_rejects_partial_or_duplicate_results(self):
        data = {category: [] for category in STATISTICS_TABLE_CATEGORIES.values()}
        row = dict(id="result", submittedAt="2027-01-02T00:00:00Z", correct=1, total=1, durationMs=1000)
        data.update(setAttempts=[dict(row, correct=39, total=40)], reviewAttempts=[dict(row)],
                    dictationAttempts=[dict(row)], vocabulary=[dict(id="word", createdAt=row["submittedAt"])])
        self.assertEqual(39, journey_statistics(data)["reading"]["correct"])
        bad = copy.deepcopy(data); bad["setAttempts"][0]["correct"] = 1
        with self.assertRaisesRegex(ValueError, "statistics"): journey_statistics(bad)
        bad = copy.deepcopy(data); bad["dictationAttempts"].append(dict(row, id="duplicate"))
        with self.assertRaisesRegex(ValueError, "statistics"): journey_statistics(bad)
        bad = copy.deepcopy(data); bad["setDrafts"] = [dict(draftJson='{"durationMs":0}')]
        with self.assertRaisesRegex(ValueError, "inventory"): journey_statistics(bad)


if __name__ == "__main__": unittest.main()
