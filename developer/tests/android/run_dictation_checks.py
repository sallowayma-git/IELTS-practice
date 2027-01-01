#!/usr/bin/env python3
"""Execute P4-04 against a disposable emulator and retain independently readable evidence."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import time
import urllib.request

from build_info import PACKAGE, sha256
from run_device_checks import instrumentation_passed
from upgrade_support import Adb, RUNNER, snapshot_summary, validate_target, write_json

ENGINE = "com.reecedunn.espeak"
ENGINE_URL = "https://github.com/espeak-ng/espeak-ng/releases/download/1.52.0/espeak-1.52.0-signed.apk"
ENGINE_SHA256 = "741b46abf84d843f9b0cce80136f60ffee9b9fe591601b9701aa2a9ff99c9ddf"
ENGINE_RESOURCE_VERSION = "a65a7d90fcc24719787bbf278e18c48d6e42d164473ab181db9337834e4bf56c"
PROCESS_STAGES = ("input", "playing", "feedback", "final")
RESTORE_STAGES = ("reading", "transaction", "committed")


def install_engine(adb, apk):
    apk = Path(apk)
    if not apk.exists():
        apk.parent.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(ENGINE_URL, timeout=90) as source, apk.open("wb") as target:
            while chunk := source.read(1024 * 1024):
                target.write(chunk)
    if sha256(apk) != ENGINE_SHA256:
        raise ValueError("eSpeak test dependency digest differs from the approved official APK")
    adb.run("install-official-espeak", "install", "-r", apk.resolve(), timeout=120)
    installed = adb.run("espeak-package", "shell", "pm", "path", ENGINE)
    if not installed.startswith("package:/data/app/") or "\n" in installed:
        raise ValueError("Expected the single official eSpeak APK")
    payload = adb.run("espeak-installed-apk", "exec-out", "cat", installed[8:], binary=True)
    if hashlib.sha256(payload).hexdigest() != ENGINE_SHA256:
        raise ValueError("Installed eSpeak differs from the approved APK")
    adb.run("initialize-espeak-resources", "shell", "am", "start", "-W", "-n", ENGINE + "/.DownloadVoiceData")
    resources = "/data/user_de/0/" + ENGINE + "/app_voices/espeak-ng-data"
    resource_check = "'for f in version intonations phondata phonindex phontab en_dict; do test -s " + resources + "/$f || exit 0; done; echo ready'"
    for _ in range(60):
        ready = adb.run("espeak-resources", "shell", "sh", "-c", resource_check)
        activities = adb.run("espeak-installer-activities", "shell", "dumpsys", "activity", "top")
        if ready == "ready" and ENGINE + "/.DownloadVoiceData" not in activities:
            break
        time.sleep(1)
    else:
        raise ValueError("eSpeak did not finish extracting its bundled English resources")
    adb.run("default-offline-engine", "shell", "settings", "put", "secure", "tts_default_synth", ENGINE)
    # Do not open eSpeakActivity: it can start another resource extraction.
    # Close the finished installer before tests change display/font/night settings.
    adb.run("close-espeak-setup", "shell", "am", "force-stop", ENGINE)
    if adb.run("verify-espeak-setup-stopped", "shell", "pidof", ENGINE, missing=True):
        raise ValueError("The speech resource setup process must stop before product tests")
    if adb.run("espeak-resources-after-stop", "shell", "sh", "-c", resource_check) != "ready":
        raise ValueError("Speech resources disappeared after closing setup")
    if adb.run("espeak-resource-version", "shell", "cat", resources + "/version") != ENGINE_RESOURCE_VERSION:
        raise ValueError("Speech resource extraction did not write the official completion version")
    return {"package": ENGINE, "version": "1.52.0", "source": ENGINE_URL, "sha256": ENGINE_SHA256,
            "license": "GPL-3.0-or-later", "resources": resources, "installed_bytes_verified": True,
            "setup_activity_stopped": True, "resource_version": ENGINE_RESOURCE_VERSION}


def instrument(adb, label, method, expected=1, **arguments):
    command = ["shell", "am", "instrument", "-w", "-r", "-e", "class", "org.ielts.evo.android." + method]
    for key, value in arguments.items():
        command.extend(("-e", key, value))
    output = adb.run(label, *command, RUNNER, timeout=360)
    if not instrumentation_passed(output, expected):
        adb.commands[-1]["passed"] = False
        raise ValueError(label + ": missing, failed or skipped instrumented tests")
    return {"name": label, "expected_tests": expected, "passed": True, "log": adb.commands[-1]["log"]}


def interrupt(adb, output, kind, stage, arguments):
    cls = {"dictation": "DictationProcessTest", "restore": "RestoreProcessTest", "statistics": "StatisticsProcessTest"}[kind]
    command = [adb.executable, "-s", adb.serial, "shell", "am", "instrument", "-w", "-r", "-e", "class",
               "org.ielts.evo.android." + cls + "#interruptAtStage"]
    for key, value in arguments.items():
        command.extend(("-e", key, value))
    command.append(RUNNER)
    signal = "files/" + kind + "-test-ready"
    with (output / f"{kind}-{stage}-interrupted.txt").open("w", encoding="utf-8") as log:
        process = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 90
            while time.monotonic() < deadline:
                if process.poll() is not None:
                    raise ValueError("Checkpoint process exited before observation")
                observed = subprocess.run([adb.executable, "-s", adb.serial, "exec-out", "run-as", PACKAGE, "cat", signal], capture_output=True, timeout=10)
                if observed.returncode == 0 and observed.stdout.decode().strip() == stage:
                    break
                time.sleep(.25)
            else:
                raise ValueError("Process checkpoint was not observed")
            if adb.run("checkpoint-observed-" + stage, "exec-out", "run-as", PACKAGE, "cat", signal) != stage:
                raise ValueError("Checkpoint changed before process termination")
            pid = adb.run("checkpoint-pid", "shell", "pidof", PACKAGE)
            if not pid:
                raise ValueError("Checkpoint has no live application process")
            adb.stop(); process.wait(timeout=30)
            return dict(kind=kind, stage=stage, checkpoint_observed=True, process_stopped=True,
                        intentionally_interrupted=True, junit_pass=False, pid=pid)
        finally:
            if process.poll() is None:
                adb.stop(); process.wait(timeout=30)


def execute(args):
    args.output.mkdir(parents=True, exist_ok=False)
    adb = Adb(args.serial, args.output / "logs", args.adb)
    report = {"passed": False, "device_kind": "emulator", "commands": adb.commands, "tests": [], "interruptions": []}
    try:
        report["device"] = adb.identify("emulator")
        if report["device"]["sdk"] not in ("26", "37"):
            raise ValueError("Dictation evidence requires API 26 or 37")
        adb.run("root", "root"); adb.run("root-ready", "wait-for-device")
        if adb.run("verify-root", "shell", "id", "-u") != "0":
            raise ValueError("This evidence runner requires a rooted disposable AOSP emulator")
        metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
        validate_target(args.apk, metadata, 10, args.test_apk); report["build"] = metadata
        report["engine"] = install_engine(adb, args.engine_apk)
        adb.run("install-app", "install", "-r", "-t", args.apk.resolve(), timeout=120)
        adb.run("install-tests", "install", "-r", "-t", args.test_apk.resolve(), timeout=120)
        adb.run("reset-test-app", "shell", "pm", "clear", PACKAGE)
        report["installed"] = adb.installed(metadata["apk_sha256"])
        adb.run("wake", "shell", "input", "keyevent", "82")
        adb.run("screen-size", "shell", "wm", "size", "1080x2400")
        adb.run("screen-density", "shell", "wm", "density", "420")
        adb.run("enable-soft-keyboard", "shell", "settings", "put", "secure", "show_ime_with_hard_keyboard", "1")
        if adb.run("verify-soft-keyboard-setting", "shell", "settings", "get", "secure", "show_ime_with_hard_keyboard") != "1":
            raise ValueError("Dictation layout evidence requires the real soft keyboard")
        adb.run("airplane", "shell", "settings", "put", "global", "airplane_mode_on", "1")
        adb.run("airplane-broadcast", "shell", "am", "broadcast", "-a", "android.intent.action.AIRPLANE_MODE", "--ez", "state", "true")
        adb.run("disable-network-links", "shell", 'for link in /sys/class/net/*; do iface=${link##*/}; if [ "$iface" != lo ]; then ip link set "$iface" down; fi; done')
        if adb.run("verify-no-default-route", "shell", "ip", "route", "show", "default"):
            raise ValueError("Offline playback must have no default route")
        report["offline"] = True
        report["window_preflights"] = {}
        for cls, count in (("DictationRepositoryTest", 6), ("DictationBackupTest", 2), ("DictationSpeechTest", 3)):
            report["tests"].append(instrument(adb, cls, cls, count))
        adb.run("tts-proof", "pull", f"/sdcard/Android/data/{PACKAGE}/files/dictation/offline-tts.json", args.output / "offline-tts.json")
        for profile, font, night in (("standard", "1.0", "no"), ("large-dark", "2.0", "yes")):
            adb.run("font-" + profile, "shell", "settings", "put", "system", "font_scale", font)
            adb.run("night-" + profile, "shell", "cmd", "uimode", "night", night)
            report["window_preflights"][profile] = adb.prepare_window(report["device"]["sdk"])
            report["tests"].append(instrument(adb, "ui-" + profile, "DictationUiTest", 2, dictationFont=font, dictationNight=night))
            adb.run("screenshots-" + profile, "pull", f"/sdcard/Android/data/{PACKAGE}/files/screenshots", args.output / profile)
        adb.run("font-reset", "shell", "settings", "put", "system", "font_scale", "1.0")
        adb.run("night-reset", "shell", "cmd", "uimode", "night", "no")
        for stage in PROCESS_STAGES:
            arguments = dict(dictationStage=stage)
            report["tests"].append(instrument(adb, "dictation-" + stage + "-seed", "DictationProcessTest#seed", **arguments))
            adb.stop()
            if stage == PROCESS_STAGES[0]:
                report["roundtrip"] = snapshot_summary(adb.snapshot(args.output / "roundtrip"))
                (args.output / "roundtrip.zip").write_bytes(adb.run("roundtrip-archive", "exec-out", "run-as", PACKAGE, "cat", "files/dictation-roundtrip.zip", binary=True))
            report["interruptions"].append(interrupt(adb, args.output, "dictation", stage, arguments))
            adb.snapshot(args.output / ("dictation-" + stage + "-checkpoint"))
            expected = adb.run("dictation-expected-" + stage, "exec-out", "run-as", PACKAGE, "cat", "files/dictation-process-expected.json", binary=True)
            (args.output / ("dictation-" + stage + "-expected.json")).write_bytes(expected)
            report["tests"].append(instrument(adb, "dictation-" + stage + "-restart", "DictationProcessTest#verifyRestart", **arguments))
            adb.stop(); adb.snapshot(args.output / ("dictation-" + stage + "-restart"))
        for stage in RESTORE_STAGES:
            arguments = dict(restoreStage=stage, dictationRestore="true")
            report["tests"].append(instrument(adb, "restore-" + stage + "-seed", "RestoreProcessTest#seed", **arguments))
            adb.stop(); adb.snapshot(args.output / ("restore-" + stage + "-before"))
            report["interruptions"].append(interrupt(adb, args.output, "restore", stage, arguments))
            report["tests"].append(instrument(adb, "restore-" + stage + "-restart", "RestoreProcessTest#verifyRestart", **arguments))
            adb.stop(); adb.snapshot(args.output / ("restore-" + stage + "-after"))
        if adb.run("verify-still-offline", "shell", "ip", "route", "show", "default"):
            raise ValueError("A network route appeared during offline tests")
        report["passed"] = True
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
        try: adb.screenshot("failure")
        except Exception: pass
        raise
    finally:
        try: adb.run("logcat", "logcat", "-d", "-t", "3000")
        except Exception as error: report["passed"] = False; report["diagnostic_error"] = str(error)
        write_json(args.output / "dictation-report.json", report)
    if not report["passed"]: raise ValueError("Dictation diagnostics failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    for name in ("apk", "test-apk", "build-info", "engine-apk", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--adb")
    execute(parser.parse_args())


if __name__ == "__main__": main()
