#!/usr/bin/env python3
"""Collect evidence while the operator manually tests one physical Android tablet.

This tool never installs/uninstalls packages, clears app data, roots a device,
changes device settings, or invokes instrumentation. Only `startup` force-stops
and launches the preview, after the operator has saved all input. `begin` resets
the preview's graphics counters. Collection success is not usability acceptance.
"""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import statistics
import struct
import subprocess
import sys
import time
import zlib

from build_info import PACKAGE, PREVIEW_CERTIFICATE, certificate, sha256

COMPONENT = PACKAGE + "/org.ielts.evo.android.MainActivity"


def png_dimensions(data):
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("Screenshot is not a PNG")
    offset, dimensions, image = 8, None, False
    while offset + 12 <= len(data):
        length = struct.unpack(">I", data[offset:offset + 4])[0]
        end = offset + 12 + length
        if end > len(data):
            raise ValueError("Truncated screenshot")
        kind = data[offset + 4:offset + 8]
        payload = data[offset + 8:offset + 8 + length]
        crc = struct.unpack(">I", data[end - 4:end])[0]
        if zlib.crc32(kind + payload) & 0xffffffff != crc:
            raise ValueError("Corrupt screenshot chunk")
        if kind == b"IHDR":
            if dimensions is not None or offset != 8 or length != 13:
                raise ValueError("Invalid screenshot header")
            dimensions = struct.unpack(">II", payload[:8])
        if kind == b"IDAT":
            image = image or bool(payload)
        if kind == b"IEND":
            if end != len(data) or not image or not dimensions or min(dimensions) <= 0:
                raise ValueError("Incomplete screenshot")
            return dimensions
        offset = end
    raise ValueError("Missing screenshot terminator")


def startup_ms(text):
    status = re.search(r"^Status:\s*ok\s*$", text, re.MULTILINE)
    value = re.search(r"^TotalTime:\s*(\d+)\s*$", text, re.MULTILINE)
    if not status or not value or int(value[1]) <= 0 or "Warning:" in text:
        raise ValueError("No successful measured cold launch in activity-manager output")
    state = re.search(r"^LaunchState:\s*(\S+)", text, re.MULTILINE)
    if state and state[1] != "COLD":
        raise ValueError("Activity manager did not report a cold launch")
    return int(value[1])


def frame_metrics(text):
    frames = re.search(r"Total frames rendered:\s*(\d+)", text)
    janky = re.search(r"Janky frames:\s*(\d+)\s*\(([\d.]+)%\)", text)
    if not frames or not janky or int(frames[1]) <= 0:
        raise ValueError("Missing or empty graphics frame measurements")
    return {"total_frames": int(frames[1]), "janky_frames": int(janky[1]), "janky_percent": float(janky[2])}


def memory_kb(text):
    match = re.search(r"TOTAL PSS:\s*(\d+)", text) or re.search(r"^\s*TOTAL\s+(\d+)\s", text, re.MULTILINE)
    if not match or int(match[1]) <= 0:
        raise ValueError("Missing application PSS measurement")
    return int(match[1])


def validate_build(apk, metadata, signer=None):
    if metadata.get("package") != PACKAGE:
        raise ValueError("Build metadata identifies a different application")
    if not re.fullmatch(r"[0-9a-f]{40}", metadata.get("source_commit", "")):
        raise ValueError("Build metadata needs a full source commit")
    if not re.fullmatch(r"https://github\.com/k-undurkhaan-2/EVO-in-Android/actions/runs/\d+", metadata.get("ci_run") or ""):
        raise ValueError("Use build-info.json from the trusted repository CI run")
    if metadata.get("apk_sha256") != sha256(apk):
        raise ValueError("APK hash does not match build-info.json")
    verified = certificate(apk, signer)
    if verified != PREVIEW_CERTIFICATE or metadata.get("certificate_sha256") != verified:
        raise ValueError("APK does not use the authorized persistent preview certificate")


