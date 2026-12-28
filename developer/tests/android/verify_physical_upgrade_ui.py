#!/usr/bin/env python3
"""Reopen preserved tablet data using ADB and observed UI hierarchy coordinates."""
import argparse
from datetime import datetime, timedelta, timezone
import json
from pathlib import Path
import re
import time
import xml.etree.ElementTree as ET

from upgrade_support import Adb, PACKAGE, database_snapshot, png_dimensions, snapshot_summary, write_json


class Ui:
    def __init__(self, adb):
        self.adb = adb
        self.index = 0

    def tree(self):
        for attempt in range(3):
            self.index += 1
            path = f"/sdcard/evo-p205-ui-{self.index}.xml"
            dumped = self.adb.run("ui-dump", "shell", "uiautomator", "dump", path, timeout=30)
            if "dumped to:" in dumped:
                xml = self.adb.run("ui-tree", "exec-out", "cat", path)
                return ET.fromstring(xml)
            # Retry only observation, never an action or a previous coordinate tree.
            if attempt < 2:
                time.sleep(.5)
        raise ValueError("Fresh UI hierarchy unavailable after three attempts; refusing to reuse earlier coordinates")

    @staticmethod
    def text(node):
        return " ".join(filter(None, (node.get("text"), node.get("content-desc"))))

    @staticmethod
    def bounds(node):
        values = [int(value) for value in re.findall(r"\d+", node.get("bounds", ""))]
        if len(values) != 4 or values[2] <= values[0] or values[3] <= values[1]:
            raise ValueError("UI node has no visible bounds")
        return values

    def nodes(self, predicate, scroll=False):
        for attempt in range(7 if scroll else 3):
            tree = self.tree()
            matches = [node for node in tree.iter("node") if node.get("package") == PACKAGE and predicate(node)]
            if matches:
                return matches
            if scroll:
                panes = [node for node in tree.iter("node") if node.get("package") == PACKAGE and node.get("scrollable") == "true"]
                if len(panes) != 1:
                    raise ValueError("Cannot choose an unambiguous scroll pane")
                x1, y1, x2, y2 = self.bounds(panes[0])
                self.adb.run("scroll", "shell", "input", "swipe", (x1+x2)//2, int(y1+(y2-y1)*.8),
                             (x1+x2)//2, int(y1+(y2-y1)*.25), "400")
            else:
                time.sleep(1)
        raise ValueError("Required application UI was not observed; manual completion is pending")

    def tap(self, predicate, scroll=False):
        nodes = self.nodes(predicate, scroll)
        if len(nodes) != 1:
            raise ValueError("UI target is ambiguous; no coordinate action was taken")
        x1, y1, x2, y2 = self.bounds(nodes[0])
        self.adb.run("tap-observed-node", "shell", "input", "tap", (x1+x2)//2, (y1+y2)//2)

    def text_is(self, text):
        return lambda node: node.get("text") == text or node.get("content-desc") == text

    def expect(self, text):
        self.nodes(lambda node: text in self.text(node))

    def click(self, text, scroll=False):
        self.tap(self.text_is(text), scroll)


def rows(snapshot, table):
    values = snapshot["tables"][table]
    return [dict(zip(values["columns"], row)) for row in values["rows"]]


def annotated_history(attempts, versions, notes):
    """Prefer a real annotated snapshot, not an unrelated most recent attempt."""
    if not attempts:
        raise ValueError("Existing history is required for preserving UI verification")
    assets = [json.loads(versions[note["versionId"]]["assetJson"]) for note in notes]
    return next((attempt for attempt in attempts if json.loads(attempt["attemptJson"])["asset"] in assets), attempts[0])


def execute(args):
    state_path = args.session / "session.json"
    state = json.loads(state_path.read_text(encoding="utf-8"))
    if state["stage"] != "data-verified" or state["serial"] != args.serial or state["data_preservation"] != "passed":
        raise ValueError("Complete the device-bound data upgrade verification first")
    output = args.session / "private" / args.evidence_name
    output.mkdir(parents=True, exist_ok=False)
    adb = Adb(args.serial, output, args.adb)
    ui = Ui(adb)
    report = {"device_kind": "physical", "passed": False, "target_build": state["target_build"],
              "checks": [], "commands": adb.commands}
    original = {}
    try:
        if adb.identify("physical") != state["device"]:
            raise ValueError("Physical device identity changed")
        adb.installed(state["target_build"]["apk_sha256"])
        before = database_snapshot(args.session / "private/before")
        drafts = rows(before, "drafts")
        attempts = sorted(rows(before, "attempts"), key=lambda item: item["submittedAt"], reverse=True)
        versions = {row["id"]: row for row in rows(before, "annotation_versions")}
        notes = rows(before, "annotations")
        attempt = annotated_history(attempts, versions, notes)
        annotated_assets = {versions[note["versionId"]]["assetId"] for note in notes}
        draft = next((row for row in drafts if row["assetId"] in annotated_assets), drafts[0])
        title = json.loads(draft["assetJson"])["title"]
        # Titles also contain translated text. Send only an observed ASCII word
        # through Android's input command, never arbitrary title/shell text.
        words = re.findall(r"[A-Za-z0-9]+", title)
        if not words:
            raise ValueError("Draft title requires manual search input")
        query = max(words, key=len)
        offset = adb.run("timezone-offset", "shell", "date", "+%z")
        if not re.fullmatch(r"[+-]\d{4}", offset):
            raise ValueError("Cannot resolve the tablet's displayed history timestamps")
        minutes = (int(offset[1:3])*60 + int(offset[3:])) * (1 if offset[0] == "+" else -1)
        local = datetime.fromisoformat(attempt["submittedAt"]).astimezone(timezone(timedelta(minutes=minutes)))
        history_date = local.strftime("%m月%d日 %H:%M")
        for setting in ("accelerometer_rotation", "user_rotation"):
            original[setting] = adb.run("original-" + setting, "shell", "settings", "get", "system", setting)
        adb.run("lock-rotation", "shell", "settings", "put", "system", "accelerometer_rotation", "0")
        for orientation, rotation in (("portrait", "0"), ("landscape", "1")):
            adb.run("rotate-" + orientation, "shell", "settings", "put", "system", "user_rotation", rotation)
            adb.launch()
            ui.expect("今天，读懂一篇。")
            ui.tap(lambda node: node.get("class") == "android.widget.EditText", scroll=True)
            adb.run("search-draft", "shell", "input", "text", query)
            adb.run("finish-search", "shell", "input", "keyevent", "66")
            ui.expect(title)
            ui.click("继续练习", scroll=True)
            ui.expect("已保存")
            shot = adb.screenshot(orientation + "-draft")
            width, height = png_dimensions(shot.read_bytes())
            if (width > height) != (orientation == "landscape"):
                raise ValueError("Actual screenshot orientation does not match the requested profile")
            report["checks"].append({"scenario": orientation + "-draft-reopened", "passed": True})
            ui.click("‹ 题库")
            ui.click("记录")
            # Several attempts may share a passage title. Select the observed
            # clickable card containing both its title and displayed timestamp.
            ui.tap(lambda node: node.get("clickable") == "true" and
                   any(child.get("text") == attempt["title"] for child in node.iter("node")) and
                   any(child.get("text") == history_date for child in node.iter("node")), scroll=True)
            ui.expect("本次结果已保存")
            adb.screenshot(orientation + "-history")
            report["checks"].append({"scenario": orientation + "-history-reopened", "passed": True})
            ui.click("查看原文")
            ui.tap(lambda node: re.fullmatch(r"批注（\d+）", node.get("text", "")) is not None)
            ui.expect("当前原文")
            history = json.loads(attempt["attemptJson"])
            matching = [note for note in notes if versions[note["versionId"]]["assetJson"] == json.dumps(history["asset"], ensure_ascii=False, separators=(",", ":"))]
            # Match serialized content semantically, since JSON whitespace is not identity.
            if not matching:
                matching = [note for note in notes if json.loads(versions[note["versionId"]]["assetJson"]) == history["asset"]]
            if not matching:
                raise ValueError("No existing history has a matching annotation; manual annotation navigation is required")
            ui.expect(matching[0]["note"] or matching[0]["quote"])
            adb.screenshot(orientation + "-annotations")
            report["checks"].append({"scenario": orientation + "-annotations-reopened", "passed": True})
            ui.click("关闭")
            ui.click("‹ 历史记录")
            ui.click("题库")
            adb.stop()
        after = adb.snapshot(args.session / "private" / (args.evidence_name + "-after"))
        for table in ("attempts", "annotations", "annotation_versions"):
            if before["tables"][table] != after["tables"][table]:
                raise ValueError("UI journey changed immutable records: " + table)
        prior_drafts = {row["assetId"]: row for row in drafts}
        current_drafts = {row["assetId"]: row for row in rows(after, "drafts")}
        if set(prior_drafts) != set(current_drafts):
            raise ValueError("UI journey created or removed a draft")
        for asset, prior in prior_drafts.items():
            current = current_drafts[asset]
            if prior["assetJson"] != current["assetJson"] or prior["draftId"] != current["draftId"]:
                raise ValueError("UI journey replaced a draft or its snapshot")
            old_json, new_json = json.loads(prior["draftJson"]), json.loads(current["draftJson"])
            for field in ("answers", "marked"):
                if old_json.get(field) != new_json.get(field):
                    raise ValueError("UI journey changed preserved answers or marks")
        report["after_ui"] = snapshot_summary(after)
        report["passed"] = True
    except Exception as error:
        report["error"] = f"{type(error).__name__}: {error}"
        try:
            adb.screenshot("failure")
        except Exception:
            pass
        raise
    finally:
        for setting, value in reversed(list(original.items())):
            try:
                command = ("delete", "system", setting) if value == "null" else ("put", "system", setting, value)
                adb.run("restore-" + setting, "shell", "settings", *command)
                if adb.run("readback-" + setting, "shell", "settings", "get", "system", setting) != value:
                    raise ValueError("Rotation setting restoration mismatch")
            except Exception as error:
                report["passed"] = False
                report.setdefault("cleanup_errors", []).append(str(error))
        write_json(output / "ui-report.json", report)
        if report["passed"]:
            state["ui_reopen"] = "passed"
            state["ui_evidence"] = str(output.relative_to(args.session))
            state["stage"] = "verified"
            write_json(state_path, state)
    if not report["passed"]:
        raise RuntimeError("Physical UI verification or restoration failed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", required=True)
    parser.add_argument("--session", type=Path, required=True)
    parser.add_argument("--evidence-name", default="ui")
    parser.add_argument("--adb")
    args = parser.parse_args()
    if not re.fullmatch(r"ui(?:-[a-z0-9]+)*", args.evidence_name):
        parser.error("evidence-name must be ui or ui- followed by lowercase letters/digits")
    execute(args)


if __name__ == "__main__":
    main()
