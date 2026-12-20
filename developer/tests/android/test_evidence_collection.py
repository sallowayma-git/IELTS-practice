import argparse
import json
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zlib

import collect_physical_evidence as physical
from build_info import PACKAGE, PREVIEW_CERTIFICATE, sha256
from run_device_checks import instrumentation_passed, override_value


def png(width=800, height=1280):
    def chunk(kind, payload):
        return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload) & 0xffffffff)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + chunk(b"IDAT", b"image") + chunk(b"IEND", b"")


class EvidenceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.apk = self.root / "preview.apk"
        self.apk.write_bytes(b"tested-apk")
        self.metadata = {"source_commit": "a" * 40, "package": PACKAGE,
                         "ci_run": "https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/123",
                         "apk_sha256": sha256(self.apk), "certificate_sha256": PREVIEW_CERTIFICATE}
        self.info = self.root / "build-info.json"
        self.info.write_text(json.dumps(self.metadata))

    def collector(self, **overrides):
        args = dict(action="inspect", serial="physical-device", apk=self.apk, build_info=self.info,
                    output=self.root / "evidence", orientation="portrait", scenario="reading", adb="adb",
                    apksigner="apksigner", light_confirmed=False, saved_input_confirmed=False)
        args.update(overrides)
        return physical.Collector(argparse.Namespace(**args))

    def test_instrumentation_requires_completed_non_skipped_tests(self):
        good = "INSTRUMENTATION_STATUS_CODE: 1\nINSTRUMENTATION_STATUS_CODE: 0\nOK (1 test)\n"
        self.assertTrue(instrumentation_passed(good, 1))
        for bad in ("", "OK (1 test)", good.replace(": 0", ": -3"), good.replace(": 0", ": -4"),
                    good + "FAILURES!!!", good + "INSTRUMENTATION_RESULT: shortMsg=crash", good + good):
            with self.subTest(bad=bad):
                self.assertFalse(instrumentation_passed(bad, 1))
        self.assertFalse(instrumentation_passed(good, 2))

    def test_display_restoration_distinguishes_physical_and_override(self):
        self.assertEqual("reset", override_value("Physical size: 1080x2400", "size"))
        self.assertEqual("800x1280", override_value("Physical size: 1080x2400\nOverride size: 800x1280", "size"))
        self.assertEqual("160", override_value("Physical density: 420\nOverride density: 160", "density"))

    def test_startup_requires_actual_cold_timing(self):
        self.assertEqual(321, physical.startup_ms("Status: ok\nLaunchState: COLD\nTotalTime: 321\n"))
        self.assertEqual(321, physical.startup_ms("Status: ok\nTotalTime: 321\n"))
        for bad in ("", "Status: ok", "Status: ok\nTotalTime: 0", "Status: timeout\nTotalTime: 42",
                    "Status: ok\nLaunchState: HOT\nTotalTime: 42", "Warning: already running\nStatus: ok\nTotalTime: 42"):
            with self.assertRaises(ValueError):
                physical.startup_ms(bad)

    def test_missing_performance_metrics_are_not_zero(self):
        self.assertEqual(23, physical.memory_kb("TOTAL PSS: 23"))
        self.assertEqual(45, physical.memory_kb("  TOTAL 45 12 3"))
        self.assertEqual(3, physical.frame_metrics("Total frames rendered: 100\nJanky frames: 3 (3.00%)")["janky_frames"])
        for text in ("", "TOTAL PSS: 0"):
            with self.assertRaises(ValueError):
                physical.memory_kb(text)
        for text in ("", "Total frames rendered: 0\nJanky frames: 0 (0.00%)"):
            with self.assertRaises(ValueError):
                physical.frame_metrics(text)

    def test_screenshots_require_complete_valid_png(self):
        data = png()
        self.assertEqual((800, 1280), physical.png_dimensions(data))
        for bad in (b"error", data[:-2], data + b"garbage", data[:35] + b"bad" + data[38:]):
            with self.assertRaises(ValueError):
                physical.png_dimensions(bad)

    def test_build_requires_exact_hash_certificate_and_repository_run(self):
        with patch.object(physical, "certificate", return_value=PREVIEW_CERTIFICATE):
            physical.validate_build(self.apk, self.metadata)
            for key, value in (("apk_sha256", "0" * 64), ("certificate_sha256", "0" * 64),
                               ("source_commit", "short"), ("ci_run", None), ("package", "other.app")):
                with self.subTest(key=key), self.assertRaises(ValueError):
                    physical.validate_build(self.apk, dict(self.metadata, **{key: value}))
        with patch.object(physical, "certificate", return_value="0" * 64), self.assertRaises(ValueError):
            physical.validate_build(self.apk, self.metadata)

    def test_emulator_rejected_without_adb_side_effects(self):
        collector = self.collector(serial="emulator-5554")
        with patch.object(physical.subprocess, "run") as run:
            self.assertEqual(1, collector.execute())
            run.assert_not_called()
        report = json.loads((collector.directory / "collection.json").read_text())
        self.assertEqual("failed", report["collection_status"])
        self.assertEqual("pending", report["manual_acceptance"])

    def test_adb_unauthorized_failure_keeps_diagnostics(self):
        collector = self.collector()
        with patch.object(physical.subprocess, "run", return_value=subprocess.CompletedProcess([], 1, b"", b"device unauthorized")):
            self.assertEqual(1, collector.execute())
        self.assertIn("unauthorized", (collector.directory / "device-state.txt").read_text())
        self.assertFalse(collector.report["commands"][0]["passed"])

    def test_adb_timeout_retains_a_failed_report(self):
        collector = self.collector()
        with patch.object(physical.subprocess, "run", side_effect=subprocess.TimeoutExpired("adb", 30)):
            self.assertEqual(1, collector.execute())
        self.assertEqual("failed", json.loads((collector.directory / "collection.json").read_text())["collection_status"])

    def test_wrong_orientation_and_corrupt_capture_fail(self):
        for data in (png(1280, 800), b"broken"):
            collector = self.collector()
            with patch.object(collector, "run", return_value=data), self.assertRaises(ValueError):
                collector.screenshot("screen")

    def test_startup_requires_saved_input_and_standard_font(self):
        for scale, light, saved in ((2.0, True, True), (1.0, False, True), (1.0, True, False)):
            collector = self.collector(action="startup", light_confirmed=light, saved_input_confirmed=saved)
            collector.report["device"] = {"font_scale": scale}
            with patch.object(collector, "identify"), patch.object(collector, "run") as run:
                self.assertEqual(1, collector.execute())
                run.assert_not_called()

    def test_startup_collects_five_samples_without_accepting_usability(self):
        collector = self.collector(action="startup", light_confirmed=True, saved_input_confirmed=True)
        collector.report["device"] = {"font_scale": 1.0}
        timings = ["Status: ok\nTotalTime: " + str(ms) for ms in (500, 300, 400, 200, 600)]
        with patch.object(collector, "identify"), patch.object(collector, "run", side_effect=timings) as run, \
             patch.object(collector, "screenshot"), patch.object(physical.time, "sleep"):
            self.assertEqual(0, collector.execute())
        self.assertEqual(5, run.call_count)
        self.assertEqual(400, collector.report["startup"]["median_ms"])
        self.assertEqual("pending", collector.report["manual_acceptance"])

    def test_finish_rejects_short_or_restarted_measurements(self):
        for start, pid in ((100, "42"), (0, "43")):
            collector = self.collector(action="finish", light_confirmed=True)
            collector.report.update(device={"font_scale": 1.0}, build=self.metadata)
            state = collector.args.output / "portrait" / "reading" / "performance-start.json"
            state.write_text(json.dumps({"started_epoch": start, "pid": "42", "apk_sha256": self.metadata["apk_sha256"]}))
            with patch.object(collector, "identify"), patch.object(physical.time, "time", return_value=120), \
                 patch.object(collector, "run", return_value=pid):
                self.assertEqual(1, collector.execute())


if __name__ == "__main__":
    unittest.main()