class Collector:
    def __init__(self, args):
        self.args = args
        self.started = time.time()
        self.report = {"device_kind": "physical", "serial": args.serial, "action": args.action, "scenario": args.scenario,
                       "orientation": args.orientation, "collection_status": "failed", "manual_acceptance": "pending",
                       "started_at": datetime.now(timezone.utc).isoformat(), "commands": []}
        stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
        self.directory = args.output / args.orientation / args.scenario / (stamp + "-" + args.action)
        self.directory.mkdir(parents=True, exist_ok=False)
        self.adb = args.adb or (str(Path(os.environ["ANDROID_HOME"]) / "platform-tools" / ("adb.exe" if os.name == "nt" else "adb"))
                                if os.environ.get("ANDROID_HOME") else "adb")

    def run(self, label, *command, binary=False, timeout=30):
        path = self.directory / (label + (".png" if binary else ".txt"))
        entry = {"name": label, "passed": False, "log": path.name}
        self.report["commands"].append(entry)
        try:
            result = subprocess.run([self.adb, "-s", self.args.serial, *map(str, command)], capture_output=True, timeout=timeout)
        except (subprocess.TimeoutExpired, OSError) as error:
            path.with_suffix(".txt").write_text(str(error), encoding="utf-8")
            raise RuntimeError(f"{label}: {error}") from error
        if binary:
            path.write_bytes(result.stdout)
            if result.stderr:
                path.with_suffix(".stderr.txt").write_bytes(result.stderr)
        else:
            path.write_bytes(result.stdout + result.stderr)
        if result.returncode:
            raise RuntimeError(f"{label}: ADB exited {result.returncode}: {result.stderr.decode('utf-8', errors='replace')}")
        entry["passed"] = True
        return result.stdout if binary else result.stdout.decode("utf-8", errors="replace").strip()

    def screenshot(self, name):
        dimensions = png_dimensions(self.run(name, "exec-out", "screencap", "-p", binary=True))
        actual = "landscape" if dimensions[0] > dimensions[1] else "portrait"
        if actual != self.args.orientation:
            raise ValueError(f"Requested {self.args.orientation}, screenshot is {actual}; rotate the tablet first")
        return {"width_px": dimensions[0], "height_px": dimensions[1]}

    def identify(self):
        if self.args.serial.startswith("emulator-"):
            raise ValueError("This collector requires a physical device; use run_device_checks.py for emulators")
        if self.run("device-state", "get-state") != "device":
            raise ValueError("The selected device must be connected and authorized")
        if self.run("device-qemu", "shell", "getprop", "ro.kernel.qemu") == "1":
            raise ValueError("Emulator evidence cannot be recorded as physical-device evidence")
        metadata = json.loads(self.args.build_info.read_text(encoding="utf-8"))
        validate_build(self.args.apk, metadata, self.args.apksigner)
        self.report["build"] = metadata
        info = {}
        for key, prop in {"manufacturer": "ro.product.manufacturer", "model": "ro.product.model",
                          "sdk": "ro.build.version.sdk", "release": "ro.build.version.release",
                          "fingerprint": "ro.build.fingerprint", "abi": "ro.product.cpu.abi"}.items():
            info[key] = self.run("device-" + key, "shell", "getprop", prop)
            if not info[key]:
                raise ValueError("Missing device property: " + prop)
        if int(info["sdk"]) < 26:
            raise ValueError("The preview requires Android API 26 or later")
        info["screen"] = self.run("screen", "shell", "wm", "size")
        info["density"] = self.run("density", "shell", "wm", "density")
        info["font_scale_setting"] = self.run("font-scale", "shell", "settings", "get", "system", "font_scale")
        info["font_scale"] = 1.0 if info["font_scale_setting"] == "null" else float(info["font_scale_setting"])
        info["input_method"] = self.run("input-method", "shell", "settings", "get", "secure", "default_input_method")
        info["screenshot"] = self.screenshot("initial-screen")
        self.report["device"] = info
        paths = self.run("installed-package", "shell", "pm", "path", PACKAGE).splitlines()
        if len(paths) != 1 or not paths[0].startswith("package:"):
            raise ValueError("Install the supplied monolithic preview APK before collecting evidence")
        installed = self.directory / "installed.apk"
        self.run("verify-installed-apk", "pull", paths[0][8:], installed, timeout=60)
        if sha256(installed) != metadata["apk_sha256"]:
            raise ValueError("Installed app differs from the supplied APK; evidence would identify the wrong build")
        # Only this collector's temporary pulled copy is removed; the tablet is unchanged.
        installed.unlink()
        binding = {"build": metadata, "serial": self.args.serial, "fingerprint": info["fingerprint"], "model": info["model"]}
        session = self.args.output / "session.json"
        if session.exists():
            if json.loads(session.read_text(encoding="utf-8")) != binding:
                raise ValueError("Output directory already belongs to a different build or tablet; use a new directory")
        else:
            session.write_text(json.dumps(binding, indent=2) + "\n", encoding="utf-8")

    def collect(self):
        self.identify()
        args = self.args
        if args.action in {"startup", "begin", "finish"}:
            if abs(self.report["device"]["font_scale"] - 1.0) > .01 or not args.light_confirmed:
                raise ValueError("Performance baseline requires 100% fonts and --light-confirmed after selecting Light in the app")
        if args.action == "startup":
            if not args.saved_input_confirmed:
                raise ValueError("Save all input before --saved-input-confirmed: startup stops and restarts the preview")
            samples = []
            for index in range(5):
                samples.append(startup_ms(self.run(f"cold-start-{index + 1}", "shell", "am", "start", "-S", "-W", "-n", COMPONENT, timeout=60)))
                time.sleep(2)
                self.screenshot(f"cold-start-{index + 1}-screen")
            self.report["startup"] = {"total_time_ms": samples, "median_ms": statistics.median(samples),
                                      "minimum_ms": min(samples), "maximum_ms": max(samples),
                                      "content_ready_observation": "pending manual observation; TotalTime is initial display, not full readiness"}
        state_path = args.output / args.orientation / args.scenario / "performance-start.json"
        if args.action == "begin":
            if state_path.exists():
                raise ValueError("A baseline already exists for this scenario; choose a new scenario ID for a repeat")
            pid = self.run("app-pid-before", "shell", "pidof", PACKAGE)
            if not re.fullmatch(r"\d+", pid):
                raise ValueError("Expected one running preview process")
            pss = memory_kb(self.run("memory-before", "shell", "dumpsys", "meminfo", PACKAGE))
            self.run("reset-frame-counters", "shell", "dumpsys", "gfxinfo", PACKAGE, "reset")
            state = {"started_epoch": time.time(), "pss_kb": pss, "evidence": str(self.directory.relative_to(args.output)),
                     "apk_sha256": self.report["build"]["apk_sha256"], "pid": self.run("app-pid", "shell", "pidof", PACKAGE)}
            if state["pid"] != pid:
                raise ValueError("Application restarted while beginning the baseline")
            state_path.write_text(json.dumps(state, indent=2) + "\n", encoding="utf-8")
            print("Baseline started. Perform the documented 60-second reading journey, then run finish.")
        if args.action == "finish":
            state = json.loads(state_path.read_text(encoding="utf-8"))
            elapsed = time.time() - state["started_epoch"]
            if elapsed < 60:
                raise ValueError("Complete at least 60 seconds of the documented reading journey before finish")
            if state.get("finished"):
                raise ValueError("This baseline is already complete; choose a new scenario ID for a repeat")
            if state["apk_sha256"] != self.report["build"]["apk_sha256"] or state["pid"] != self.run("app-pid", "shell", "pidof", PACKAGE):
                raise ValueError("Application build or process changed during the baseline")
            frames = frame_metrics(self.run("frames-after", "shell", "dumpsys", "gfxinfo", PACKAGE, "framestats"))
            after = memory_kb(self.run("memory-after", "shell", "dumpsys", "meminfo", PACKAGE))
            if state["pid"] != self.run("app-pid-after", "shell", "pidof", PACKAGE):
                raise ValueError("Application restarted while collecting baseline metrics")
            self.report["performance"] = {"elapsed_seconds": round(elapsed, 2), "frames": frames,
                                          "pss_before_kb": state["pss_kb"], "pss_after_kb": after, "begin_evidence": state["evidence"]}
            self.run("application-log", "logcat", "-d", "--pid=" + state["pid"], "-t", "1500")
            state["finished"] = str(self.directory.relative_to(args.output))
            state_path.write_text(json.dumps(state, indent=2) + "\n", encoding="utf-8")
        if args.action == "capture":
            self.report["screenshot"] = self.screenshot("scenario-screen")
        self.report["collection_status"] = "passed"

    def execute(self):
        try:
            self.collect()
            return 0
        except (OSError, ValueError, RuntimeError, KeyError, subprocess.SubprocessError) as error:
            self.report["error"] = str(error)
            print(str(error), file=sys.stderr)
            return 1
        finally:
            self.report["duration_seconds"] = round(time.time() - self.started, 2)
            path = self.directory / "collection.json"
            path.write_text(json.dumps(self.report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
            print(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("inspect", "startup", "begin", "capture", "finish"))
    parser.add_argument("--serial", required=True)
    parser.add_argument("--apk", type=Path, required=True)
    parser.add_argument("--build-info", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--orientation", choices=("portrait", "landscape"), required=True)
    parser.add_argument("--scenario", required=True)
    parser.add_argument("--adb")
    parser.add_argument("--apksigner")
    parser.add_argument("--light-confirmed", action="store_true")
    parser.add_argument("--saved-input-confirmed", action="store_true")
    args = parser.parse_args()
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,63}", args.scenario):
        parser.error("scenario must be 1-64 lowercase letters, digits or hyphens")
    return Collector(args).execute()


if __name__ == "__main__":
    raise SystemExit(main())
