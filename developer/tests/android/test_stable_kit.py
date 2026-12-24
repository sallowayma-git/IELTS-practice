import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import create_beta_kit as kit
from build_info import PACKAGE, PREVIEW_CERTIFICATE, sha256
from test_upgrade import exported, summary
from upgrade_support import baselines


class StableKitTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.apk = self.root / "tested.apk"
        self.apk.write_bytes(b"exact tested application bytes")
        self.build = {"version_name": "0.2.0", "version_code": 7, "package": PACKAGE,
                      "apk_sha256": sha256(self.apk), "certificate_sha256": PREVIEW_CERTIFICATE,
                      "reading_pack_sha256": "e" * 64, "source_commit": "a" * 40,
                      "ci_run": "https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/123"}
        self.baseline = dict(self.build, **baselines()["baselines"]["p3-beta4"])
        before = summary()
        self.report = {"passed": True, "device_kind": "physical", "model": "HONOR ELN-W09", "api": "33",
                       "build": self.build, "baseline": self.baseline, "stopped_baseline": before,
                       "backup": exported(self.baseline, before),
                       "comparisons": {name: {"passed": True, "before": before, "after": before}
                                       for name in kit.PHYSICAL_COMPARISONS},
                       "checks": dict.fromkeys(kit.PHYSICAL_CHECKS, True)}
        self.path = self.root / "physical.json"
        self.save(self.report)

    def save(self, report):
        self.path.write_text(json.dumps(report), encoding="utf-8")

    def test_documentation_only_source_change_keeps_exact_apk_binding(self):
        current = dict(self.build, source_commit="f" * 40, ci_run=self.build["ci_run"] + "4")
        result = kit.verified_physical(self.path, current)
        self.assertEqual(self.build["apk_sha256"], result["apk_sha256"])
        self.assertEqual(self.build["source_commit"], result["tested_source"])
        self.assertEqual(sha256(self.path), result["report_sha256"])

    def test_missing_physical_evidence_blocks_stable_distribution(self):
        for path in (None, self.root / "missing.json"):
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, "requires a passing physical"):
                kit.verified_physical(path, self.build)

    def test_changed_apk_package_version_signer_or_assets_invalidates_evidence(self):
        for field in ("apk_sha256", "package", "version_name", "version_code", "certificate_sha256", "reading_pack_sha256"):
            changed = dict(self.build, **{field: 8 if field == "version_code" else "changed"})
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "exact stable APK"):
                kit.verified_physical(self.path, changed)

    def test_failed_checks_and_nonphysical_reports_are_rejected(self):
        for field, value in (("passed", False), ("passed", "true"), ("device_kind", "emulator"), ("api", "26")):
            self.save(dict(self.report, **{field: value}))
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                kit.verified_physical(self.path, self.build)
        for field in ("source_commit", "apk_sha256", "version_name"):
            changed = copy.deepcopy(self.report)
            changed["baseline"][field] = "f" * (40 if field == "source_commit" else 64)
            self.save(changed)
            with self.subTest(baseline=field), self.assertRaisesRegex(ValueError, "pinned independently accepted"):
                kit.verified_physical(self.path, self.build)
        for name in kit.PHYSICAL_CHECKS:
            changed = copy.deepcopy(self.report)
            del changed["checks"][name]
            self.save(changed)
            with self.subTest(check=name), self.assertRaisesRegex(ValueError, "incomplete"):
                kit.verified_physical(self.path, self.build)

    def test_changed_columns_preferences_or_missing_restart_are_rejected(self):
        for name in kit.PHYSICAL_COMPARISONS:
            for field in ("tables", "preferences_sha256"):
                changed = copy.deepcopy(self.report)
                changed["comparisons"][name]["after"] = copy.deepcopy(summary())
                changed["comparisons"][name]["after"][field] = {} if field == "tables" else "changed"
                self.save(changed)
                with self.subTest(stage=name, field=field), self.assertRaises(ValueError):
                    kit.verified_physical(self.path, self.build)
            changed = copy.deepcopy(self.report)
            del changed["comparisons"][name]
            self.save(changed)
            with self.subTest(stage=name), self.assertRaises(ValueError):
                kit.verified_physical(self.path, self.build)

    def test_backup_must_match_the_actual_original_producer_and_snapshot(self):
        for field, value in (("versionName", "0.2.0"), ("versionCode", 7), ("payloadSha256", "changed")):
            changed = copy.deepcopy(self.report)
            changed["backup"]["manifest"][field] = value
            self.save(changed)
            with self.subTest(field=field), self.assertRaises(ValueError):
                kit.verified_physical(self.path, self.build)
        changed = copy.deepcopy(self.report)
        changed["backup"]["database"] = dict(summary(), preferences_sha256="d" * 64)
        self.save(changed)
        with self.assertRaisesRegex(ValueError, "differs from the stopped baseline"):
            kit.verified_physical(self.path, self.build)

    def package(self, physical=True, channel="stable"):
        info, notes, guide = (self.root / name for name in ("build.json", "notes.md", "guide.md"))
        info.write_text(json.dumps(self.build), encoding="utf-8")
        notes.write_text("Current release notes", encoding="utf-8")
        guide.write_text("Current upgrade instructions", encoding="utf-8")
        argv = ["package", "--apk", str(self.apk), "--build-info", str(info), "--output", str(self.root / "kit"),
                "--expected-version-name", "0.2.0", "--expected-version-code", "7", "--channel", channel,
                "--release-notes", str(notes), "--upgrade-guide", str(guide)]
        for name in ("upgrade-reports", "device-reports", "compatibility-reports"):
            argv += ["--" + name, str(self.root)]
        if physical:
            argv += ["--physical-report", str(self.path)]
        validation = {"upgrade_paths": [True] * 14, "backup_compatibility": [True] * 4}
        with patch("sys.argv", argv), patch.object(kit, "validate_target"), \
                patch.object(kit, "apk_integrity", return_value={}), \
                patch.object(kit, "verified_reports", return_value=validation):
            kit.main()

    def test_stable_gate_precedes_output_and_candidate_mode_does_not_claim_stable(self):
        with self.assertRaises(ValueError):
            self.package(physical=False)
        self.assertFalse((self.root / "kit").exists())
        self.package(physical=False, channel="beta")
        self.assertIn("not the stable distribution", (self.root / "kit/README.md").read_text(encoding="utf-8"))
        self.assertFalse((self.root / "kit/physical-verification.json").exists())

    def test_stable_kit_copies_tested_bytes_and_checksums_every_distributed_entry(self):
        self.package()
        output = self.root / "kit"
        self.assertEqual(self.apk.read_bytes(), (output / "IELTS-EVO-0.2.0.apk").read_bytes())
        self.assertEqual(self.path.read_bytes(), (output / "physical-verification.json").read_bytes())
        validation = json.loads((output / "validation.json").read_text(encoding="utf-8"))
        self.assertEqual("stable", validation["channel"])
        self.assertTrue(validation["physical_upgrade"]["passed"])
        entries = {}
        for row in (output / "SHA256SUMS").read_text().splitlines():
            digest, name = row.split("  ", 1)
            self.assertNotIn(name, entries)
            self.assertEqual(digest, sha256(output / name))
            entries[name] = digest
        self.assertEqual({p.name for p in output.iterdir()}, set(entries) | {"SHA256SUMS"})


if __name__ == "__main__":
    unittest.main()
