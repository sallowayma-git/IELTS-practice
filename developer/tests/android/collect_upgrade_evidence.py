#!/usr/bin/env python3
"""Preserve a physical tablet's data through prepare/install/verify upgrade stages.

Raw snapshots and UI captures belong in a private, ignored local directory.
This tool never uninstalls, clears data, downgrades, roots or runs instrumentation.
"""
import argparse
import json
from pathlib import Path

from upgrade_support import (Adb, baselines, compare_snapshots, database_snapshot,
                             snapshot_summary, validate_target, write_json)


def execute(args):
    metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
    baseline, spec = physical_baseline(args)
    validate_target(args.apk, metadata, spec["version_code"])
    state_path = args.output / "session.json"
    if args.action == "prepare":
        if not args.saved_input_confirmed:
            raise ValueError("Confirm saved input before prepare can stop the application")
        args.output.mkdir(parents=True, exist_ok=False)
        state = {"device_kind": "physical", "serial": args.serial, "baseline": baseline,
                 "baseline_build": spec, "target_build": metadata, "stage": "preparing",
                 "data_preservation": "pending", "ui_reopen": "pending"}
    else:
        state = json.loads(state_path.read_text(encoding="utf-8"))
        if state["serial"] != args.serial or state["target_build"] != metadata or state["baseline_build"] != spec:
            raise ValueError("Session belongs to a different device, baseline or target build")
        allowed = {"install": ("prepared",), "verify": ("installing", "installed")}
        if state["stage"] not in allowed[args.action]:
            raise ValueError("Stage already completed or prerequisites missing; inspect session before retrying")
    logs = args.output / "private" / args.action
    logs.mkdir(parents=True, exist_ok=False)
    adb = Adb(args.serial, logs, args.adb)
    record = {"action": args.action, "passed": False, "commands": adb.commands}
    state.setdefault("actions", []).append(record)
    try:
        identity = adb.identify("physical")
        if args.action == "prepare":
            state["device"] = identity
            state["installed_before"] = adb.installed(spec["apk_sha256"])
            adb.stop()
            before = adb.snapshot(args.output / "private/before")
            if before["room_version"] != 2:
                raise ValueError("The physical baseline must have Room schema 2")
            state["before"] = snapshot_summary(before)
            missing = [name for name in ("drafts", "attempts", "annotations") if not before["tables"][name]["rows"]]
            if missing:
                raise ValueError("Create missing samples through the application UI, then prepare a new session: " + ", ".join(missing))
            state["stage"] = "prepared"
        else:
            if identity != state["device"]:
                raise ValueError("Physical device identity changed")
            before = database_snapshot(args.output / "private/before")
            if snapshot_summary(before) != state["before"]:
                raise ValueError("Prepared snapshot differs from the saved session")
            if args.action == "install":
                if not args.saved_input_confirmed:
                    raise ValueError("Confirm saved input before installation")
                adb.installed(spec["apk_sha256"])
                adb.stop()
                latest = adb.snapshot(args.output / "private/preinstall")
                compare_snapshots(before, latest)
                state["stage"] = "installing"
                write_json(state_path, state)
                adb.run("upgrade-app", "install", "-r", args.apk.resolve(), timeout=120)
                state["installed_target"] = adb.installed(metadata["apk_sha256"])
                state["stage"] = "installed"
            else:
                state["installed_target"] = adb.installed(metadata["apk_sha256"])
                for name in ("after", "restart"):
                    adb.launch()
                    adb.wait_for_schema()
                    adb.screenshot(name + "-library")
                    adb.stop()
                    state[name + "_comparison"] = compare_snapshots(before, adb.snapshot(args.output / "private" / name))
                state["data_preservation"] = "passed"
                state["stage"] = "data-verified"
                # UI reopen is independently verified afterward; this stage
                # never promotes installation or a screenshot to UI acceptance.
        record["passed"] = True
    except Exception as error:
        record["error"] = f"{type(error).__name__}: {error}"
        raise
    finally:
        write_json(state_path, state)
    print(json.dumps({"stage": state["stage"], "data_preservation": state["data_preservation"],
                      "ui_reopen": state["ui_reopen"]}))


def physical_baseline(args):
    apk = getattr(args, "baseline_apk", None)
    info = getattr(args, "baseline_build_info", None)
    if bool(apk) != bool(info):
        raise ValueError("Supply both baseline APK and its trusted build-info.json")
    if apk is None:
        return "p2-04", baselines()["baselines"]["p2-04"]
    metadata = json.loads(info.read_text(encoding="utf-8"))
    # Verify the baseline's actual manifest, hash and authorized certificate too.
    validate_target(apk, metadata, 0)
    return "installed-build", metadata


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("prepare", "install", "verify"))
    parser.add_argument("--serial", required=True)
    for name in ("apk", "build-info", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--adb")
    parser.add_argument("--baseline-apk", type=Path)
    parser.add_argument("--baseline-build-info", type=Path)
    parser.add_argument("--saved-input-confirmed", action="store_true")
    execute(parser.parse_args())


if __name__ == "__main__":
    main()
