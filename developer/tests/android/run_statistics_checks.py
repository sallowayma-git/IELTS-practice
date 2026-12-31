#!/usr/bin/env python3
"""Execute P4-05 storage, live timing interruption and fourteen-category recovery."""
import argparse
import json
from pathlib import Path

from build_info import PACKAGE
from run_dictation_checks import instrument, interrupt, RESTORE_STAGES
from upgrade_support import Adb, snapshot_summary, validate_target, write_json

PROCESS_STAGES = ("viewing", "failed")


def execute(args):
    args.output.mkdir(parents=True, exist_ok=False)
    adb = Adb(args.serial, args.output / "logs", args.adb)
    report = dict(passed=False, device_kind="emulator", commands=adb.commands, tests=[], interruptions=[])
    try:
        report["device"] = adb.identify("emulator")
        if report["device"]["sdk"] not in ("26", "37"):
            raise ValueError("Statistics evidence requires API 26 or API 37")
        adb.run("root", "root"); adb.run("root-ready", "wait-for-device")
        if adb.run("verify-root", "shell", "id", "-u") != "0":
            raise ValueError("Use a disposable rooted AOSP emulator")
        metadata = json.loads(args.build_info.read_text(encoding="utf-8")); report["build"] = metadata
        validate_target(args.apk, metadata, 11, args.test_apk)
        adb.run("install-app", "install", "-r", "-t", args.apk.resolve(), timeout=120)
        adb.run("install-tests", "install", "-r", "-t", args.test_apk.resolve(), timeout=120)
        adb.run("reset-test-app", "shell", "pm", "clear", PACKAGE)
        report["installed"] = adb.installed(metadata["apk_sha256"])
        adb.run("wake", "shell", "input", "keyevent", "82")
        adb.run("screen-size", "shell", "wm", "size", "1080x2400")
        adb.run("screen-density", "shell", "wm", "density", "420")
        adb.run("airplane", "shell", "settings", "put", "global", "airplane_mode_on", "1")
        adb.run("airplane-broadcast", "shell", "am", "broadcast", "-a", "android.intent.action.AIRPLANE_MODE", "--ez", "state", "true")
        adb.run("disable-network-links", "shell", 'for link in /sys/class/net/*; do iface=${link##*/}; if [ "$iface" != lo ]; then ip link set "$iface" down; fi; done')
        if adb.run("verify-no-default-route", "shell", "ip", "route", "show", "default"):
            raise ValueError("Statistics verification must be offline")
        report["offline"] = True
        report["window_preflight"] = adb.prepare_window(report["device"]["sdk"])
        for cls, count in (("StatisticsRepositoryTest", 4), ("StatisticsBackupTest", 3)):
            report["tests"].append(instrument(adb, cls, cls, count))
        for stage in PROCESS_STAGES:
            arguments = dict(statisticsStage=stage)
            report["tests"].append(instrument(adb, "statistics-" + stage + "-seed", "StatisticsProcessTest#seed", **arguments))
            adb.stop()
            if stage == PROCESS_STAGES[0]:
                report["roundtrip"] = snapshot_summary(adb.snapshot(args.output / "roundtrip"))
                (args.output / "roundtrip.zip").write_bytes(adb.run("roundtrip-archive", "exec-out", "run-as", PACKAGE, "cat", "files/statistics-roundtrip.zip", binary=True))
            report["interruptions"].append(interrupt(adb, args.output, "statistics", stage, arguments))
            adb.snapshot(args.output / ("statistics-" + stage + "-checkpoint"))
            (args.output / ("statistics-" + stage + "-expected.json")).write_bytes(adb.run("statistics-expected-" + stage, "exec-out", "run-as", PACKAGE, "cat", "files/statistics-process-expected.json", binary=True))
            report["tests"].append(instrument(adb, "statistics-" + stage + "-restart", "StatisticsProcessTest#verifyRestart", **arguments))
            adb.stop(); adb.snapshot(args.output / ("statistics-" + stage + "-restart"))
        for stage in RESTORE_STAGES:
            arguments = dict(restoreStage=stage, statisticsRestore="true")
            report["tests"].append(instrument(adb, "restore-" + stage + "-seed", "RestoreProcessTest#seed", **arguments))
            adb.stop(); adb.snapshot(args.output / ("restore-" + stage + "-before"))
            report["interruptions"].append(interrupt(adb, args.output, "restore", stage, arguments))
            report["tests"].append(instrument(adb, "restore-" + stage + "-restart", "RestoreProcessTest#verifyRestart", **arguments))
            adb.stop(); adb.snapshot(args.output / ("restore-" + stage + "-after"))
        if adb.run("verify-still-offline", "shell", "ip", "route", "show", "default"):
            raise ValueError("A network route appeared during statistics checks")
        report["passed"] = True
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
        try: adb.screenshot("failure")
        except Exception: pass
        raise
    finally:
        try: adb.run("logcat", "logcat", "-d", "-t", "3000")
        except Exception as error: report["passed"] = False; report["diagnostic_error"] = str(error)
        write_json(args.output / "statistics-report.json", report)
    if not report["passed"]: raise ValueError("Statistics diagnostics failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    for name in ("apk", "test-apk", "build-info", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--adb")
    execute(parser.parse_args())


if __name__ == "__main__": main()
