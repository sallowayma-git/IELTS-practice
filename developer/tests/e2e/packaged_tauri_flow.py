#!/usr/bin/env python3
"""Truthful packaged Tauri 2 smoke gate.

This deliberately speaks the WebDriver HTTP protocol directly, so the gate
has no hidden Playwright/file:// fallback.  Set TAURI_APP_BINARY to a built
Tauri executable and ensure tauri-driver plus the platform native driver are
on PATH (or set TAURI_DRIVER/TAURI_NATIVE_DRIVER). On Windows the native driver
is chosen to match the installed WebView2 runtime (see webdriver_select.py).
"""
from __future__ import annotations

import base64
import ctypes
import hashlib
import http.server
import io
import json
import math
import os
import shutil
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
import wave
from contextlib import closing
from datetime import date, datetime, timedelta, timezone
from pathlib import Path
from typing import NamedTuple

from webdriver_select import DriverSelectionError, installed_webview2_version, select_native_driver

ROOT = Path(__file__).resolve().parents[3]
REPORT = ROOT / "developer/tests/e2e/reports/suite-practice-flow-report.json"
READING_SCREENSHOT = ROOT / "developer/tests/e2e/reports/reading-practice-current.png"
LIBRARY_SCREENSHOT = ROOT / "developer/tests/e2e/reports/library-current.png"
SETTINGS_SCREENSHOT = ROOT / "developer/tests/e2e/reports/settings-current.png"
HISTORY_SCREENSHOT = ROOT / "developer/tests/e2e/reports/history-current.png"
COMPOSE_SCREENSHOT = ROOT / "developer/tests/e2e/reports/compose-current.png"
TOPICS_SCREENSHOT = ROOT / "developer/tests/e2e/reports/topics-current.png"
NOTEBOOK_SCREENSHOT = ROOT / "developer/tests/e2e/reports/notebook-current.png"
NOTEBOOK_WEEKLY_SCREENSHOT = ROOT / "developer/tests/e2e/reports/notebook-weekly-current.png"
DRIVER_LOG = ROOT / "developer/tests/e2e/reports/tauri-driver.log"
LISTENING_SCREENSHOT = ROOT / "developer/tests/e2e/reports/listening-practice-current.png"
LISTENING_LIBRARY_SCREENSHOT = ROOT / "developer/tests/e2e/reports/listening-library-current.png"
# Staged over the shipped (empty) `listening` resource so the packaged app seeds
# a deterministic exam: resource_dir()/listening/manifest.json is read at startup.
LISTENING_FIXTURE = ROOT / "developer/tests/fixtures/listening-pack"
# crates/ielts-db/migrations/0001_baseline.sql seeds these keys.
# They are a required subset, not an exact inventory: a later migration may add
# a listening skill or label, but none of these may vanish or go inactive.
LISTENING_SKILL_KEYS = (
    "listening.form_completion",
    "listening.notes_completion",
    "listening.table_completion",
    "listening.flow_chart_completion",
    "listening.summary_completion",
    "listening.sentence_completion",
    "listening.single_choice",
    "listening.multi_choice",
    "listening.matching",
    "listening.map_labelling",
    "listening.plan_labelling",
    "listening.diagram_completion",
    "listening.short_answer",
)
READING_P95_BUDGET_MS = 3000
FAKE_NOW_ENV = "IELTS_EVO_FAKE_NOW"
WEEKLY_MIN_OBSERVATIONS = 8  # ielts_db::WEEKLY_MIN_OBSERVATIONS
WEEKLY_TITLE = "这一周的练习回顾"
# A non-empty wrong answer is a real negative skill signal; a blank is not.
PACKAGED_WRONG_ANSWER = "__packaged_wrong__"
# Deterministic preference among question kinds present in two or more assets.
WEEKLY_KIND_PRIORITY = ("true_false_not_given", "matching_headings", "summary_completion")
# Mirrors crates/ielts-db/src/reading/assets.rs::matching_subtype, in order.
MATCHING_SUBTYPE_RULES = (
    (("list of headings", "correct heading"), "matching_headings"),
    (("paragraph contains", "section contains"), "matching_information"),
    (("correct ending", "sentence ending"), "matching_sentence_endings"),
    (("complete the summary",), "summary_completion"),
    (("classify the following",), "classification"),
    (("match each",), "matching_features"),
)


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def runtime_source_fingerprint() -> str:
    source_root = ROOT / "agent-runtime-python"
    paths = [source_root / "sidecar_entry.py", source_root / "pyproject.toml"]
    paths.extend((source_root / "src").rglob("*.py"))
    digest = hashlib.sha256()
    for path in sorted(paths, key=lambda item: item.relative_to(ROOT).as_posix()):
        digest.update(path.relative_to(ROOT).as_posix().encode("utf-8") + b"\0")
        digest.update(bytes.fromhex(sha256_file(path)))
    return digest.hexdigest()


def git_value(*args: str) -> str | None:
    try:
        result = subprocess.run(
            ["git", *args], cwd=ROOT, capture_output=True, text=True, timeout=10, check=False
        )
        value = result.stdout.strip()
        return value or None
    except (OSError, subprocess.SubprocessError):
        return None


def latest_shipping_source_mtime() -> float:
    roots = (
        ROOT / "apps/writing-vue/src",
        ROOT / "src-tauri/src",
        ROOT / "src-tauri/capabilities",
        ROOT / "src-tauri/permissions",
        ROOT / "plug",
        ROOT / "crates/ielts-domain/src",
        ROOT / "crates/ielts-db/src",
        ROOT / "crates/ielts-application/src",
        ROOT / "crates/ielts-ota/src",
        ROOT / "crates/ielts-db/migrations",
        ROOT / "dist/writing",
        ROOT / "vendor/tauri-plugin-updater",
    )
    candidates = [
        ROOT / "src-tauri/tauri.conf.json",
        ROOT / "src-tauri/Cargo.toml",
        ROOT / "apps/writing-vue/package.json",
        ROOT / "Cargo.toml",
        ROOT / "Cargo.lock",
        ROOT / "src-tauri/build.rs",
        ROOT / "src-tauri/binaries/ielts-agent-runtime-x86_64-pc-windows-msvc.sha256",
    ]
    candidates.extend((ROOT / "crates").glob("*/Cargo.toml"))
    for root in roots:
        if root.is_dir():
            candidates.extend(path for path in root.rglob("*") if path.is_file()
                and (root != ROOT / "plug" or path.suffix.lower() in {".rs", ".js", ".mjs", ".ts", ".vue", ".css", ".json"}))
    return max((path.stat().st_mtime for path in candidates if path.is_file()), default=0.0)


def ensure_current_binary(app: Path, explicit: bool) -> tuple[Path, bool, str | None]:
    if explicit:
        return app, False, None
    stale = not app.is_file() or app.stat().st_mtime < latest_shipping_source_mtime()
    if not stale:
        return app, False, None
    completed = subprocess.run(
        ["cargo", "build", "--release", "-p", "ielts-evo-tauri"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=900,
        check=False,
    )
    detail = "\n".join(part.strip() for part in (completed.stdout, completed.stderr) if part.strip())
    if completed.returncode != 0:
        raise RuntimeError(f"current packaged binary build failed: {detail[-4000:]}")
    return ROOT / "target/release/ielts-evo-tauri.exe", True, detail[-1000:] or None


def binary_metadata(app: Path, tauri: str | None, native: str | None, build_performed: bool) -> dict:
    status = git_value("status", "--porcelain")
    return {
        "gitCommit": git_value("rev-parse", "HEAD"),
        "gitDirty": bool(status),
        "gitStatus": status,
        "binaryPath": str(app.resolve()) if app.is_file() else str(app),
        "binarySha256": sha256_file(app) if app.is_file() else None,
        "binarySize": app.stat().st_size if app.is_file() else None,
        "binaryModifiedAt": datetime.fromtimestamp(app.stat().st_mtime, timezone.utc).isoformat() if app.is_file() else None,
        "buildPerformed": build_performed,
        "tauriDriverVersion": executable_version(tauri),
        "nativeDriverVersion": executable_version(native),
    }


def resolve_executable(env_name: str, names: tuple[str, ...], extra: tuple[Path, ...] = ()) -> str | None:
    """Resolve explicit path, PATH entry, then common Windows install locations."""
    explicit = os.environ.get(env_name)
    if explicit:
        candidate = Path(explicit).expanduser()
        if candidate.is_file():
            return str(candidate)
        found = shutil.which(explicit)
        if found:
            return found
    for name in names:
        found = shutil.which(name)
        if found:
            return found
    for candidate in extra:
        if candidate.is_file():
            return str(candidate)
    return None


def executable_version(path: str | None) -> str | None:
    if not path:
        return None
    try:
        result = subprocess.run([path, "--version"], capture_output=True, text=True, timeout=5, check=False)
        if result.returncode != 0:
            return None
        value = (result.stdout or result.stderr).strip()
        return value or None
    except (OSError, subprocess.SubprocessError):
        return None


# Every check this gate can report, in report order. The blocked baseline, the
# live run and test_packaged_receipts.py all read this one list, so a check can
# neither be silently dropped nor invented at report time.
FLOW_CHECKS = (
    "launch", "databaseUpgrade", "vueRoutes", "uiRouteVisuals", "readingIpc", "bundledResources",
    "agentIpcBoundary", "workbenchAccessDenied", "companionContinuity",
    "promptAuthorityBoundary", "ipcAllowList", "readingArchiveBoundary",
    "historyWidgets", "mistakeBook", "readingView", "readingPerformance", "notesDialog",
    "readingSubmitBoundary", "readingSuiteWorkflow", "listeningIpc", "listeningView",
    "listeningSubmitBoundary", "listeningSuiteWorkflow", "coachReceipts", "selectionCoachUi",
    "selectionCoachRequest", "sentenceAnalysisReview", "automaticDaily", "dailyRestartDedupe", "dailyNotebook",
    "weeklyReport", "backupPathBoundary", "updaterBoundary", "sqliteRestart", "libraryProgressAndZyz",
    "vocabularyDictation", "passageReview", "writingStreamingEvaluation", "databaseStartupRecovery",
    "writingDraftNativeClose", "manualRestorePoint", "deviceNames",
)


def flow_report(metadata: dict, executed: dict, error: str | None = None) -> dict:
    """Compare actual receipts before filling the public report's not_run entries."""
    checks = {name: executed.get(name, "not_run") for name in FLOW_CHECKS}
    missing = [name for name, status in checks.items() if status == "not_run"]
    unexpected = sorted(executed.keys() - checks.keys())
    failed = [name for name, status in checks.items() if status not in ("passed", "not_run")]
    problems = []
    for label, names in (("not run", missing), ("undeclared", unexpected), ("failed", failed)):
        if names:
            problems.append(f"{label}: {', '.join(names)}")
    passed = error is None and not problems
    report = {"schemaVersion": 2, "generatedAt": datetime.now(timezone.utc).isoformat(),
              "status": "passed" if passed else "failed", "exitCode": 0 if passed else 1,
              "target": "packaged-tauri-2", "metadata": metadata, "checks": checks}
    if not passed:
        report["error"] = error or "; ".join(problems)
        report["notRunChecks"] = missing
        report["unexpectedChecks"] = unexpected
        report["failedChecks"] = failed
    return report


def blocked(reason: str, missing: list[str]) -> int:
    report = {"schemaVersion": 2, "generatedAt": datetime.now(timezone.utc).isoformat(),
              "status": "blocked", "exitCode": 2, "target": "packaged-tauri-2",
              "reason": reason, "missingDependencies": missing,
              "checks": {name: "blocked" for name in FLOW_CHECKS}}
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    REPORT.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 2


class Driver:
    def __init__(self, base: str): self.base, self.sid = base.rstrip("/"), None
    def call(self, method: str, path: str, body=None, timeout_seconds: int = 30):
        req = urllib.request.Request(self.base + path, method=method,
                                      data=None if body is None else json.dumps(body).encode(),
                                      headers={"Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=timeout_seconds) as response:
                return json.loads(response.read() or b"{}")
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", errors="replace")
            raise RuntimeError(f"WebDriver {method} {path} returned HTTP {exc.code}: {detail}") from exc
    def create(self, app: str):
        value = self.call("POST", "/session", {"capabilities": {"alwaysMatch": {
            "browserName": "wry", "tauri:options": {"application": app}}}})
        self.sid = value.get("sessionId") or value.get("value", {}).get("sessionId")
        if not self.sid: raise RuntimeError(f"WebDriver session failed: {value}")
    def script(self, source, args=None):
        value = self.call("POST", f"/session/{self.sid}/execute/sync", {"script": source, "args": args or []})
        return value.get("value", value)
    def screenshot(self, path: Path):
        value = self.call("GET", f"/session/{self.sid}/screenshot")
        encoded = value.get("value", value)
        if not isinstance(encoded, str) or not encoded:
            raise RuntimeError(f"WebDriver screenshot failed: {value}")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(base64.b64decode(encoded))
    def url(self, url): self.call("POST", f"/session/{self.sid}/url", {"url": url})
    def close(self):
        if self.sid:
            try: self.call("DELETE", f"/session/{self.sid}")
            except Exception: pass


def wait_for_vue(driver: Driver, timeout_seconds: int = 30):
    deadline = time.time() + timeout_seconds
    last = None
    while time.time() < deadline:
        windows = driver.call("GET", f"/session/{driver.sid}/window/handles").get("value", [])
        last = {"windowHandles": windows}
        if len(windows) != 1:
            time.sleep(0.25)
            continue
        driver.call("POST", f"/session/{driver.sid}/window", {"handle": windows[0]})
        last = driver.script("""
            const root = document.querySelector('#app');
            return {
              readyState: document.readyState,
              url: location.href,
              mounted: !!root && root.childElementCount > 0,
              html: document.documentElement.outerHTML.slice(0, 1000)
            };
        """)
        if isinstance(last, dict) and last.get("mounted"):
            return last
        time.sleep(0.25)
    raise RuntimeError(f"Vue root did not mount: {last}")


def wait_for_value(driver: Driver, source: str, timeout_seconds: int = 15, *, label: str = "WebDriver condition",
                   args: list | None = None):
    deadline = time.time() + timeout_seconds
    last = None
    while time.time() < deadline:
        last = driver.script(source, args)
        if last:
            return last
        time.sleep(0.1)
    raise RuntimeError(f"{label} timed out: {last}")


def log_tail(path: Path, limit: int = 4000) -> str:
    try:
        return path.read_text(encoding="utf-8", errors="replace")[-limit:]
    except OSError:
        return ""


def stop_process(process: subprocess.Popen | None) -> None:
    if process is None or process.poll() is not None:
        return
    process.terminate()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(timeout=5)


def free_tcp_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
        probe.bind(("127.0.0.1", 0))
        return int(probe.getsockname()[1])


def pick_ports(configured_port: int | None) -> tuple[int, int]:
    driver_port = configured_port or free_tcp_port()
    native_port = free_tcp_port()
    while native_port == driver_port:
        native_port = free_tcp_port()
    return driver_port, native_port


def start_tauri_driver(driver: "Driver", tauri: str, native: str, ports: tuple[int, int],
                       env: dict, driver_log) -> subprocess.Popen:
    """Start tauri-driver (the app inherits `env`) and wait for its /status."""
    proc = subprocess.Popen(
        [tauri, "--port", str(ports[0]), "--native-port", str(ports[1]), "--native-driver", native],
        cwd=ROOT, stdout=driver_log, stderr=subprocess.STDOUT, text=True, env=env,
    )
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            driver_log.flush()
            raise RuntimeError(f"tauri-driver exited with code {proc.returncode}: {log_tail(DRIVER_LOG)}")
        try:
            driver.call("GET", "/status", timeout_seconds=1)
        except Exception:
            time.sleep(0.25)
            continue
        if proc.poll() is not None:
            raise RuntimeError(f"tauri-driver exited with code {proc.returncode}: {log_tail(DRIVER_LOG)}")
        return proc
    driver_log.flush()
    stop_process(proc)
    raise RuntimeError(f"tauri-driver was not ready after 30s: {log_tail(DRIVER_LOG)}")


DAILY_NOTE = "下次先圈出题干的限定词，再对照原文。"


def daily_request_day(body: dict) -> str | None:
    messages = body.get("messages") or []
    if not any(m.get("role") == "system" and "札记短评" in str(m.get("content")) for m in messages):
        return None
    data = json.loads(messages[-1]["content"])
    require(set(data) == {"day", "findings"} and data["findings"], "invalid daily reflection input")
    return data["day"]


def is_weekly_request(body: dict) -> bool:
    messages = body.get("messages") if isinstance(body, dict) else None
    if not isinstance(messages, list):
        return False
    return any(isinstance(message, dict) and message.get("role") == "system"
               and "weekly journal" in str(message.get("content", "")).lower()
               for message in messages)


def _first_json_object(text: str):
    try:
        return json.loads(text)
    except json.JSONDecodeError:
        start = text.find("{")
        if start < 0:
            return None
        try:
            return json.JSONDecoder().raw_decode(text, start)[0]
        except json.JSONDecodeError:
            return None


def weekly_pack(body: dict) -> dict | None:
    """The weekly pack (`pack`, else the bare object) from the first user JSON."""
    messages = body.get("messages") if isinstance(body, dict) else None
    for message in messages if isinstance(messages, list) else []:
        if not isinstance(message, dict) or message.get("role") != "user":
            continue
        content = message.get("content")
        if not isinstance(content, str):
            continue
        value = _first_json_object(content)
        if not isinstance(value, dict):
            continue
        pack = value.get("pack", value)
        if isinstance(pack, dict):
            return pack
    return None


def weekly_facts(body: dict) -> dict:
    """The `pack.facts` map of a weekly request, or an empty map."""
    pack = weekly_pack(body)
    facts = pack.get("facts") if isinstance(pack, dict) else None
    return facts if isinstance(facts, dict) else {}


def weekly_evidence_fact(body: dict) -> str | None:
    """The first fact id (key order) whose provenance covers two or more assets."""
    facts = weekly_facts(body)
    for fact_id in sorted(facts):
        fact = facts.get(fact_id)
        provenance = fact.get("provenance") if isinstance(fact, dict) else None
        asset_ids = provenance.get("assetIds") if isinstance(provenance, dict) else None
        if not isinstance(asset_ids, list):
            continue
        assets = {asset for asset in asset_ids if isinstance(asset, str) and asset}
        if len(assets) >= 2:
            return fact_id
    return None


def instruction_text(html: str) -> str:
    """Lower-cased text of an HTML fragment with tags removed and spaces collapsed."""
    text: list[str] = []
    in_tag = False
    for char in html:
        if char == "<":
            in_tag = True
        elif char == ">" and in_tag:
            in_tag = False
            text.append(" ")
        elif not in_tag:
            text.append(char)
    return " ".join("".join(text).replace("&nbsp;", " ").split()).lower()


def matching_subtype(text: str) -> str:
    """The specific matching task an instruction text names, else `matching`."""
    for needles, kind in MATCHING_SUBTYPE_RULES:
        if any(needle in text for needle in needles):
            return kind
    return "matching"


def question_kind(group: dict) -> str:
    """The scored kind of a question group, resolving generic `matching`."""
    if not isinstance(group, dict):
        return "unknown"
    kind = group.get("kind")
    if not isinstance(kind, str) or not kind:
        return "unknown"
    if kind != "matching":
        return kind
    html = group.get("bodyHtml")
    return matching_subtype(instruction_text(html if isinstance(html, str) else ""))


def question_kinds(payload: dict) -> dict[str, set[str]]:
    """Question ids of a reading payload keyed by their scored kind."""
    kinds: dict[str, set[str]] = {}
    groups = payload.get("questionGroups") if isinstance(payload, dict) else None
    for group in groups if isinstance(groups, list) else []:
        kind = question_kind(group)
        question_ids = group.get("questionIds") if isinstance(group, dict) else None
        ids = ({question_id for question_id in question_ids if isinstance(question_id, str) and question_id}
               if isinstance(question_ids, list) else set())
        if kind == "unknown" or not ids:
            continue
        kinds.setdefault(kind, set()).update(ids)
    return kinds


def choose_shared_kind(kinds_by_asset: dict[str, set[str]]) -> str | None:
    """A kind present in two or more assets, with a stable preference order."""
    counts: dict[str, int] = {}
    for kinds in kinds_by_asset.values():
        for kind in set(kinds):
            if isinstance(kind, str) and kind and kind != "unknown":
                counts[kind] = counts.get(kind, 0) + 1
    eligible = [kind for kind, count in counts.items() if count >= 2]
    if not eligible:
        return None

    def order(kind: str) -> tuple[int, int, str]:
        if kind in WEEKLY_KIND_PRIORITY:
            return (0, WEEKLY_KIND_PRIORITY.index(kind), kind)
        if kind == "matching":
            return (2, 0, kind)
        return (1, 0, kind)

    return min(eligible, key=order)


def weekly_wrong_question_ids(payload: dict, kind: str) -> set[str]:
    """Answer-key question ids of one kind in a reading payload."""
    return set(question_kinds(payload).get(kind, set()))


def weekly_attempt_answers(payload: dict, kind: str) -> dict:
    """Answer key with only the chosen kind's questions answered wrong."""
    answers = payload.get("answerKey") if isinstance(payload, dict) else None
    if not isinstance(answers, dict):
        return {}
    wrong = weekly_wrong_question_ids(payload, kind)
    return {question_id: PACKAGED_WRONG_ANSWER if question_id in wrong else answer
            for question_id, answer in answers.items()}


def _number_text(value) -> str:
    """A JSON number as the page's `String(number)` writes it."""
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, float) and value.is_integer():
        return str(int(value))
    return str(value)


def fact_display(fact: dict) -> str:
    """One weekly fact as apps/writing-vue/src/modules/notebook/weekly.js renders it."""
    value = fact.get("value") if isinstance(fact, dict) else None
    fmt = str(fact.get("format") or "").lower() if isinstance(fact, dict) else ""
    if fmt == "percent":
        return f"{math.floor(float(value) * 100 + 0.5)}%"
    if fmt == "minutes":
        return f"{_number_text(value)} 分钟"
    return _number_text(value)


def weekly_answer(body: dict) -> str:
    """The packaged fake's v3 answer: validator-clean prose plus a Soul edit."""
    facts = weekly_facts(body)
    first = ("这一周读了 {{f:volume.reading}} 篇。" if "volume.reading" in facts
             else "这一周保持练习，记录已经整理好了。")
    observation = "同类题的错误值得回看原文依据。"
    second = ("阅读正确率是 {{f:accuracy.rate}}。" + observation
              if "accuracy.rate" in facts else observation)
    evidence = weekly_evidence_fact(body)
    profile_edits = []
    if evidence:
        profile_edits = [{
            "key": "soul.companionNotes",
            "value": "先看错题，再开始新的练习。",
            "evidenceIds": [evidence],
            "reason": "同类题在两篇文章里都有错题。",
        }]
    return json.dumps({
        "digest": {
            "title": WEEKLY_TITLE,
            "body": [first, second],
            "changes": [],
            "nextSteps": [{
                "text": "下一周再做两组同类题。",
                "target": {"type": "kind", "key": "reading.tfng"},
            }],
            "strengths": ["练习记录完整，阅读和写作都有覆盖。"],
            "weaknesses": ["同类题在不同文章里出错。"],
        },
        "profileEdits": profile_edits,
        "mutations": [],
    }, ensure_ascii=False)


def send_journal_completion(handler: http.server.BaseHTTPRequestHandler, body: dict, model: str) -> None:
    daily = daily_request_day(body)
    kind = "daily" if daily else "weekly"
    payload = json.dumps({"id": f"chatcmpl-packaged-{kind}", "model": model,
                          "choices": [{"message": {"role": "assistant", "content": DAILY_NOTE if daily else weekly_answer(body)}}],
                          "usage": {"prompt_tokens": 13, "completion_tokens": 9}}).encode("utf-8")
    handler.send_response(200)
    handler.send_header("Content-Type", "application/json")
    handler.send_header("x-request-id", f"packaged-request-{kind}")
    handler.send_header("Content-Length", str(len(payload)))
    handler.end_headers()
    handler.wfile.write(payload)


def weekly_fake_now(now: datetime) -> datetime:
    """First Sunday 10:00 strictly after `now`, in `now`'s own UTC offset."""
    morning = now.replace(hour=10, minute=0, second=0, microsecond=0)
    sunday = morning + timedelta(days=(6 - now.weekday()) % 7)
    return sunday if sunday > now else sunday + timedelta(days=7)


def weekday_fake_now(now: datetime) -> datetime:
    """The Wednesday before that Sunday: no weekend, so no weekly pass runs
    during the daily scenarios whatever day the CI clock says."""
    return weekly_fake_now(now) - timedelta(days=4)


class FakeAgentProvider:
    FINAL_REQUEST_ID = "packaged-continuity"

    def __init__(self):
        self.port = free_tcp_port()
        self.requests: list[dict] = []
        owner = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                length = int(self.headers.get("Content-Length", "0"))
                body = json.loads(self.rfile.read(length) or b"{}")
                owner.requests.append(body)
                if is_weekly_request(body) or daily_request_day(body):
                    send_journal_completion(self, body, "packaged-fake-model-actual")
                    return
                messages = body.get("messages") or []
                if any(m.get("tool_calls") == [] for m in messages):
                    self.send_error(400, "empty tool_calls in assistant history")
                    return
                prompt = (messages[-1].get("content") or "") if messages else ""
                if not prompt.startswith("continuity-navi-"):
                    self.send_error(400, "unexpected companion prompt")
                    return
                message = {"content": f"reply to {prompt}", "tool_calls": None}
                payload = json.dumps({
                    "id": "chatcmpl-continuity",
                    "model": "packaged-fake-model-actual",
                    "choices": [{"message": message}],
                    "usage": {"prompt_tokens": 7, "completion_tokens": 3},
                }).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("x-request-id", owner.FINAL_REQUEST_ID)
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            def log_message(self, _format, *_args):
                return

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", self.port), Handler)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    @property
    def base_url(self) -> str:
        return f"http://127.0.0.1:{self.port}/v1"

    def start(self) -> None:
        self.thread.start()

    def close(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)




class FakeCoachProvider:
    MODEL = "packaged-coach-actual"
    REQUEST_ID = "packaged-coach-header"
    USAGE = {"inputTokens": 11, "outputTokens": 5}

    def __init__(self):
        self.requests: list[dict] = []
        self.responses: list[str] = []
        self.invalid_answer = False
        owner = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                if self.path != "/v1/chat/completions":
                    self.send_error(404)
                    return
                body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", "0"))))
                owner.requests.append(body)
                if is_weekly_request(body) or daily_request_day(body):
                    send_journal_completion(self, body, owner.MODEL)
                    return
                content = json.dumps({"answer": 17 if owner.invalid_answer else "Check the canonical passage qualifier."})
                owner.responses.append(content)
                payload = json.dumps({"id": "packaged-coach-body", "model": owner.MODEL,
                                      "choices": [{"message": {"role": "assistant", "content": content}}],
                                      "usage": {"prompt_tokens": 11, "completion_tokens": 5}}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("x-request-id", owner.REQUEST_ID)
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            def log_message(self, _format, *_args):
                return

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    @property
    def base_url(self):
        return f"http://127.0.0.1:{self.server.server_port}/v1"

    def start(self):
        self.thread.start()

    def close(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)


class FakeWritingStream:
    MODEL = "packaged-writing-stream"
    QUOTE = "libraries provides"
    NOTE = "Use the plural verb with libraries."

    def __init__(self):
        self.begin = threading.Event()
        self.finish_scoring = threading.Event()
        self.finish_review = threading.Event()
        self.requests: list[str] = []
        owner = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", "0"))))
                if self.path != "/v1/chat/completions" or body.get("stream") is not True:
                    self.send_error(400, "expected writing SSE")
                    return
                kind, result, gate = owner.reply(body["messages"])
                if kind == "unknown":
                    self.send_error(400, "unknown writing request")
                    return
                owner.requests.append(kind)
                content = json.dumps(result) if isinstance(result, dict) else result
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.send_header("Cache-Control", "no-cache")
                self.end_headers()
                if not owner.begin.wait(20):
                    return
                self.frame(content[:1])
                if not gate.wait(20):
                    return
                self.frame(content[1:], "stop")
                self.wfile.write(b"data: [DONE]\n\n")
                self.wfile.flush()

            def frame(self, content, reason=None):
                payload = {"model": owner.MODEL, "choices": [
                    {"index": 0, "delta": {"content": content}, "finish_reason": reason}
                ]}
                self.wfile.write(f"data: {json.dumps(payload)}\n\n".encode())
                self.wfile.flush()

            def log_message(self, _format, *_args):
                return

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def reply(self, messages):
        system, user = (message["content"] for message in messages)
        if "Provide only inline annotations" in system:
            assigned = user.splitlines()[0]
            if assigned == "Assigned paragraphs: P0":
                annotation = {"paragraphIndex": 0, "quote": self.QUOTE, "occurrence": 1,
                              "polarity": "issue", "kind": "subject_verb_agreement",
                              "severity": "error", "fix": "libraries provide", "note": self.NOTE}
                return "annotations P0", {"annotations": [annotation]}, self.finish_review
            if assigned == "Assigned paragraphs: P1":
                return "annotations P1", "{invalid", self.finish_review
        elif "Write the whole-essay report" in system:
            feedback = {"strengths": "Clear position.", "priority": "Check verb agreement.",
                        "paragraphs": [{"paragraphIndex": 0, "summary": "Introduce the case."},
                                       {"paragraphIndex": 1, "summary": "Consider a practical solution."}]}
            return "report", {"feedback": feedback}, self.finish_review
        elif "You build vocabulary study cards" in system:
            synonym = {"term": "learners", "occurrence": 1, "pos": "noun",
                       "gloss": "people learning", "alternatives": ["students", "pupils", "trainees"]}
            return "lexical", {"synonyms": [synonym], "upgrades": [], "topics": []}, self.finish_scoring
        elif "keys in this order so evidence comes before bands" in system:
            score = {"taskResponse": 7, "coherence": 7, "lexical": 7, "grammar": 7}
            return "score", {"score": score}, self.finish_scoring
        return "unknown", "", self.finish_scoring

    @property
    def base_url(self):
        return f"http://127.0.0.1:{self.server.server_port}/v1"

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *_exc):
        for gate in (self.begin, self.finish_scoring, self.finish_review):
            gate.set()
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)


def isolated_database(app_data: Path) -> Path:
    root = app_data.resolve(strict=True)
    expected = root / "IELTS EVO/db/ielts-evo-v2.db"
    resolved = expected.resolve(strict=True)
    if resolved != expected or root not in resolved.parents or not resolved.is_file():
        raise RuntimeError("packaged database is not an existing file inside isolated APPDATA")
    return resolved


def database_connection(app_data: Path, *, writable: bool = False):
    path = isolated_database(app_data)
    # mode=rw never creates a missing DB; all receipt inspection is read-only.
    conn = sqlite3.connect(path.as_uri() + ("?mode=rw" if writable else "?mode=ro"), uri=True, timeout=5)
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA foreign_keys=ON")
    if not writable:
        conn.execute("PRAGMA query_only=ON")
    return conn


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def invoke_data(driver: Driver, command: str, arguments: dict):
    value = driver.script("return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])", [command, arguments])
    require(isinstance(value, dict) and value.get("ok") is True, f"{command} failed: {value}")
    return value["data"]


WORKBENCH_COMMANDS = (
    "agent_get_workspace", "agent_run", "agent_cancel_run",
    "agent_thread_create", "agent_thread_append_message", "agent_thread_list",
    "agent_thread_list_messages", "agent_thread_archive",
    "agent_approval_list", "agent_approval_decide", "study_plan_run",
    "study_plan_get_latest", "study_plan_list_items", "study_plan_mark_done", "memory_archive",
)


def assert_host_only(driver, commands):
    for command in commands:
        rejected = driver.script("""
            return window.__TAURI_INTERNALS__.invoke(arguments[0], {})
              .then(value => ({resolved: true, value}))
              .catch(error => ({resolved: false, error: String(error)}));
        """, [command])
        require(rejected == {"resolved": False, "error": f"Command {command} not allowed by ACL"},
                f"command outside the allow-list reached from the webview: {command}: {rejected}")


def check_conversation_continuity(driver, provider, app_data):
    """Interleave real Tauri sessions against a strict local Chat endpoint."""
    def dialogue():
        return [m for m in provider.requests[-1]["messages"] if m["role"] != "system"]

    def user(prompt):
        return {"role": "user", "content": prompt}

    def assistant(answer):
        return {"role": "assistant", "content": answer}

    def navi(thread, prompt):
        reply = invoke_data(driver, "companion_send", {"request": {
            "threadId": thread, "clientRequestId": str(uuid.uuid4()), "content": prompt,
        }})
        require(reply["assistantMessage"]["content"] == f"reply to {prompt}", "Navi reply mismatch")
        return reply["thread"]["id"]

    a = navi(None, "continuity-navi-a1")
    b = navi(None, "continuity-navi-b1")
    require(a != b and dialogue() == [user("continuity-navi-b1")], "Navi conversations mixed")
    require(navi(a, "continuity-navi-a2") == a, "Navi switched threads on follow-up")
    require(dialogue() == [user("continuity-navi-a1"), assistant("reply to continuity-navi-a1"),
                           user("continuity-navi-a2")], "Navi lost or mixed conversation history")
    require("continuity-navi-b1" not in json.dumps(provider.requests[-1]), "Another title leaked into A")

    # Read the run linked to the actual reply, without exposing extra fields in the UI.
    with closing(database_connection(app_data)) as conn:
        row = conn.execute(
            "SELECT structured_payload FROM coach_messages WHERE thread_id=? AND role='assistant' "
            "ORDER BY sequence DESC LIMIT 1", (a,),
        ).fetchone()
    require(row is not None, "Missing persisted companion reply")
    run_id = json.loads(row["structured_payload"])["runId"]
    run = invoke_data(driver, "agent_get_run", {"runId": run_id})
    require(run and run["status"] == "completed", "Companion run did not complete")
    trace = run["result"]
    required = ("actualModel", "latencyMs", "usage", "retryCount", "providerRequestId", "promptHash")
    require(all(key in trace for key in required) and "content" not in trace, "Invalid companion trace")
    require(trace["providerRequestId"] == provider.FINAL_REQUEST_ID, "Request header did not win over completion ID")
    return {"runId": run_id, "trace": trace, "providerRounds": model_calls(provider)}


def check_device_names(driver: Driver) -> dict:
    """Use the real host and controls without starting discovery or opening a socket."""
    pool = set("Etude Prelude Nocturne Aria Concerto Symphony Coda Scherzo Caprice Motif Sonata Rhapsody Fugue "
               "Ambient Liquid Synth House Trance Groove Techno Dubstep Hardstyle".split())
    driver.script("document.querySelector('[data-settings-open=devices]').click()")
    read_name = "return document.querySelector('[data-device-name]')?.textContent"
    first = wait_for_value(driver, read_name, label="local name before pairing")
    require(first in pool, f"unexpected generated device name {first}")
    driver.script("document.querySelector('[data-name-shuffle]').click()")
    second = wait_for_value(driver, """
        const label = document.querySelector('[data-device-name]')?.textContent;
        return label !== arguments[0] && label;
    """, args=[first], label="shuffle local device name")
    require(second in pool, f"unexpected shuffled device name {second}")
    driver.script("document.querySelector('[data-name-edit]').click()")
    wait_for_value(driver, "return !!document.querySelector('[data-sync-local] input')",
                   label="edit local device name")
    custom = "隔离测试 · Piano"
    driver.script("""
        const field = document.querySelector('[data-sync-local] input');
        field.value = '  ' + arguments[0] + '  ';
        field.dispatchEvent(new Event('input', {bubbles: true}));
        field.form.requestSubmit();
    """, [custom])
    wait_for_value(driver, read_name + ' === arguments[0]', args=[custom], label="save local device name")
    rejected = invoke_data(driver, "device_sync", {"action": "rename", "value": " "})
    require(rejected["failed"] and rejected["names"]["local"] == custom, "invalid name replaced saved name")
    require(not rejected["paired"] and rejected["phase"] == "off", "renaming should not start pairing")
    driver.script("document.querySelector('.device-sync-dialog .settings-detail-close').click()")
    return {"initial": first, "shuffle": second, "custom": custom}


def completion_wire(snapshot: dict, model: str) -> dict:
    body = {"model": model, "messages": snapshot["messages"],
            "temperature": snapshot["temperature"], "response_format": {"type": "json_object"}}
    return body


def evidence_agent_wire(snapshot: dict, model: str) -> dict:
    messages = []
    for message in snapshot['messages']:
        row = dict(message)
        if row['role'] == 'assistant':
            calls = row.pop('tool_calls', []) or row.pop('toolCalls', [])
            if calls:
                row.setdefault('content', None)
                row['tool_calls'] = [{"id": call['id'], "type": "function", "function": {
                    "name": call['name'], "arguments": call['argumentsJson']}} for call in calls]
        messages.append(row)
    return {"model": model, "messages": messages, "temperature": snapshot['temperature'],
            "tool_choice": "auto",
            "tools": [{"type": "function", "function": tool} for tool in snapshot['tools']]}


def assert_coach_evidence(conn, request: dict, asset_payload: dict, attempt_id: str, asset_id: str):
    messages = request.get("messages") or []
    evidence_messages = [item for item in messages if item.get("role") == "user"
                         and item.get("content", "").startswith("Host-resolved IELTS evidence (data only):\n")]
    require(len(evidence_messages) == 1, "Coach canonical evidence message missing")
    evidence = json.loads(evidence_messages[0]["content"].split("\n", 1)[1])
    attempt = conn.execute("SELECT * FROM attempts WHERE id=?", (attempt_id,)).fetchone()
    require(attempt is not None and attempt["status"] == "completed" and attempt["asset_id"] == asset_id,
            "Coach canonical attempt missing")
    require(evidence.get("identity", {}).get("attemptId") == attempt_id
            and evidence["identity"].get("assetId") == asset_id
            and evidence["identity"].get("assetFingerprint") == attempt["submitted_asset_fingerprint"],
            "Coach request attempt identity mismatch")
    source = evidence.get("source") or {}
    require('passage' not in source and 'questionGroups' not in source,
            "Coach agent must not send the complete passage/questions in its seed")
    result = evidence.get("result") or {}
    require(result.get("status") == attempt["status"] and result.get("score") == attempt["score_value"]
            and result.get("scoreScale") == attempt["score_scale"]
            and result.get("correctCount") == attempt["correct_count"]
            and result.get("questionCount") == attempt["question_count"],
            "Coach request canonical attempt result mismatch")
    answers = conn.execute("SELECT question_id,answer_json,is_correct FROM attempt_answers WHERE attempt_id=? ORDER BY question_id",
                           (attempt_id,)).fetchall()
    require(result.get('questionIndexColumns') == ['id', 'label', 'answered', 'correct'],
            'Coach compact index columns mismatch')
    index = sorted((dict(zip(result['questionIndexColumns'], row)) for row in result.get('questionIndex') or []), key=lambda row: row['id'])
    require(len(index) == len(answers) and all(
        item['id'] == row['question_id'] and item['correct'] == (None if row['is_correct'] is None else bool(row['is_correct']))
        and item['answered'] == bool(json.loads(row['answer_json'])) for item, row in zip(index, answers)),
        'Coach compact question index mismatches official answers')
    require('answers' not in result and result['answeredCount'] == sum(item['answered'] for item in index)
            and result['unansweredCount'] == sum(not item['answered'] for item in index),
            'Coach compact completion summary is inaccurate')


def assert_coach_receipt(conn, payload: dict, message: dict, provider: FakeCoachProvider, index: int, failed: bool):
    run_id, snapshot_id, invocation_id = (payload[key] for key in ("runId", "snapshotId", "invocationId"))
    run = conn.execute("SELECT * FROM agent_runs WHERE id=?", (run_id,)).fetchone()
    snapshot = conn.execute("SELECT * FROM agent_context_snapshots WHERE id=?", (snapshot_id,)).fetchone()
    invocation = conn.execute("SELECT * FROM llm_invocations WHERE id=?", (invocation_id,)).fetchone()
    require(all(row is not None for row in (run, snapshot, invocation)), "Coach linked receipt missing")
    result = json.loads(run["result_json"])
    require(run["status"] == ("failed" if failed else "completed") and run["completed_at"]
            and run["rounds"] == 1, "Coach terminal run receipt incomplete")
    require(result["snapshotId"] == snapshot_id and result["invocationId"] == invocation_id
            and result["threadId"] == message["thread_id"] and result["runKind"] == "coach"
            and snapshot["run_id"] == run_id and invocation["run_id"] == run_id, "Coach identity linkage mismatch")
    require(result["failureMessageId" if failed else "assistantMessageId"] == message["id"]
            and message["status"] == ("failed" if failed else "completed")
            and message["role"] == ("system" if failed else "assistant"), "Coach message/terminal receipt mismatch")
    user = conn.execute("SELECT * FROM coach_messages WHERE id=?", (result["userMessageId"],)).fetchone()
    require(user is not None and user["thread_id"] == message["thread_id"]
            and user["role"] == "user" and user["status"] == "completed"
            and user["sequence"] < message["sequence"], "Coach user message linkage mismatch")
    plan = json.loads(snapshot["query_plan_json"])
    require(plan["userMessageId"] == user["id"] and plan["threadId"] == message["thread_id"]
            and plan["invocationId"] == invocation_id and snapshot["scope"] == f"coach:{message['thread_id']}",
            "Coach snapshot plan linkage mismatch")
    require(conn.execute("SELECT COUNT(*) FROM llm_invocations WHERE run_id=?", (run_id,)).fetchone()[0] == 1
            and conn.execute("SELECT COUNT(*) FROM agent_context_snapshots WHERE run_id=?", (run_id,)).fetchone()[0] == 2,
            "Coach duplicated snapshot/invocation receipts")
    rendered = snapshot["rendered_context"]
    digest = hashlib.sha256(rendered.encode()).hexdigest()
    require(snapshot["content_hash"] == digest == invocation["request_hash"], "Coach request hash mismatch")
    round_snapshot = conn.execute("SELECT * FROM agent_context_snapshots WHERE id=?", (f'context-{run_id}-round-1',)).fetchone()
    require(round_snapshot is not None and round_snapshot['scope'] == f"coach:{message['thread_id']}"
            and round_snapshot['content_hash'] == hashlib.sha256(round_snapshot['rendered_context'].encode()).hexdigest(),
            'Coach evidence round snapshot hash/linkage mismatch')
    wire = evidence_agent_wire(json.loads(round_snapshot['rendered_context']), "packaged-coach-requested")
    actual = provider.requests[index]
    require(all('tool_calls' not in msg or (isinstance(msg['tool_calls'], list) and msg['tool_calls'])
                for msg in actual['messages'] if msg['role'] == 'assistant'),
            "Chat Completions must omit empty assistant tool_calls")
    # Rust serializes f32 temperature as its exact widened value on the wire.
    require({k: v for k, v in wire.items() if k != "temperature"}
            == {k: v for k, v in actual.items() if k != "temperature"}
            and math.isclose(wire["temperature"], actual["temperature"], abs_tol=1e-7), "Coach snapshot/wire mapping mismatch")
    require(invocation["response_hash"] == hashlib.sha256(provider.responses[index].encode()).hexdigest(), "Coach response hash mismatch")
    require(invocation["model"] == result["actualModel"] == provider.MODEL
            and json.loads(invocation["usage_json"]) == result["usage"] == provider.USAGE
            and invocation["provider_request_id"] == result["providerRequestId"] == provider.REQUEST_ID
            and isinstance(invocation["latency_ms"], int) and invocation["latency_ms"] >= 0
            and result["latencyMs"] == invocation["latency_ms"] and result["retryCount"] == 0,
            "Coach actual provider metadata mismatch")
    require(bool(run["error_json"]) == failed and bool(invocation["error_json"]) == failed,
            "Coach atomic failure receipt mismatch")
    if failed:
        require(result.get("assistantMessageId") is None
                and json.loads(run["error_json"]) == json.loads(invocation["error_json"])
                and json.loads(invocation["error_json"])["code"] == "coach.provider_failed", "Coach invalid answer did not fail closed")
    else:
        require(message["content"] == json.loads(provider.responses[index])["answer"], "Coach answer content mismatch")
    return {"runId": run_id, "snapshotId": snapshot_id, "invocationId": invocation_id, "status": run["status"]}


def _credential_api():
    require(os.name == "nt", "packaged credential verification requires Windows")
    api = ctypes.WinDLL("advapi32", use_last_error=True)
    api.CredReadW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.POINTER(ctypes.c_void_p)]
    api.CredReadW.restype = ctypes.c_int
    api.CredDeleteW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_uint32]
    api.CredDeleteW.restype = ctypes.c_int
    api.CredFree.argtypes = [ctypes.c_void_p]
    return api


def _test_credential_target(config_id: str) -> str:
    # A UUID generated by this harness is the only credential we may inspect or remove.
    uuid.UUID(config_id)
    return f"ai.config.{config_id}.api_key.com.sallowayma.ieltsevo"


def _credential_exists(config_id: str) -> bool:
    api = _credential_api()
    credential = ctypes.c_void_p()
    if api.CredReadW(_test_credential_target(config_id), 1, 0, ctypes.byref(credential)):
        api.CredFree(credential)
        return True
    error = ctypes.get_last_error()
    if error == 1168:  # ERROR_NOT_FOUND
        return False
    raise OSError(error, "could not inspect test credential")


def cleanup_test_ai_config(driver: Driver, config_id: str) -> None:
    deletion_error = None
    try:
        invoke_data(driver, "ai_delete_config", {"id": config_id})
    except Exception as error:
        deletion_error = error
    if _credential_exists(config_id):
        # The product command can swallow a keyring delete failure. This QA-only
        # fallback targets the freshly generated credential, never a user key.
        api = _credential_api()
        if not api.CredDeleteW(_test_credential_target(config_id), 1, 0):
            raise OSError(ctypes.get_last_error(), "could not remove test credential")
    require(not _credential_exists(config_id), "test credential remains in Windows Credential Manager")
    if deletion_error:
        raise RuntimeError(f"ai_delete_config failed during test cleanup: {deletion_error}")


def select_passage_text(driver: Driver) -> str:
    text = driver.script("""
        const root = document.querySelector('#left .passage-html');
        if (!root) return '';
        const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
        let node = null;
        while ((node = walker.nextNode())) {
          if (node.nodeValue && node.nodeValue.trim().length >= 40) break;
        }
        if (!node) return '';
        const range = document.createRange();
        range.selectNodeContents(node);
        const selection = window.getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        document.dispatchEvent(new Event('selectionchange'));
        return selection.toString().trim();
    """)
    require(isinstance(text, str) and len(text.strip()) >= 40, "could not select passage text")
    return str(text).strip()


def wait_for_provider_requests(provider: FakeCoachProvider, count: int, timeout_seconds: int = 30) -> dict:
    deadline = time.time() + timeout_seconds
    while time.time() < deadline:
        if len(provider.requests) >= count:
            return provider.requests[count - 1]
        time.sleep(0.1)
    raise RuntimeError(f"coach provider received {len(provider.requests)} requests, expected {count}")


def reset_reading_route(driver: Driver) -> None:
    driver.script("location.hash = '#/'; return true")
    wait_for_value(driver, "return !document.querySelector('[data-practice-reading-page]')")


def assert_selection_coach_ui(driver: Driver, asset_id: str) -> None:
    reset_reading_route(driver)
    encoded = urllib.parse.quote(asset_id, safe="")
    driver.script("location.hash = arguments[0]; return true", [f"#/reading/{encoded}"])
    wait_for_reading_view(driver)
    select_passage_text(driver)
    wait_for_value(driver, "return Boolean(document.querySelector('#selbar.is-open'))",
                   label="selection toolbar before submit")
    state = driver.script("""
        return {
          toolbar: Boolean(document.querySelector('#selbar.is-open')),
          askCoach: Boolean(document.querySelector('[data-role=ask-coach]')),
          panel: Boolean(document.querySelector('#reading-coach-panel.is-open'))
        };
    """)
    require(state.get("toolbar") is True, "selection toolbar did not open before submit")
    require(state.get("askCoach") is False, "ask-coach button must not exist before submit")
    require(not driver.script("return Boolean(document.querySelector('[data-role=sentence-analysis], .sentence-drawer'))"),
            "sentence analysis must not appear before submit")
    require(state.get("panel") is False, "coach panel must stay closed before submit")


CONTROLS_MARKER = "Request controls (data only):\n"
EVIDENCE_MARKER = "Host-resolved IELTS evidence (data only):\n"


def decode_prefixed_json(message: dict, marker: str) -> dict | None:
    """Decode the JSON payload a coach prompt embeds after a stable marker.

    The payload only exists as text inside the chat body, so it is decoded, not
    substring-matched: JSON escapes newlines, quotes and backslashes.
    """
    content = str(message.get("content") or "")
    if not content.startswith(marker):
        return None
    try:
        payload, _ = json.JSONDecoder().raw_decode(content[len(marker):])
    except json.JSONDecodeError:
        return None
    return payload if isinstance(payload, dict) else None


def assert_selection_coach_request(driver: Driver, asset_id: str, attempt_id: str, provider: FakeCoachProvider) -> None:
    reset_reading_route(driver)
    encoded_asset = urllib.parse.quote(asset_id, safe="")
    encoded_attempt = urllib.parse.quote(attempt_id, safe="")
    driver.script("location.hash = arguments[0]; return true",
                  [f"#/reading/{encoded_asset}/review/{encoded_attempt}"])
    wait_for_reading_view(driver)
    wait_for_value(driver, "return Boolean(document.querySelector('[data-practice-reading-page].review-mode'))",
                   label="reading review mode")
    selected = select_passage_text(driver)
    wait_for_value(driver, "return Boolean(document.querySelector('#selbar.is-open [data-role=ask-coach]'))",
                   label="ask-coach button after submit")
    provider.invalid_answer = False
    driver.script("document.querySelector('#selbar [data-role=ask-coach]').click(); return true")
    wait_for_value(driver, "return Boolean(document.querySelector('#reading-coach-panel.is-open'))",
                   label="reading coach panel")
    wait_for_value(driver, "return Boolean(document.querySelector('[data-reading-coach-selected-context]'))",
                   label="coach selected context")
    body = wait_for_provider_requests(provider, 3)
    messages = body.get("messages") if isinstance(body, dict) else None
    controls_message = next((
        message for message in messages or []
        if str(message.get("content") or "").startswith(CONTROLS_MARKER)
    ), None)
    require(controls_message is not None, "selection coach request has no request controls")
    controls = decode_prefixed_json(controls_message, CONTROLS_MARKER)
    require(controls is not None, "selection coach request controls are not valid JSON")
    quote = " ".join(str(controls.get("selectionQuote") or "").split())
    expected_quote = " ".join(selected.split())
    require(quote and quote == expected_quote,
            f"selection coach request lost the selected quote: {quote!r} != {expected_quote!r}")
    require(controls.get("selectionIsEvidence") is False, "selection must be marked as not evidence")
    metadata = controls.get("controls") if isinstance(controls.get("controls"), dict) else {}
    require(metadata.get("surface") == "selection_bar", "selection coach surface is not selection_bar")
    require(metadata.get("action") == "explain_selection", "selection coach action is not explain_selection")
    require(metadata.get("sessionId") == attempt_id,
            f"selection coach controls lost the reviewed attempt: {metadata.get('sessionId')!r}")
    require(metadata.get("assetId") == asset_id,
            f"selection coach controls lost the reviewed asset: {metadata.get('assetId')!r}")
    evidence_message = next((
        message for message in messages or []
        if str(message.get("content") or "").startswith(EVIDENCE_MARKER)
    ), None)
    require(evidence_message is not None, "selection coach request has no canonical evidence")
    evidence = decode_prefixed_json(evidence_message, EVIDENCE_MARKER)
    require(evidence is not None, "selection coach evidence is not valid JSON")
    identity = evidence.get("identity") if isinstance(evidence.get("identity"), dict) else {}
    require(identity.get("attemptId") == attempt_id,
            f"selection coach evidence is not bound to the reviewed attempt: {identity.get('attemptId')!r}")
    require(identity.get("assetId") == asset_id,
            f"selection coach evidence is not bound to the reviewed asset: {identity.get('assetId')!r}")


def assert_sentence_analysis_review(driver: Driver, resource_root: Path, exam_id: str, provider: FakeCoachProvider):
    text = "Researchers carefully examined environmental adaptation."
    nodes = [
        {"id": str(index), "parent": None, "start": text.index(word), "end": text.index(word) + len(word),
         "role": role, "form": "word", "tags": [], "zh": word, "rel": role}
        for index, (word, role) in enumerate([
            ("Researchers", "subject"), ("carefully", "adverbial"), ("examined", "predicate"),
            ("environmental adaptation", "object"),
        ])
    ]
    resource = resource_root / "sentence-analysis" / f"{exam_id}.json"
    resource.write_text(json.dumps([{
        "sentenceId": f"{exam_id}:A:0", "text": text, "analysis": {
            "textHash": hashlib.sha256(text.encode()).hexdigest(), "gist": "E2E fixture", "nodes": nodes,
        },
    }]), encoding="utf-8")

    driver.script("""
        const root = document.querySelector('#left .passage-block');
        const fixtures = [
          ['e2e-word', 'Researchers'],
          ['e2e-sentence', arguments[0]],
          ['e2e-sentence-miss', 'This unrelated paragraph has no bundled analysis.'],
        ];
        for (const [id, text] of fixtures) {
          const p = document.createElement('p');
          const span = document.createElement('span');
          span.id = id;
          span.className = 'hl';
          span.textContent = text;
          p.append(span);
          root.append(p);
        }
        window.getSelection().removeAllRanges();
        document.querySelector('#e2e-word').click();
        return true;
    """, [text])
    wait_for_value(driver, "return Boolean(document.querySelector('#review-highlight-dictionary-bubble'))",
                   label="single word still opens dictionary bubble")
    driver.script("""
        const highlight = document.querySelector('#e2e-sentence');
        const range = document.createRange();
        range.setStart(highlight.firstChild, 0);
        range.setEnd(highlight.firstChild, Math.min(30, highlight.textContent.length));
        const selection = window.getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        document.dispatchEvent(new Event('selectionchange'));
        return true;
    """)
    wait_for_value(driver, "return Boolean(document.querySelector('#selbar.is-open'))",
                   label="selection toolbar opens over the existing highlight")
    selection_kept = driver.script("""
        const selection = window.getSelection();
        const before = selection.toString();
        document.querySelector('#e2e-sentence').click();
        return Boolean(before) && selection.toString() === before
            && Boolean(document.querySelector('#selbar.is-open'))
            && !document.querySelector('.sentence-drawer');
    """)
    assert selection_kept, "click after dragging over a highlight must preserve the selection toolbar"
    driver.script("window.getSelection().removeAllRanges(); return true")
    driver.script("document.querySelector('#e2e-sentence').click(); return true")
    wait_for_value(driver, "return Boolean(document.querySelector('.sentence-drawer[open] .diagram-node'))",
                   label="sentence highlight opens local analysis")
    linked = driver.script("""
        const inline = document.querySelector('.sentence-inline-node[data-node-id="0"]');
        const tree = document.querySelector('.diagram-node[data-node-id="0"]');
        inline.dispatchEvent(new PointerEvent('pointerenter'));
        return new Promise(resolve => setTimeout(() => resolve(
          inline.textContent.trim() === '[Researchers]' && tree.classList.contains('active')), 0));
    """)
    require(linked, "inline annotation did not activate its diagram node")
    driver.script("""
        document.querySelector('.sentence-drawer').close();
        return true;
    """)
    wait_for_value(driver, "return !document.querySelector('.sentence-drawer')")
    driver.script("""
        const range = document.createRange();
        range.selectNodeContents(document.querySelector('#e2e-sentence-miss'));
        window.getSelection().addRange(range);
        document.dispatchEvent(new Event('selectionchange'));
        return true;
    """)
    wait_for_value(driver, "return Boolean(document.querySelector('#selbar.is-open [data-role=sentence-analysis]'))")
    driver.script("document.querySelector('[data-role=sentence-analysis]').click(); return true")
    wait_for_value(driver, "return document.querySelector('.sentence-drawer .ai-button')?.textContent.includes('用 AI 解析这句')")
    count = len(provider.requests)
    driver.script("document.querySelector('.sentence-drawer .ai-button').click(); return true")
    wait_for_value(driver, "return Boolean(document.querySelector('#reading-coach-panel.is-open'))")
    body = wait_for_provider_requests(provider, count + 1)
    controls = next((data for message in body.get("messages", [])
                     if (data := decode_prefixed_json(message, CONTROLS_MARKER))), {})
    require(controls.get("controls", {}).get("action") == "sentence_analysis"
            and controls.get("controls", {}).get("promptKind") == "preset",
            "sentence analysis did not use the coach preset")
    require(any("写作迁移" in (message.get("content") or "") for message in body.get("messages", [])),
            "sentence analysis preset user message was missing")


def check_library_progress_and_zyz(driver: Driver) -> dict:
    asset_id = "p1-low-11"

    def progress():
        rows = invoke_data(driver, "practice_library_progress", {"activity": "reading"})
        return next((row for row in rows if row["assetId"] == asset_id), {})

    before = progress()
    source = (ROOT / "developer/tests/fixtures/zyz-reading-history-v2.synthetic.json").read_text(encoding="utf-8")
    preview = invoke_data(driver, "reading_preview_zyz_import", {"cmd": {"payloadText": source}})
    require(preview["counts"]["ready"] == 2, "source-generated ZYZ fixture did not match the packaged library")
    args = {"cmd": {"payloadText": source, "planId": preview["planId"]}}
    result = invoke_data(driver, "reading_commit_zyz_import", args)
    retry = invoke_data(driver, "reading_commit_zyz_import", args)
    require(result["imported"] == 2 and retry["imported"] == 0 and retry["duplicate"] == 2,
            "ZYZ import did not persist exactly one copy of each source attempt")
    flags = invoke_data(driver, "practice_library_update_flags", {"cmd": {
        "activity": "reading", "assetId": asset_id, "isFavorite": True, "isManuallyDone": True,
    }})
    after = progress()
    require(flags["isFavorite"] and after["isManuallyDone"]
            and after["attemptCount"] == before.get("attemptCount", 0) + 1
            and after["timedAttemptCount"] == before.get("timedAttemptCount", 0) + 1
            and after["totalDurationMs"] == before.get("totalDurationMs", 0) + 123000,
            "library status or practice duration differs from the durable imported data")
    return {"imported": result["imported"], "retryDuplicates": retry["duplicate"]}


def check_vocabulary_dictation(driver: Driver, app_data: Path) -> dict:
    word = invoke_data(driver, "vocab_upsert", {"cmd": {
        "term": "vernacular", "definition": "packaged dictation fixture",
    }})
    item_id = word["id"]

    def review_state():
        with database_connection(app_data) as conn:
            return [dict(row) for row in conn.execute(
                "SELECT * FROM vocabulary_memory WHERE item_id = ?", (item_id,)
            )]

    def skipped_answers():
        with database_connection(app_data) as conn:
            return conn.execute(
                "SELECT COUNT(*) FROM vocabulary_answer_log WHERE item_id = ? AND skipped = 1", (item_id,)
            ).fetchone()[0]

    commands = [
        {"spellingAnswer": "vernaculer", "skipped": False},
        {"spellingAnswer": " Vernacular ", "skipped": False},
        {"skipped": True},
    ]
    answer_ids = []
    for raw, expected in zip(commands, (False, True, None)):
        previous_review = review_state()
        args = {"cmd": {"itemId": item_id, "requestId": str(uuid.uuid4()),
                        "sessionId": str(uuid.uuid4()), **raw}}
        result = invoke_data(driver, "vocab_record_dictation_answer", args)
        require(result["correct"] is expected and result["answerId"] == args["cmd"]["requestId"],
                "dictation receipt returned an incorrect grade or ID")
        recorded_review = review_state()
        require(len(recorded_review) == 1 and recorded_review[0]["last_grade"] == 0
                and recorded_review[0]["interval_days"] == 1,
                "the first dictation miss should bring the word back tomorrow")
        require(not previous_review or recorded_review == previous_review,
                "only the first answer of a day may schedule a word")
        require(invoke_data(driver, "vocab_record_dictation_answer", args) == result,
                "replaying a dictation request returned a different receipt")
        require(review_state() == recorded_review, "a replay scheduled the same dictation miss twice")
        answer_ids.append(result["answerId"])

    wrong = invoke_data(driver, "vocab_dictation_mistakes", {})
    own_mistakes = [row for row in wrong if row["itemId"] == item_id]
    require(len(own_mistakes) == 1 and own_mistakes[0]["wrongCount"] == 2
            and own_mistakes[0]["lastWrongAnswer"] is None,
            "one misspelling and one skip should count as two misses, with no spelling stored for the skip")
    require(not invoke_data(driver, "vocab_answer_history", {"itemId": item_id}),
            "dictation leaked into the spaced-review answer history")
    with database_connection(app_data) as conn:
        rows = {row["id"]: (row["spelling_misses"], row["skipped"], row["answer_mode"]) for row in conn.execute(
            "SELECT id, spelling_misses, skipped, answer_mode FROM vocabulary_answer_log WHERE item_id = ?",
            (item_id,),
        )}
    require(rows == dict(zip(answer_ids, ((1, 0, "dictation"), (0, 0, "dictation"), (0, 1, "dictation")))),
            "dictation rows duplicated or were not separated from SRS review")
    native_audio = invoke_data(driver, "vocab_dictation_word_audio", {"term": "vernacular"})
    native_audio_frames = 0
    if native_audio is not None:
        with wave.open(io.BytesIO(base64.b64decode(native_audio, validate=True)), "rb") as audio:
            native_audio_frames = audio.getnframes()
            require(audio.getsampwidth() == 2 and native_audio_frames >= audio.getframerate() / 10
                    and any(audio.readframes(native_audio_frames)),
                    "the Windows dictation voice did not produce audible-length, nonempty PCM")
    invoke_data(driver, "upsert_setting", {"cmd": {
        "namespace": "frontend-preferences", "key": "vocabulary-dictation-settings",
        "value": {"retypeOnWrong": True, "keepAnswerUntilEnter": True},
    }})
    driver.script("location.hash = '#/vocabulary'; location.reload()")
    wait_for_vue(driver)
    driver.script("""
        const events = window.__packagedVoiceEvents = [];
        if (window.AudioBufferSourceNode) {
            const start = AudioBufferSourceNode.prototype.start;
            AudioBufferSourceNode.prototype.start = function (...args) {
                const result = start.apply(this, args);
                if (this.context.state === 'running') events.push('wave-playing');
                return result;
            };
        }
        const play = HTMLMediaElement.prototype.play;
        HTMLMediaElement.prototype.play = function (...args) {
            if (this instanceof HTMLAudioElement) {
                this.addEventListener('playing', () => events.push('wave-playing'), { once: true });
            }
            return play.apply(this, args);
        };
        if (!window.speechSynthesis || typeof window.SpeechSynthesisUtterance !== 'function') return;
        const original = speechSynthesis.speak.bind(speechSynthesis);
        const cancel = speechSynthesis.cancel.bind(speechSynthesis);
        speechSynthesis.cancel = () => {
            window.__packagedVoiceEvents.push('cancel');
            return cancel();
        };
        speechSynthesis.speak = request => {
            window.__packagedVoiceEvents.push('requested');
            for (const type of ['start', 'end', 'error']) {
                request.addEventListener(type, event => window.__packagedVoiceEvents.push(event.error || type));
            }
            return original(request);
        };
    """)
    wait_for_value(driver, """
        const link = document.querySelector('[data-tour="nav-sub-dictation"]');
        if (!link) return false;
        // A click during the initial load is refused, so retry until the mode shows.
        link.click();
        return link.getAttribute('aria-current') === 'page' && Boolean(document.querySelector('[data-dictation-pool]'));
    """, label="listening dictation mode switch")
    wait_for_value(driver, """
        const pool = document.querySelector('[data-dictation-pool="dictationMistakes"]');
        if (!pool || pool.disabled) return false;
        pool.click();
        return true;
    """, label="dictation mistakes pool")
    wait_for_value(driver, """
        const start = document.querySelector('[data-vocab-dictation] dialog[open] button[type=submit]');
        if (!start || start.disabled) return false;
        start.click();
        return true;
    """, label="start dictation from pool settings")
    wait_for_value(driver, "return Boolean(document.querySelector('[data-dictation-prompt] input'))",
                   label="dictation prompt")
    require(driver.script("""
        const panel = document.querySelector('[data-vocab-dictation]');
        return !/vernacular/i.test(panel.outerHTML);
    """), "the spelling was present before answering in the packaged prompt")
    if driver.script("return Boolean(document.querySelector('[data-dictation-prompt] [aria-label=播放词音]'))"):
        element = driver.call("POST", f"/session/{driver.sid}/element", {
            "using": "css selector", "value": '[data-dictation-prompt] [aria-label="播放词音"]',
        })
        element_id = element.get("value", element)["element-6066-11e4-a52e-4f735466cecf"]
        driver.call("POST", f"/session/{driver.sid}/element/{element_id}/click", {})
        deadline = time.monotonic() + 9  # the online voice may take its 4s load timeout before the local fallback
        while time.monotonic() < deadline and not driver.script("""
                return window.__packagedVoiceEvents.some(event => event !== 'requested' && event !== 'cancel')
                    || Boolean(document.querySelector('[data-dictation-prompt] [role=status]'));
        """):
            time.sleep(0.1)
    voice_events = driver.script("return window.__packagedVoiceEvents || []")
    if native_audio_frames:
        require("wave-playing" in voice_events or "start" in voice_events,
                f"a usable local voice was available but did not play in the packaged UI: {voice_events}")
    before_skip = skipped_answers()
    driver.script("""
        [...document.querySelectorAll('[data-dictation-prompt] button')]
            .find(button => button.textContent.trim() === '跳过').click();
    """)
    wait_for_value(driver, """
        return [...document.querySelectorAll('[data-dictation-prompt] [role="status"]')]
            .some(feedback => feedback.textContent.includes('vernacular'));
    """, label="dictation feedback and revealed spelling")
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline and skipped_answers() == before_skip:
        time.sleep(0.1)
    require(skipped_answers() == before_skip + 1, "skipping in the Vue dictation path was not recorded")
    memory = review_state()
    list_id = f"list:{uuid.uuid4()}"
    send = "return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])"
    merged = driver.script(send, ["vocab_merge_wordlist", {
        "listId": list_id, "newListTitle": "Packaged recognition",
        "entries": [{"term": word["term"], "importance": 3, "pronunciationRisk": True}],
    }])
    require(merged["added"] == 1, "creating a word list and assigning its first word was not atomic")
    answer_args = {"recognitionOnly": True, "cmd": {
        "itemId": item_id, "requestId": str(uuid.uuid4()), "sessionId": str(uuid.uuid4()),
        "listId": list_id, "recognition": 0, "grade": 0, "spellingMisses": 0,
        "skipped": False, "intraCycles": 0, "final": True, "intraGrades": [],
    }}
    invoke_data(driver, "vocab_record_answer", answer_args)
    invoke_data(driver, "vocab_record_answer", answer_args)
    summary = driver.script(send, ["vocab_wordbook_answer_summary", {"listId": list_id}])
    require(summary == [{"itemId": item_id, "mode": "recognition", "attempts": 1, "correct": 0}],
            "recognition history did not persist exactly once within its own word list")
    require(review_state() == memory, "a second answer on the same day changed the schedule")
    voice_events = driver.script("return window.__packagedVoiceEvents || []")
    return {"recorded": len(answer_ids), "wrongCount": own_mistakes[0]["wrongCount"], "missSchedulesReview": True,
            "scopedRecognition": summary[0],
            "nativeVoiceEvents": voice_events, "nativeAudioFrames": native_audio_frames}


def check_passage_review(driver: Driver) -> dict:
    """Rate a passage from the review queue in the real window, then take it back."""
    queue = invoke_data(driver, "review_queue", {})
    entry = next((item for item in queue["items"] if item["activity"] == "reading"), None)
    require(entry is not None, f"finished reading practice never reached the review queue: {queue}")
    asset_id = entry["assetId"]

    def current():
        items = invoke_data(driver, "review_queue", {})["items"]
        return next(item for item in items if item["assetId"] == asset_id)

    def press(label: str):
        wait_for_value(driver, """
            const button = [...document.querySelectorAll('[data-review-rating] button')]
                .find(button => button.textContent.trim() === arguments[0] && !button.disabled);
            button?.click();
            return Boolean(button);
        """, label=f"{label} in the rating bar", args=[label])

    driver.script("location.hash = '#/history?section=review'")
    wait_for_value(driver, "return document.querySelectorAll('[data-memory-bin]').length >= 4", label="review overview")
    last = entry["last"]["attemptId"]
    review_page = f"#/reading/{urllib.parse.quote(asset_id)}/review/{urllib.parse.quote(last)}"
    driver.script("location.hash = arguments[0]", [review_page])
    wait_for_value(driver, "return Boolean(document.querySelector('.review-panel'))", label="ordinary record")
    require(not driver.script("return Boolean(document.querySelector('[data-review-rating]'))"),
            "an ordinary record shows the review rating")
    driver.script("location.hash = arguments[0]", [f"{review_page}?review=1"])
    press("模糊")
    wait_for_value(driver, "return document.querySelector('[data-review-rating]')?.textContent.includes('已记为')",
                   label="saved rating")
    rated = current()
    require(rated["ratedToday"] == 1 and rated["review"]["lastGrade"] == 1 and rated["review"]["intervalDays"] >= 3,
            f"the rating did not schedule the passage: {rated}")
    press("撤销")
    wait_for_value(driver, "return !document.querySelector('[data-review-rating]')?.textContent.includes('已记为')",
                   label="undone rating")
    require(current() == entry, "taking the rating back did not restore the schedule")
    return {"queued": len(queue["items"]), "rated": rated["review"]["intervalDays"]}


def check_reading_recall(driver: Driver) -> dict:
    driver.script("location.hash = '#/?view=more'")
    wait_for_value(driver, """return !!document.querySelector('[data-reading-more].active [data-action="open-reading-memorize"]')""")
    driver.script("""document.querySelector('[data-action="open-reading-memorize"]').click()""")
    wait_for_value(driver, "return !!document.querySelector('[data-reading-recall] .catalog a')")
    driver.script("""
        const input = document.querySelector('[data-reading-recall] input[type=search]');
        input.value = 'p1-medium-63';
        input.dispatchEvent(new Event('input', {bubbles:true}));
    """)
    wait_for_value(driver, "return document.querySelectorAll('[data-reading-recall] .catalog li').length === 1")
    driver.script("document.querySelector('.recall .catalog a').click()")
    wait_for_value(driver, "return document.querySelectorAll('.recall .reveal').length === 13")
    require(driver.script("return !document.querySelector('.recall .answer')"), "answers started revealed")
    driver.script("document.querySelector('.recall .reveal').click()")
    wait_for_value(driver, """return document.querySelector('.recall .answer strong')?.textContent === 'FALSE'""")
    driver.script("document.querySelector('.recall .answer .link').click()")
    wait_for_value(driver, """return document.querySelector('.recall .passage .highlight')?.textContent.includes('Darwin')""")
    driver.script("document.querySelector('.recall .tabs .link').click()")
    wait_for_value(driver, "return !!document.querySelector('.recall .answer')")
    driver.script("document.querySelectorAll('.recall .tabs .choices button')[1].click()")
    wait_for_value(driver, "return !!document.querySelector('.recall .language dt') && !!document.querySelector('.recall .sentences article')")
    driver.script("location.hash = '#/reading-recall/p1-high-254'")
    wait_for_value(driver, """return document.querySelector('.recall h1')?.textContent.includes('Maori') &&
        document.querySelectorAll('.recall .reveal').length === 13""")
    return {"answer": True, "passage": True, "language": True, "atlasVersion": True}


def seed_previous_release(app_data: Path) -> dict:
    """The database a 0.1.x user has: schema 9 with a day of 「今日学习」."""
    path = app_data / "IELTS EVO/db/ielts-evo-v2.db"
    path.parent.mkdir(parents=True)
    day = (date.today() - timedelta(days=1)).isoformat()
    stamp = f"{day}T04:00:00+00:00"
    with closing(sqlite3.connect(path)) as conn:
        conn.executescript((ROOT / "crates/ielts-db/migrations/0001_baseline.sql").read_text(encoding="utf-8"))
        conn.execute("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY NOT NULL, name TEXT NOT NULL, applied_at TEXT NOT NULL)")
        conn.execute("INSERT INTO schema_migrations VALUES (9, 'baseline', ?)", (stamp,))
        conn.execute("INSERT INTO study_plans VALUES (?, 'local', '今日学习', 0, ?, ?, ?)", (f"daily:{day}", day, stamp, stamp))
        conn.executemany("INSERT INTO study_plan_items VALUES (?, ?, 'manual', ?, 15, ?, ?)", [
            ("old-done", f"daily:{day}", "Finished before the update", 1, stamp),
            ("old-open", f"daily:{day}", "Planned before the update", 0, stamp)])
        conn.commit()
    return previous_release_rows(path)


def previous_release_rows(path: Path) -> dict:
    with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=5)) as conn:
        return {table: conn.execute(f"SELECT * FROM {table} ORDER BY 1").fetchall()
                for table in ("study_plans", "study_plan_items")}


def check_silent_upgrade(driver: Driver, app_data: Path, before: dict) -> dict:
    path = isolated_database(app_data)
    require(previous_release_rows(path) == before, "the upgrade changed rows of the previous release")
    with closing(database_connection(app_data)) as conn:
        versions = [row[0] for row in conn.execute("SELECT version FROM schema_migrations ORDER BY version")]
        require(versions == [9, 10, 11], f"unexpected schema versions: {versions}")
    copies = list((app_data / "IELTS EVO/backups").glob("pre-migrate-*.db"))
    require(len(copies) == 1 and previous_release_rows(copies[0]) == before,
            f"the copy taken before the upgrade is missing or incomplete: {copies}")
    driver.script("location.hash = '#/checklist?view=today'")
    wait_for_value(driver, """
        return document.querySelector('[data-group="overdue"]')?.textContent.includes('Planned before the update');
    """, label="earlier task in the checklist")
    alert = driver.script("return [...document.querySelectorAll('[role=alert]')].map(node => node.textContent.trim()).join()")
    require(not alert, f"the upgrade showed a message: {alert}")
    return {"versions": versions, "copy": copies[0].name}


def start_daily_task(driver: Driver) -> str:
    driver.script("location.hash = '#/'")
    wait_for_value(driver, "return document.querySelectorAll('[data-today-study] .cl-add__list option').length >= 6")
    driver.script("""
        const form = document.querySelector('[data-today-study] .cl-add');
        const fill = (field, value, type) => {
            field.value = value;
            field.dispatchEvent(new Event(type, {bubbles: true}));
        };
        fill(form.querySelector('.cl-add__list'), 'reading', 'change');
        fill(form.querySelector('[data-checklist-add]'), 'Packaged reading', 'input');
        form.requestSubmit();
    """)
    task_id = wait_for_value(driver, """
        return [...document.querySelectorAll('[data-study-id]')]
          .find(row => row.textContent.includes('Packaged reading'))?.dataset.studyId;
    """, label="persist reading task")
    for done in (True, False):
        driver.script("""document.querySelector('[data-study-id="' + arguments[0] + '"] .cl-check').click()""", [task_id])
        wait_for_value(driver, """
            const row = document.querySelector('[data-study-id="' + arguments[0] + '"]');
            return row?.classList.contains('done') === arguments[1];
        """, args=[task_id, done], label="manual task toggle")
    driver.script("""document.querySelector('[data-study-id="' + arguments[0] + '"] [data-task-practice]').click()""",
                  [task_id])
    wait_for_reading_view(driver)
    reset_reading_route(driver)
    require(daily_task(driver, task_id)["status"] == "open", "opening practice completed the task")
    return task_id


def checklist_tasks(driver: Driver, action: dict) -> list:
    return invoke_data(driver, "checklist", {"action": action})["tasks"]


def daily_task(driver: Driver, task_id: str) -> dict:
    return next(row for row in checklist_tasks(driver, {"kind": "read"}) if row["id"] == task_id)


def verify_daily_task(driver: Driver, task_id: str) -> dict:
    task = daily_task(driver, task_id)
    require(task["status"] == "done" and task["receipt"]["attemptId"] == "packaged-mistake-book",
            f"expected the first nonblank submission to complete the task: {task}")
    driver.script("location.hash = '#/checklist?view=today'")
    wait_for_value(driver, """
        const row = document.querySelector('.cl-row[data-study-id="' + arguments[0] + '"]');
        return row?.classList.contains('done') && !!row.querySelector('.receipt');
    """, args=[task_id], label="automatic receipt in the checklist")
    menu = check_checklist_menu(driver, task_id)
    tasks = checklist_tasks(driver, {"kind": "remove", "id": task_id})
    tasks += checklist_tasks(driver, {"kind": "read"})
    require(all(row["id"] != task_id for row in tasks), "removed task reappeared")
    return {"autoCompleted": True, "history": True, "menu": menu, "remove": True}


def check_checklist_menu(driver: Driver, task_id: str) -> dict:
    """Reopen the task, then change it only through the right-click menu."""
    driver.script("""document.querySelector('[data-checklist-page] .cl-row.done[data-study-id="' +
                    arguments[0] + '"] .cl-check').click()""", [task_id])
    wait_for_value(driver, """return !!document.querySelector('.cl-row:not(.done)[data-study-id="' +
                   arguments[0] + '"]')""", args=[task_id], label="reopened checklist task")
    require(daily_task(driver, task_id)["status"] == "open", "old work completed a reopened task again")

    def choose(item: str) -> None:
        row = """document.querySelector('[data-checklist-page] [data-study-id="' + arguments[0] + '"]:not(.done)')"""
        wait_for_value(driver, f"return !!{row}", args=[task_id], label="open task row")
        driver.script(f"""{row}.dispatchEvent(new MouseEvent('contextmenu',
            {{bubbles: true, cancelable: true, clientX: 400, clientY: 300}}))""", [task_id])
        wait_for_value(driver, "return !!document.querySelector('[data-task-menu] [data-menu=\"' + arguments[0] + '\"]')",
                       args=[item], label=f"menu item {item}")
        driver.script("document.querySelector('[data-task-menu] [data-menu=\"' + arguments[0] + '\"]').click()", [item])

    choose("priority-3")
    wait_for_value(driver, """return document.querySelector('[data-study-id="' + arguments[0] + '"]')?.dataset.priority === '3'""",
                   args=[task_id], label="priority from the menu")
    choose("delete")
    wait_for_value(driver, "return !!document.querySelector('[data-checklist-toast] button')", label="undo notice")
    driver.script("document.querySelector('[data-checklist-toast] button').click()")
    wait_for_value(driver, """return !!document.querySelector('[data-study-id="' + arguments[0] + '"]')""",
                   args=[task_id], label="undone delete")
    require(daily_task(driver, task_id)["priority"] == 3, "the menu change was not saved")
    return {"reopen": True, "priority": True, "undoDelete": True}


def check_companion_composer(driver: Driver) -> dict:
    driver.script("location.hash = '#/coach'")
    wait_for_value(driver, "return !!document.querySelector('.co-composer__input:enabled')", label="Nina composer")
    driver.script("""
        const input = document.querySelector('.co-composer__input');
        input.focus();
        input.value = '马梓恒';
        input.dispatchEvent(new Event('input', {bubbles: true}));
    """)
    driver.script("document.querySelector('.co-composer').requestSubmit()")
    wait_for_value(driver, """
        return document.querySelectorAll('.nina-shower .mood-mascot').length === 10
            && !document.querySelector('.co-note') && !document.querySelector('.co-composer__input').value;
    """, label="local heart shower")
    driver.script("""
        const input = document.querySelector('.co-composer__input');
        input.value = '讲解 @p1-high-24';
        input.dispatchEvent(new Event('input', {bubbles: true}));
    """)
    wait_for_value(driver, """
        return document.querySelector('.co-mentions [role=option]')?.textContent.includes('p1-high-24');
    """, label="local question search")
    driver.script("document.querySelector('.co-mentions [role=option]').click()")
    wait_for_value(driver, """
        return document.querySelector('.co-attachments button')?.textContent.includes('p1-high-24')
          && document.querySelector('.co-composer__input').value.trim() === '讲解';
    """, label="attach reading paper")
    driver.script("document.querySelector('.co-attachments button').click()")
    wait_for_value(driver, """
        return !document.querySelector('.co-attachments, .nina-shower, .co-note');
    """, label="remove reference and finish shower")
    return {"localShower": True, "readingReference": True}


def check_mistake_book(driver: Driver) -> dict:
    attempt_id, asset_id, question_id = "packaged-mistake-book", "p1-low-11", "q1"
    invoke_data(driver, "reading_submit_attempt", {"cmd": {
        "attemptId": attempt_id, "assetId": asset_id, "answers": {question_id: "Z"},
        "markedQuestions": [], "questionTimeline": [], "idempotencyKey": attempt_id,
    }})
    reason = invoke_data(driver, "mistake_book_save_reason", {"cmd": {"label": "Packaged reason"}})
    invoke_data(driver, "mistake_book_save_entry", {"cmd": {
        "attemptId": attempt_id, "questionId": question_id, "reasonIds": [reason["id"], "misread"], "note": "Packaged note",
    }})
    book = invoke_data(driver, "mistake_book_get", {})
    wrong = next((row for row in book["occurrences"]
                  if row["attemptId"] == attempt_id and row["questionId"] == question_id), {})
    require(set(wrong["reasonIds"]) == {reason["id"], "misread"} and wrong.get("note") == "Packaged note",
            "wrong-question annotations did not survive a fresh IPC read")
    route = "#/history?" + urllib.parse.urlencode({
        "section": "mistake-book", "mistakeAttempt": attempt_id, "mistakeQuestion": question_id,
    })
    driver.script("location.hash = arguments[0]", [route])
    wait_for_value(driver, """
        const detail = document.querySelector('[data-mistake-detail]');
        const stem = detail?.querySelector('[data-mistake-stem]');
        const dialog = document.querySelector('dialog[aria-labelledby="mistake-reason-title"]');
        return Boolean(stem?.textContent.includes('biggest range of bovids')
          && dialog && getComputedStyle(dialog).display === 'none'
          && detail.querySelectorAll('[data-mistake-reason][aria-pressed=true]').length === 2
          && detail.textContent.includes('Packaged reason')
          && (detail.textContent.includes('Packaged note')
            || detail.querySelector('[data-mistake-note]')?.value === 'Packaged note'));
    """, label="mistake book shows the original question, reason and note")
    invoke_data(driver, "mistake_book_delete_reason", {"cmd": {"id": reason["id"]}})
    updated = invoke_data(driver, "mistake_book_get", {})
    entry = next(row for row in updated["occurrences"]
                 if row["attemptId"] == attempt_id and row["questionId"] == question_id)
    require(entry["reasonIds"] == ["misread"] and entry["note"] == "Packaged note",
            "removing a reason should keep the user's question note")
    screenshot = REPORT.parent / "mistake-book-current.png"
    driver.screenshot(screenshot)
    return {"screenshot": str(screenshot.resolve())}


def check_coach(driver: Driver, app_data: Path, asset_id: str, asset_payload: dict, provider: FakeCoachProvider,
                checks: dict, resource_root: Path):
    config_id = str(uuid.uuid4())
    try:
        config = invoke_data(driver, "ai_upsert_config", {"cmd": {
            "id": config_id, "configName": "Packaged Coach E2E", "provider": "openai",
            "baseUrl": provider.base_url, "defaultModel": "packaged-coach-requested", "isEnabled": True,
            "apiKey": "packaged-local-only-key"}})
        require(_credential_exists(config_id), "test credential was not written to Windows Credential Manager")
        invoke_data(driver, "ai_set_default_config", {"id": config["id"]})
        return _check_coach_with_config(driver, app_data, asset_id, asset_payload, provider, checks, resource_root)
    finally:
        cleanup_test_ai_config(driver, config_id)


def check_writing_streaming_evaluation(driver: Driver) -> dict:
    config_id = str(uuid.uuid4())
    essay = (
        "📚 Public libraries provides a quiet place to read and work. "
        "This service helps learners who cannot afford an internet connection at home.\n\n"
        "Councils should support libraries and extend their opening hours. "
        "They could also lend computers to adults enrolled in evening classes."
    )
    with FakeWritingStream() as provider:
        try:
            config = invoke_data(driver, "ai_upsert_config", {"cmd": {
                "id": config_id, "configName": "Packaged Writing Stream E2E", "provider": "openai",
                "baseUrl": provider.base_url, "defaultModel": provider.MODEL, "isEnabled": True,
                "apiKey": "packaged-local-only-key"}})
            invoke_data(driver, "ai_set_default_config", {"id": config["id"]})
            driver.script("location.hash = '#/writing?taskType=task2'")
            wait_for_value(driver, """
                const input = document.querySelector('#custom-topic-text');
                const essay = document.querySelector('textarea.essay-input');
                if (!input || !essay || essay.closest('[inert]')) return false;
                for (const [field, value] of [[input, arguments[0]], [essay, arguments[1]]]) {
                    field.value = value;
                    field.dispatchEvent(new Event('input', {bubbles: true}));
                }
                return true;
            """, args=["Should councils fund public libraries?", essay], label="free-writing editor ready")
            wait_for_value(driver, """
                const submit = document.querySelector('.submit-btn:not(:disabled)');
                if (!submit) return false;
                submit.click();
                return true;
            """, label="submit the writing draft")
            wait_for_value(driver, """
                const proceed = document.querySelector('.compose-page .dialog-actions .btn-primary');
                if (!proceed) return false;
                proceed.click();
                return true;
            """, label="confirm the short synthetic essay")

            awaiting = wait_for_value(driver, """
                const page = document.querySelector('.evaluating-page');
                const activity = page?.querySelector('#assessment-progress-status');
                const bar = page?.querySelector('[role=progressbar]');
                if (!page?.querySelector('[data-evaluation-stage="scoring"]')
                    || activity?.dataset.evaluationActivity !== 'waiting'
                    || bar?.getAttribute('aria-valuenow') !== '0'
                    || page.querySelector('.essay-content')?.textContent.trim() !== arguments[0]) return false;
                return { attemptId: location.hash.split('/').at(-1), progress: 0 };
            """, args=[essay], label="scoring starts at zero with the whole original essay")
            provider.begin.set()
            receiving = """
                const page = document.querySelector('.evaluating-page');
                const stage = page?.querySelector('[data-evaluation-stage]')?.dataset.evaluationStage;
                const activity = page?.querySelector('#assessment-progress-status')?.dataset.evaluationActivity;
                const value = page?.querySelector('[role=progressbar]')?.getAttribute('aria-valuenow');
                if (stage !== arguments[0] || activity !== 'receiving' || value == null) return false;
                return {activity, percent: Number(value)};
            """
            scoring = wait_for_value(driver, receiving, args=["scoring"],
                                     label="live scoring activity before SSE completion")
            require(scoring["percent"] == awaiting["progress"], "a fragment advanced the work percentage")
            provider.finish_scoring.set()
            review = wait_for_value(driver, receiving, args=["reviewing"],
                                    label="live review activity while details are still in flight")
            require(scoring["percent"] < review["percent"] < 100, f"unexpected review progress: {review}")
            driver.script("""
                window.__writingSavedProgress = false;
                const observer = new MutationObserver(() => {
                    if (!document.querySelector('.evaluating-page [role=progressbar][aria-valuenow="100"]')) return;
                    window.__writingSavedProgress = true;
                    observer.disconnect();
                });
                observer.observe(document.querySelector('#app'), {
                    subtree: true, childList: true, attributes: true, attributeFilter: ['aria-valuenow']
                });
            """)
            provider.finish_review.set()
            wait_for_value(driver, """
                const mark = Array.from(document.querySelectorAll('.annotated-essay .essay-mark'))
                    .find(node => node.textContent === arguments[0]);
                return Boolean(window.__writingSavedProgress
                    && mark
                    && document.getElementById(mark.getAttribute('aria-controls'))?.textContent.includes(arguments[1]));
            """, args=[provider.QUOTE, provider.NOTE], label="saved progress and anchored annotation on the result page")
            evaluation = invoke_data(driver, "writing_get_evaluation", {"attemptId": awaiting["attemptId"]})
            feedback = evaluation.get("feedback") or {}
            annotations = feedback.get("annotations") or []
            require(evaluation.get("status") == "degraded" and bool(evaluation.get("score"))
                    and (evaluation.get("degradation") or {}).get("missing") == ["annotations_partial"]
                    and feedback.get("strengths") == "Clear position.",
                    f"partial review did not retain score and report: {evaluation}")
            require(len(annotations) == 1 and annotations[0]["quote"] == provider.QUOTE,
                    f"partial review did not retain the successful annotation: {annotations}")
            expected = ["annotations P0", "annotations P1", "lexical", "report", "score", "score"]
            require(sorted(provider.requests) == expected, f"unexpected writing calls: {provider.requests}")
            return {"scoringPercentOnFirstFragment": scoring["percent"], "reviewPercentOnFirstFragment": review["percent"],
                    "savedPercent": 100, "providerRequests": sorted(provider.requests),
                    "annotationQuote": annotations[0]["quote"], "degradation": evaluation["degradation"]["missing"]}
        finally:
            cleanup_test_ai_config(driver, config_id)


def _check_coach_with_config(driver: Driver, app_data: Path, asset_id: str, asset_payload: dict,
                             provider: FakeCoachProvider, checks: dict, resource_root: Path):
    attempt = invoke_data(driver, "reading_submit_attempt", {"cmd": {
        "attemptId": "packaged-coach-attempt", "assetId": asset_id, "answers": {},
        "markedQuestions": [], "questionTimeline": [], "idempotencyKey": "packaged-coach-submit"}})
    require(attempt["attempt"]["status"] == "completed", "Coach evidence attempt was not completed")
    score_query = "SELECT status,score_value,score_scale,correct_count,question_count FROM attempts WHERE id=?"
    with closing(database_connection(app_data)) as conn:
        original_score = tuple(conn.execute(score_query, (attempt["attempt"]["id"],)).fetchone())
    thread = invoke_data(driver, "coach_ensure_thread", {"cmd": {
        "attemptId": attempt["attempt"]["id"], "assetId": asset_id, "kind": "chat"}})
    successful = invoke_data(driver, "coach_run", {"cmd": {"threadId": thread["id"], "content": "Explain my canonical reading result."}})
    assistant = successful["assistantMessage"]
    provider.invalid_answer = True
    failure = driver.script("return window.__TAURI_INTERNALS__.invoke('coach_run', {cmd: {threadId: arguments[0], content: 'Explain again.'}})", [thread["id"]])
    require(isinstance(failure, dict) and failure.get("ok") is False
            and failure.get("error", {}).get("code") == "coach.provider_failed", f"Coach illegal answer was accepted: {failure}")
    require(len(provider.requests) == 2, "Coach fake provider expected exactly two requests")
    with closing(database_connection(app_data)) as conn:
        conn.execute("BEGIN")
        messages = conn.execute("SELECT * FROM coach_messages WHERE thread_id=? ORDER BY sequence", (thread["id"],)).fetchall()
        require(len(messages) == 4, "Coach success/failure messages did not commit exactly once")
        require(messages[1]["id"] == assistant["id"] and messages[0]["id"] == successful["userMessage"]["id"], "Coach IPC message IDs differ from SQLite")
        receipts = [assert_coach_receipt(conn, assistant["structuredPayload"], dict(messages[1]), provider, 0, False),
                    assert_coach_receipt(conn, json.loads(messages[3]["structured_payload"]), dict(messages[3]), provider, 1, True)]
        for request in provider.requests:
            assert_coach_evidence(conn, request, asset_payload, attempt["attempt"]["id"], asset_id)
        require(json.loads(messages[1]["structured_payload"]) == assistant["structuredPayload"], "Coach IPC payload differs from SQLite")
        require(conn.execute("SELECT status FROM coach_threads WHERE id=?", (thread["id"],)).fetchone()[0] == "degraded", "Coach failed thread not degraded")
        require(tuple(conn.execute(score_query, (attempt["attempt"]["id"],)).fetchone()) == original_score,
                "Coach success/failure mutated canonical reading scores")
    assert_selection_coach_ui(driver, asset_id)
    checks["selectionCoachUi"] = "passed"
    assert_selection_coach_request(driver, asset_id, attempt["attempt"]["id"], provider)
    checks["selectionCoachRequest"] = "passed"
    assert_sentence_analysis_review(driver, resource_root, asset_payload.get("examId") or asset_id, provider)
    checks["sentenceAnalysisReview"] = "passed"
    return receipts


def native_app_pids(app: Path) -> list[int]:
    require(os.name == "nt", "native process exit verification requires Windows")
    quoted = str(app.resolve()).replace("'", "''")
    name = app.stem.replace("'", "''")
    # Avoid loading cmdlet modules on every poll while Windows shuts down the app.
    command = (
        "$ErrorActionPreference = 'Stop'; "
        f"foreach ($process in [System.Diagnostics.Process]::GetProcessesByName('{name}')) {{ "
        "try { $path = $process.MainModule.FileName } "
        "catch [System.ComponentModel.Win32Exception], [System.InvalidOperationException] { continue }; "
        f"if ($path -eq '{quoted}') {{ [Console]::WriteLine($process.Id) }} "
        "}"
    )
    result = subprocess.run(["powershell", "-NoProfile", "-Command", command], capture_output=True, text=True, timeout=10, check=True)
    return [int(pid) for pid in result.stdout.splitlines()]


def request_native_exit(app: Path, *, force: bool = False) -> int:
    pids = native_app_pids(app)
    require(len(pids) == 1, f"expected one staged process for native exit: {pids}")
    path = str(app.resolve(strict=True)).replace("'", "''")
    timeout_ms = 20000 if force else 8000
    action = "$process.Kill()" if force else (
        "if (-not $process.CloseMainWindow()) { throw 'native window close was not accepted' }"
    )
    command = (
        "$ErrorActionPreference = 'Stop'; "
        f"$process = [System.Diagnostics.Process]::GetProcessById({pids[0]}); "
        "$null = $process.Handle; "
        f"if ($process.MainModule.FileName -ne '{path}') {{ throw 'staged executable path changed' }}; "
        "$watch = [System.Diagnostics.Stopwatch]::StartNew(); "
        f"{action}; "
        f"$remaining = [Math]::Max(0, {timeout_ms} - $watch.ElapsedMilliseconds); "
        f"if (-not $process.WaitForExit([int]$remaining) -or $watch.ElapsedMilliseconds -gt {timeout_ms}) "
        f"{{ throw 'staged native application did not exit within {timeout_ms}ms' }}; "
        "[Console]::WriteLine($watch.ElapsedMilliseconds)"
    )
    result = subprocess.run(
        ["powershell", "-NoProfile", "-Command", command],
        capture_output=True, text=True, timeout=timeout_ms / 1000 + 5,
    )
    require(result.returncode == 0, f"could not confirm native exit: {result.stderr.strip()}")
    return int(result.stdout.strip())


def close_native_app(driver: Driver, app: Path, *, force: bool = False):
    if force:
        request_native_exit(app, force=True)
        driver.close()
        driver.sid = None
        return
    require(bool(native_app_pids(app)), "staged native application process could not be identified")
    driver.close()
    driver.sid = None
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        if not native_app_pids(app):
            return
        time.sleep(0.25)
    raise RuntimeError("staged native application did not exit before fixture/restart")


WRITING_CLOSE_DRAFT = "Native window close must save the last edit before the autosave timer fires."


def check_writing_draft_native_close(driver: Driver, app: Path, app_data: Path) -> dict:
    driver.script("location.hash = '#/writing'")
    wait_for_value(driver, """
        return !!document.querySelector('.practice-shell:not([inert]) textarea.essay-input');
    """, label="writing editor ready")
    # Keep the autosave from masking a missing close handler.
    driver.script("""
        const original = window.setTimeout.bind(window);
        window.setTimeout = (handler, delay, ...args) =>
            original(handler, delay === 500 ? 30000 : delay, ...args);
        const editor = document.querySelector('textarea.essay-input');
        editor.value = arguments[0];
        editor.dispatchEvent(new Event('input', { bubbles: true }));
    """, [WRITING_CLOSE_DRAFT])
    with closing(database_connection(app_data)) as conn:
        require(conn.execute("SELECT 1 FROM writing_drafts WHERE content_text=?", (WRITING_CLOSE_DRAFT,)).fetchone() is None,
                "draft was already autosaved before the native close")

    elapsed_ms = request_native_exit(app)
    driver.close()
    driver.sid = None
    with closing(database_connection(app_data)) as conn:
        require(conn.execute("SELECT 1 FROM writing_drafts WHERE content_text=?", (WRITING_CLOSE_DRAFT,)).fetchone() is not None,
                "closing the native window did not save the latest writing edit")
    return {"closeToProcessExitMs": elapsed_ms, "draftSavedBeforeRestart": True}


def check_database_startup_recovery(driver: Driver, app: Path, app_data: Path) -> dict:
    original = isolated_database(app_data)
    close_native_app(driver, app)
    original_digest = sha256_file(original)
    locator = original.parent / "active-database"
    require(not locator.exists(), "synthetic database unexpectedly already has a recovery locator")
    fixture_id = str(uuid.uuid4())
    corrupt = original.parent / f"restored-{fixture_id}.db"
    corrupt_bytes = b"isolated packaged recovery fixture"
    corrupt.write_bytes(corrupt_bytes)
    locator.write_text(fixture_id, encoding="ascii")

    driver.create(str(app))
    wait_for_value(driver, """
        return location.pathname.endsWith('/recovery.html')
            && Boolean(document.querySelector('#detail')?.textContent)
            && Boolean(document.querySelector('#data-directory')?.textContent)
            && !document.querySelector('#retry')?.disabled;
    """, label="recovery page without a working database")
    require(driver.script("""
        return Boolean(document.querySelector('#open-directory') && document.querySelector('#verify-backup')
            && document.querySelector('#preview').hidden);
    """), "recovery controls should be available with no confirmed backup")
    refused = driver.script("""
        return window.__TAURI_INTERNALS__.invoke('db_recovery_restore', {token: 'unverified'})
            .then(() => false, () => true);
    """)
    require(refused, "recovery accepted a backup that was never verified")
    blocked = driver.script("""
        return window.__TAURI_INTERNALS__.invoke('get_app_info')
            .then(() => false, () => true);
    """)
    require(blocked, "the recovery window started the normal application's command handler")
    driver.script("document.querySelector('#retry').click()")
    wait_for_value(driver, """
        return !document.querySelector('#error').hidden && !document.querySelector('#retry').disabled;
    """, label="failed retry keeps the recovery page available")
    require(sha256_file(original) == original_digest and corrupt.read_bytes() == corrupt_bytes,
            "recovery startup or retry changed an existing database")
    require(locator.read_text(encoding="ascii") == fixture_id, "failed retry changed the active database")
    return {"route": "recovery.html", "retryStayedOnPage": True, "originalPreserved": True}


def seed_closed_daily_attempt(app_data: Path, day: str):
    previous = (date.fromisoformat(day) - timedelta(days=2)).isoformat()
    with closing(database_connection(app_data, writable=True)) as conn, conn:
        graded = [("packaged-daily-previous", previous, 2), ("packaged-daily-yesterday", day, 4)]
        for attempt, observed, correct in graded:
            stamp = datetime.fromisoformat(observed).replace(hour=12).astimezone(timezone.utc).isoformat()
            asset = f"{attempt}-asset"
            conn.execute(
                "INSERT INTO practice_assets (id,activity,source_kind,title,category,schema_version,fingerprint,created_at,updated_at) "
                "VALUES (?, 'reading','imported','Daily reading','P2',1,'daily-fixture',?,?)",
                (asset, stamp, stamp),
            )
            conn.execute(
                "INSERT INTO attempts (id,activity,asset_id,mode,status,started_at,submitted_at,completed_at,"
                "schema_version,created_at,updated_at) VALUES (?, 'reading',?,'single','completed',?,?,?,2,?,?)",
                (attempt, asset, stamp, stamp, stamp, stamp, stamp),
            )
            conn.executemany(
                "INSERT INTO attempt_answers (attempt_id,question_id,answer_json,is_correct,question_kind) "
                "VALUES (?,?,?,?, 'tfng')",
                ((attempt, f"q{i}", json.dumps("True"), i < correct) for i in range(5)),
            )
        for activity in ("listening", "writing"):
            stamp = datetime.fromisoformat(day).replace(hour=13).astimezone(timezone.utc).isoformat()
            conn.execute(
                "INSERT INTO attempts (id,activity,mode,status,started_at,submitted_at,completed_at,"
                "schema_version,created_at,updated_at) VALUES (?, ?, 'single','completed',?,?,?,2,?,?)",
                (f"packaged-daily-{activity}", activity, stamp, stamp, stamp, stamp, stamp),
            )


def check_notebook_day(driver: Driver, day: str, sparse_day: str):
    driver.script("location.hash = '#/notebook'; return true")
    for displayed_day in (day, sparse_day):
        selector = f"[data-notebook-day='{displayed_day}']"
        wait_for_value(driver, f"return Boolean(document.querySelector({selector!r}))")
        driver.script("document.querySelector(arguments[0]).click(); return true", [selector])
        wait_for_value(driver, "return Boolean(document.querySelector('[data-notebook-daily]'))")
        require(driver.script("return document.querySelector('[data-notebook-daily]').textContent.includes(arguments[0])", [DAILY_NOTE]),
                "saved AI reflection missing from notebook")
        if displayed_day == day:
            wait_for_value(driver, """
                const panel = document.querySelector('[data-notebook-daily]');
                const other = [...panel.querySelectorAll('details')];
                return Boolean(panel.querySelector(':scope > [data-daily-finding="reading"] .daily-chart')
                    && other.length === 2 && other.every(item => !item.open));
            """, label="daily reading comparison with listening and writing folded")
            driver.script("document.querySelector('[data-notebook-daily] summary').click(); return true")
            wait_for_value(driver, "return Boolean(document.querySelector('[data-notebook-daily] details[open]'))")
        else:
            require(driver.script("return !document.querySelector('[data-notebook-daily] .daily-chart')"),
                    "sparse daily journal rendered a comparison chart")
        driver.script("document.querySelector('[data-notebook-sheet] button').click(); return true")
        wait_for_value(driver, "return !document.querySelector('[data-notebook-sheet]')")


def model_calls(provider) -> int:
    """Provider requests that the Daily pass could have made. The weekly pass is
    a separate, weekend-only model call (weekly_window_due), so it is excluded."""
    return sum(1 for body in provider.requests if not is_weekly_request(body))


def daily_receipts(app_data: Path, day: str, today: str):
    """The automatic daily pass publishes facts and optional commentary: one `daily_journal`
    job closed against exactly one journal version. No dream run, no candidate,
    no `daily_dream` job and no model audit row may exist for it."""
    with closing(database_connection(app_data)) as conn:
        conn.execute("BEGIN")
        jobs = conn.execute("SELECT * FROM background_jobs WHERE user_id='local' AND dedupe_key=? ORDER BY job_kind",
                            (f"daily_journal:local:{day}",)).fetchall()
        today_jobs = conn.execute("SELECT COUNT(*) FROM background_jobs WHERE dedupe_key LIKE ?",
                                  (f"%:local:{today}",)).fetchone()[0]
        require(today_jobs == 0, "automatic Daily enqueued an open local day")
        require(conn.execute("SELECT COUNT(*) FROM background_jobs WHERE job_kind='daily_dream'").fetchone()[0] == 0,
                "automatic Daily enqueued a daily_dream job")
        if len(jobs) != 1 or jobs[0]["status"] != "completed":
            return None
        job = jobs[0]
        binding = json.loads(job["checkpoint_json"])
        # Scope to the journal this job is bound to. On a weekend the weekly pass
        # may anchor its own journal version on the same day (its failure receipt
        # needs one); that row is not the daily pass and is not counted here.
        journals = conn.execute("SELECT * FROM daily_journals WHERE user_id='local' AND journal_date=? AND id=?",
                                (day, binding.get("journalId"))).fetchall()
        require(len(journals) == 1, "Daily journal missing or duplicated")
        journal = journals[0]
        facts = json.loads(journal["facts_json"])
        require(facts["attemptsCount"] == 3, "Daily journal did not read the three-subject fixture")
        findings = facts["dailyReview"]["findings"]
        require(findings[0]["activity"] == "reading" and findings[0]["route"] == "previous"
                and {item["activity"] for item in findings} == {"reading", "listening", "writing"},
                "Daily journal did not persist the selected three-subject findings")
        expected = {"jobId": job["id"], "day": day, "userId": "local",
                    "journalId": journal["id"], "sourceHash": journal["source_hash"]}
        require(all(binding.get(k) == v for k, v in expected.items()) and binding.get("workerId"), "Daily checkpoint binding mismatch")
        require("dreamRunId" not in binding, "Daily checkpoint carries a dream run")
        # The weekly pass may legitimately run on a weekend in the same app
        # session (its runs carry a "weekly:" marker); the daily job may not.
        require(conn.execute("SELECT COUNT(*) FROM dream_runs WHERE input_hash IS NULL OR input_hash NOT LIKE 'weekly:%'").fetchone()[0] == 0,
                "automatic Daily wrote dream_runs")
        require(conn.execute("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='dream_candidates'").fetchone()[0] == 0,
                "dream_candidates survived migration 0033")
        require(conn.execute("SELECT COUNT(*) FROM agent_runs WHERE model='daily-dream-v1'").fetchone()[0] == 0,
                "automatic Daily wrote a model audit row")
        return {"jobIds": [job["id"]], "journalId": journal["id"], "journalSourceHash": journal["source_hash"],
                "checkpoints": {job["job_kind"]: binding},
                "counts": {table: conn.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
                           for table in ("background_jobs",)}
                | {"daily_journals": conn.execute("SELECT COUNT(*) FROM daily_journals WHERE id=?",
                                                  (journal["id"],)).fetchone()[0]}
                | {"dream_runs": conn.execute(
                    "SELECT COUNT(*) FROM dream_runs WHERE input_hash IS NULL OR input_hash NOT LIKE 'weekly:%'").fetchone()[0]}}


def wait_daily_receipts(app_data: Path, day: str, today: str, timeout_seconds: int = 120):
    deadline = time.monotonic() + timeout_seconds
    while time.monotonic() < deadline:
        receipts = daily_receipts(app_data, day, today)
        if receipts:
            return receipts
        time.sleep(0.25)
    with closing(database_connection(app_data)) as conn:
        diagnostic = {
            "jobs": [dict(row) for row in conn.execute(
                "SELECT job_kind,status,attempts,max_attempts,last_error,checkpoint_json "
                "FROM background_jobs WHERE user_id='local' AND dedupe_key=? ORDER BY job_kind",
                (f"daily_journal:local:{day}",),
            )],
            "journals": [dict(row) for row in conn.execute(
                "SELECT id,source_hash FROM daily_journals WHERE user_id='local' AND journal_date=?", (day,)
            )],
        }
    raise RuntimeError(f"automatic Daily incomplete after {timeout_seconds}s: {json.dumps(diagnostic, ensure_ascii=False)}")


SCORED_READING_OBSERVATIONS = (
    "SELECT COUNT(*) FROM learner_observations WHERE user_id='local' "
    "AND projector_key='learning_observation_v1' AND projector_version=3 "
    "AND observation_type='reading.question.outcome' AND polarity IS NOT NULL "
    "AND julianday(observed_at)>julianday(?) AND julianday(observed_at)<=julianday(?)")


def weekly_probe_candidates(conn: sqlite3.Connection, kinds_by_asset: dict[str, set[str]]) -> dict[str, set[str]]:
    # The preceding randomized suites may have submitted either of the first
    # two matching passages. A novel_item probe cannot use a repeated attempt.
    seen = {row[0] for row in conn.execute("SELECT DISTINCT asset_id FROM attempts WHERE submitted_at IS NOT NULL")}
    return {key: kinds for key, kinds in kinds_by_asset.items() if key not in seen}


def ensure_weekly_evidence(driver: Driver, app_data: Path, asset_ids: list[str], weekly_now: str) -> int:
    """Seed actual answers, then assert the weekly projector's scored evidence.

    The week must hold a question type missed in two different assets: that is
    the cross-asset evidence a Soul edit can cite. The chosen kind is answered
    wrong in both selected assets (a non-empty answer is a real negative skill
    signal), while every other question is answered correctly. Extra assets are
    answered correctly only when the window still holds too few scored
    outcomes. Blank answers count as exam mistakes but carry no skill signal.
    This isolated database has no prior weekly run, so its window looks back 28
    days.
    """
    end = datetime.fromisoformat(weekly_now)
    bounds = ((end - timedelta(days=28)).isoformat(), end.isoformat())

    def count() -> int:
        invoke_data(driver, "weekly_report_current", {})  # refresh the observation projection
        with closing(database_connection(app_data)) as conn:
            return conn.execute(SCORED_READING_OBSERVATIONS, bounds).fetchone()[0]

    payloads: list[tuple[str, dict]] = []
    kinds_by_asset: dict[str, set[str]] = {}
    for asset_id in dict.fromkeys(asset_ids):
        canonical = invoke_data(driver, "reading_get_asset_payload", {"assetId": asset_id})
        payload = canonical.get("payload") if isinstance(canonical, dict) else None
        require(isinstance(payload, dict), f"weekly evidence asset payload is invalid: {asset_id}")
        answers = payload.get("answerKey")
        require(isinstance(answers, dict) and bool(answers), f"weekly evidence asset has no answer key: {asset_id}")
        kinds = question_kinds(payload)
        require(bool(kinds), f"weekly evidence asset has no question kinds: {asset_id}")
        payloads.append((asset_id, payload))
        kinds_by_asset[asset_id] = set(kinds)

    with closing(database_connection(app_data)) as conn:
        candidates = weekly_probe_candidates(conn, kinds_by_asset)
    kind = choose_shared_kind(candidates)
    require(kind is not None, "weekly evidence requires two unseen assets sharing a question kind")
    selected = [(asset_id, payload) for asset_id, payload in payloads
                if kind in candidates.get(asset_id, ())][:2]
    require(len(selected) == 2, f"weekly evidence kind {kind!r} is present in fewer than two assets")

    def submit(index: int, asset_id: str, answers: dict) -> None:
        invoke_data(driver, "reading_submit_attempt", {"cmd": {
            "attemptId": f"packaged-weekly-attempt-{index}", "assetId": asset_id, "answers": answers,
            "markedQuestions": [], "questionTimeline": [], "idempotencyKey": f"packaged-weekly-submit-{index}"}})

    # Isolate verification from ranking. Give today's checklist one
    # known probe, then use the normal submit command and weekly worker.
    skill = {"true_false_not_given": "tfng", "yes_no_not_given": "yng"}.get(kind, kind)
    probe = {"skillKey": f"reading.{skill}", "probeKind": "novel_item", "avoidAssetIds": []}
    with closing(database_connection(app_data, writable=True)) as conn:
        conn.execute(
            "INSERT INTO checklist_tasks(id,list_id,title,due_date,estimated_minutes,origin,skill_probe,why_text,armed_at,created_at,updated_at) "
            "VALUES('weekly-probe','reading','',?,15,'rule',?,'private-fixture-title',?3,?3,?3)",
            (date.today().isoformat(), json.dumps(probe), datetime.now(timezone.utc).isoformat()))
        conn.commit()

    submitted = 0
    for asset_id, payload in selected:
        answers = weekly_attempt_answers(payload, kind)
        wrong = weekly_wrong_question_ids(payload, kind)
        require(bool(wrong) and any(question_id in answers for question_id in wrong),
                f"weekly evidence asset has no answer-key question of kind {kind!r}: {asset_id}")
        submit(submitted, asset_id, answers)
        submitted += 1

    scored = count()
    if scored < WEEKLY_MIN_OBSERVATIONS:
        attempted = {asset_id for asset_id, _ in selected}
        for asset_id, payload in payloads:
            if asset_id in attempted:
                continue
            submit(submitted, asset_id, payload["answerKey"])
            submitted += 1
            scored = count()
            if scored >= WEEKLY_MIN_OBSERVATIONS:
                break
    scored = count()
    require(scored >= WEEKLY_MIN_OBSERVATIONS, f"weekly window holds only {scored} scored outcomes")
    return scored


def final_weekly_run(rows: list[dict]) -> dict | None:
    """The first completed v3 final report with a narrative body."""
    for row in rows:
        if row.get("status") != "completed" or not row.get("digest_json"):
            continue
        try:
            digest = json.loads(row["digest_json"])
        except (TypeError, json.JSONDecodeError):
            continue
        narrative = digest.get("narrative") if isinstance(digest, dict) else None
        body = narrative.get("body") if isinstance(narrative, dict) else None
        if (digest.get("schemaVersion") != 3 or digest.get("state") != "final"
                or not isinstance(narrative, dict)
                or not isinstance(body, list)
                or not any(isinstance(paragraph, str) and paragraph.strip() for paragraph in body)):
            continue
        facts = digest.get("facts")
        display_title = digest.get("displayTitle")
        if not isinstance(facts, dict) or not isinstance(display_title, str) or not display_title.strip():
            continue
        return {"runId": row["id"], "inputHash": row["input_hash"],
                "displayTitle": display_title, "facts": facts, "narrativeBody": body}
    return None


def wait_weekly_run(app_data: Path, timeout_seconds: int = 180) -> dict:
    deadline = time.monotonic() + timeout_seconds
    rows: list[dict] = []
    while time.monotonic() < deadline:
        with closing(database_connection(app_data)) as conn:
            rows = [dict(row) for row in conn.execute(
                "SELECT r.id, r.status, r.input_hash, d.digest_json FROM dream_runs r "
                "LEFT JOIN weekly_digests d ON d.run_id = r.id "
                "WHERE r.input_hash LIKE 'weekly:%' ORDER BY r.id")]
        final = final_weekly_run(rows)
        if final:
            return final
        time.sleep(0.5)
    raise RuntimeError(f"weekly run incomplete after {timeout_seconds}s: {json.dumps(rows, ensure_ascii=False)[:2000]}")


def check_notebook_week(driver: Driver, weekly_run: dict) -> dict:
    """Open the v3 final week, verify its prose/data/citation, then undo the Soul edit."""
    title = weekly_run["displayTitle"]
    driver.script("location.hash = '#/'; return true")
    wait_for_value(driver, "return location.hash === '#/' && !document.querySelector('[data-notebook]')")
    driver.script("location.hash = '#/notebook'; return true")
    window = wait_for_value(driver, f"""
        const card = Array.from(document.querySelectorAll('[data-notebook-week]')).find((entry) =>
          entry.textContent.includes({json.dumps(title)}));
        if (!card) return null;
        card.click();
        return card.getAttribute('data-notebook-week');
    """, 30, label="weekly report card")
    wait_for_value(driver, """
        const sheet = document.querySelector('[data-notebook-sheet]');
        return Boolean(sheet && sheet.querySelector('[data-weekly-detail][data-week-state="final"]'));
    """, 30, label="final weekly report sheet")

    facts = weekly_run["facts"]
    require(isinstance(facts, dict) and "volume.reading" in facts,
            "final weekly run has no volume.reading fact")
    rendered_volume = fact_display(facts["volume.reading"])
    observed = wait_for_value(driver, """
        const sheet = document.querySelector('[data-notebook-sheet]');
        const detail = sheet && sheet.querySelector('[data-weekly-detail][data-week-state="final"]');
        if (!detail) return null;
        const data = detail.querySelector('[data-weekly-data]');
        return {
          text: sheet.textContent || '',
          paragraphs: detail.querySelectorAll('.weekly-paragraph').length,
          blocks: data ? data.querySelectorAll('[data-week-block]').length : 0,
          charts: data ? data.querySelectorAll('svg[role="img"]').length : 0,
        };
    """, 30, label="weekly report content")
    require(observed["paragraphs"] >= 1, f"final weekly report has no prose: {observed}")
    require(rendered_volume in observed["text"],
            f"volume.reading rendered as {rendered_volume!r} is absent from the weekly sheet")
    require("{{f:" not in observed["text"] and "}}" not in observed["text"],
            f"weekly sheet leaked a fact placeholder: {observed['text'][:400]}")
    require(observed["blocks"] >= 2, f"weekly data appendix has only {observed['blocks']} blocks")
    require(observed["charts"] >= 1, "weekly data appendix has no chart")

    wait_for_value(driver, """
        const citation = document.querySelector('[data-notebook-sheet] .weekly-citation');
        if (!citation) return false;
        citation.click();
        return true;
    """, 30, label="weekly citation")
    citation = wait_for_value(driver, """
        const source = document.querySelector('[data-notebook-sheet] .weekly-source');
        return source ? source.textContent.trim() : null;
    """, 15, label="weekly citation source")
    require("依据" in citation, f"weekly citation source is not labelled: {citation}")
    # The next step closes the report and navigates to Settings for the undo check.
    wait_for_value(driver, """
        return !document.documentElement.hasAttribute('data-route-motion')
            && Boolean(document.querySelector('[data-notebook-sheet] [data-weekly-detail][data-week-state="final"]'));
    """, 15, label="weekly report ready for screenshot")
    driver.screenshot(NOTEBOOK_WEEKLY_SCREENSHOT)
    driver.script("""
        const close = document.querySelector('[data-notebook-sheet] .notebook-sheet__close');
        if (close) close.click();
        return true;
    """)
    wait_for_value(driver, "return !document.querySelector('[data-notebook-sheet]')", 15,
                   label="weekly sheet close")

    driver.script("location.hash = '#/settings'; return true")
    notes = wait_for_value(driver, """
        const notes = document.querySelector('[data-soul-settings] [data-soul-companion-notes]');
        return notes ? notes.textContent.trim() : null;
    """, 30, label="Soul companion notes")
    require("先看错题，再开始新的练习。" in notes, f"Soul companion note is missing: {notes}")
    wait_for_value(driver, """
        const openBtn = document.querySelector('[data-soul-settings] [data-soul-history-open]');
        if (!openBtn) return false;
        openBtn.click();
        return true;
    """, 30, label="Soul history dialog button")
    wait_for_value(driver, f"""
        const button = Array.from(document.querySelectorAll('[data-soul-settings] button')).find((entry) =>
          entry.textContent.trim() === {json.dumps("撤销这次修改")});
        if (!button) return false;
        button.click();
        return true;
    """, 30, label="Soul undo button")
    notice = wait_for_value(driver, """
        const notice = document.querySelector('[data-soul-settings] [data-soul-notice]');
        return notice ? notice.textContent.trim() : null;
    """, 30, label="Soul undo notice")
    require("已撤销这次修改。" in notice, f"Soul undo was not confirmed: {notice}")
    wait_for_value(driver,
                   "return !document.querySelector('[data-soul-settings] [data-soul-companion-notes]')",
                   30, label="Soul companion notes removed")

    return {"window": window, "displayTitle": title, "paragraphs": observed["paragraphs"],
            "blocks": observed["blocks"], "charts": observed["charts"], "citation": citation,
            "factValue": rendered_volume, "soulNotes": notes, "soulUndo": notice}


def stage_test_runtime(app: Path, resource_overrides: dict[str, Path] | None = None) -> tuple[tempfile.TemporaryDirectory[str], Path, dict]:
    """Copy the built host, its externalBin and every declared resource.

    `resource_overrides` swaps the source directory for a declared resource
    target (e.g. `{"listening": LISTENING_FIXTURE}`). It goes through the same
    copytree as the shipped packs, so bytes stay byte-identical and the
    manifest's sha256 still matches.
    """
    config_path = ROOT / "src-tauri/tauri.conf.json"
    config = json.loads(config_path.read_text(encoding="utf-8"))
    resources = ((config.get("bundle") or {}).get("resources") or {})
    if not isinstance(resources, dict) or not resources:
        raise RuntimeError("tauri.conf.json does not declare packaged runtime resources")
    overrides = {str(name): Path(path).resolve() for name, path in (resource_overrides or {}).items()}
    undeclared = sorted(set(overrides) - {str(target) for target in resources.values()})
    require(not undeclared, f"resource overrides target an undeclared resource: {undeclared}")
    external_bins = ((config.get("bundle") or {}).get("externalBin") or [])
    require(isinstance(external_bins, list) and len(external_bins) == 1,
            "packaged runtime requires one declared externalBin")
    base = (config_path.parent / external_bins[0]).resolve()
    manifests = list(base.parent.glob(base.name + "-*.sha256"))
    require(len(manifests) == 1, "expected one target-specific externalBin SHA-256 manifest")
    manifest = manifests[0]
    target = manifest.name[len(base.name) + 1:-len(".sha256")]
    source_manifest = base.with_name(f"{base.name}-{target}.source-fingerprint")
    require(source_manifest.is_file(), "frozen runtime source fingerprint is missing")
    source_fingerprint = runtime_source_fingerprint()
    require(source_manifest.read_text(encoding="ascii").strip() == source_fingerprint,
            "frozen runtime source fingerprint differs from current Python inputs")
    source_sidecar = base.with_name(f"{base.name}-{target}{'.exe' if os.name == 'nt' else ''}")
    expected_hash = manifest.read_text(encoding="ascii").strip().lower()
    require(len(expected_hash) == 64 and all(char in "0123456789abcdef" for char in expected_hash),
            "externalBin SHA-256 manifest is invalid")
    require(source_sidecar.is_file() and sha256_file(source_sidecar) == expected_hash,
            "externalBin is missing or differs from its SHA-256 manifest")

    # A throwaway staging tree. A still-running sidecar can hold its own .exe on
    # Windows, so a failed cleanup must never turn a finished run into a crash.
    temporary = tempfile.TemporaryDirectory(prefix="ielts-tauri-e2e-", ignore_cleanup_errors=True)
    runtime_root = Path(temporary.name).resolve()
    runtime_app = runtime_root / app.name
    try:
        shutil.copy2(app, runtime_app)
        runtime_sidecar = runtime_root / (base.name + (".exe" if os.name == "nt" else ""))
        shutil.copy2(source_sidecar, runtime_sidecar)
        require(runtime_sidecar.is_file() and sha256_file(runtime_sidecar) == expected_hash,
                "staged externalBin SHA-256 mismatch")
        for source_name, target_name in resources.items():
            override = overrides.get(str(target_name))
            source = override if override is not None else (config_path.parent / str(source_name)).resolve()
            destination = (runtime_root / str(target_name)).resolve()
            if destination != runtime_root and runtime_root not in destination.parents:
                raise RuntimeError(f"Tauri resource target escapes runtime directory: {target_name}")
            if source.is_dir():
                shutil.copytree(source, destination)
            elif source.is_file():
                destination.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(source, destination)
            else:
                raise RuntimeError(f"Tauri resource source is missing: {source}")
        verified = subprocess.run([str(runtime_app), "--verify-sidecar"], capture_output=True,
                                  text=True, timeout=30, check=False)
        require(verified.returncode == 0,
                f"staged host/externalBin identity mismatch: {(verified.stdout + verified.stderr)[-1000:]}")
    except Exception:
        temporary.cleanup()
        raise
    return temporary, runtime_app, {"path": str(runtime_sidecar), "sha256": expected_hash,
                                    "manifest": str(manifest), "target": target, "hostVerified": True,
                                    "sourceFingerprint": source_fingerprint}


def wait_for_reading_view(driver: Driver, timeout_seconds: int = 30):
    deadline = time.time() + timeout_seconds
    last = None
    while time.time() < deadline:
        last = driver.script("""
            const error = document.querySelector('.inline-message-error');
            const workspace = document.querySelector('[data-practice-reading-page]');
            return {
              ready: !!workspace && workspace.textContent.trim().length > 0,
              error: error ? error.textContent.trim() : '',
              hash: location.hash
            };
        """)
        if isinstance(last, dict) and last.get("error"):
            raise RuntimeError(f"Reading view failed: {last}")
        if isinstance(last, dict) and last.get("ready"):
            return last
        time.sleep(0.1)
    raise RuntimeError(f"Reading view did not become ready: {last}")


def check_notes_dialog(driver: Driver) -> None:
    driver.script("""
        const button = document.querySelector('#notes-drawer-btn');
        button.focus();
        button.click();
        return true;
    """)
    wait_for_value(driver, """
        return document.querySelector('#reading-note-drawer')?.getAttribute('aria-hidden') === 'false';
    """, label="notes drawer open")
    driver.script("""
        const button = document.querySelector('#reading-note-drawer .reading-note-outline-add');
        button.focus();
        button.click();
        return true;
    """)
    wait_for_value(driver, """
        const editor = document.querySelector('#reading-note-editor');
        return editor?.getAttribute('aria-hidden') === 'false'
          && getComputedStyle(editor).display !== 'none'
          && document.activeElement === editor.querySelector('textarea');
    """, label="notes editor initial focus")
    for shift, control in ((False, 'button'), (False, 'textarea'), (True, 'button'), (True, 'textarea')):
        trapped = driver.script("""
            document.activeElement.dispatchEvent(new KeyboardEvent('keydown', {
              key: 'Tab', shiftKey: arguments[0], bubbles: true, cancelable: true
            }));
            return document.activeElement === document.querySelector('#reading-note-editor ' + arguments[1]);
        """, [shift, control])
        require(trapped, f"notes dialog did not trap {'Shift+Tab' if shift else 'Tab'} on {control}")
    driver.script("""
        document.activeElement.dispatchEvent(new KeyboardEvent('keydown', {
          key: 'Escape', bubbles: true, cancelable: true
        }));
        return true;
    """)
    wait_for_value(driver, """
        const editor = document.querySelector('#reading-note-editor');
        return editor?.getAttribute('aria-hidden') === 'true'
          && getComputedStyle(editor).display === 'none'
          && document.activeElement === document.querySelector('#reading-note-drawer .reading-note-outline-add');
    """, label="notes editor close and focus restoration")
    driver.script("""
        const button = document.querySelector('#notes-drawer-btn');
        button.focus();
        button.click();
        return true;
    """)
    wait_for_value(driver, """
        const drawer = document.querySelector('#reading-note-drawer');
        return drawer?.getAttribute('aria-hidden') === 'true'
          && Array.from(drawer.querySelectorAll('button')).every(button => button.tabIndex === -1);
    """, label="closed notes drawer excluded from Tab order")
def listening_fixture() -> dict:
    """The staged fixture pack: its manifest entry plus the exam it declares."""
    manifest = json.loads((LISTENING_FIXTURE / "manifest.json").read_text(encoding="utf-8"))
    require(isinstance(manifest.get("assets"), list) and len(manifest["assets"]) == 1,
            "listening fixture must declare exactly one exam")
    entry = manifest["assets"][0]
    require(sha256_file(LISTENING_FIXTURE / entry["file"]) == entry["sha256"],
            "listening fixture exam bytes do not match the manifest sha256")
    exam = json.loads((LISTENING_FIXTURE / entry["file"]).read_text(encoding="utf-8"))
    require(exam.get("examId") == entry["id"], "listening fixture manifest and exam disagree")
    return {"entry": entry, "exam": exam}


def listening_question_kinds(exam: dict) -> dict[str, str]:
    """questionId -> declared kind, straight from the fixture's groups."""
    return {question_id: group["kind"]
            for group in exam["questionGroups"] for question_id in group["questionIds"]}


def listening_sections(exam: dict) -> dict[str, int]:
    """questionId -> declared section, straight from the fixture's groups."""
    return {question_id: int(group["section"])
            for group in exam["questionGroups"] for question_id in group["questionIds"]}


def listening_answer_marks(exam: dict, question_id: str) -> float:
    """What one question is worth, mirroring crates/ielts-db/src/reading/scoring.rs:
    only a multiple-answer (`multi_choice`, checkbox) key weighs more than one
    mark; a list anywhere else is a set of alternatives for a single mark."""
    key = exam["answerKey"][question_id]
    kind = listening_question_kinds(exam)[question_id]
    return float(len(key)) if kind == "multi_choice" and isinstance(key, list) else 1.0


def listening_total_marks(exam: dict) -> float:
    """The exam's mark total: the sum of what each question is worth."""
    return sum(listening_answer_marks(exam, question_id) for question_id in exam["questionOrder"])


def stage_listening_parts(pack: Path) -> list[str]:
    """Split the existing fixture only in the disposable runtime, before pack seeding."""
    exam = listening_fixture()["exam"]
    manifest = pack / "manifest.json"
    index = json.loads(manifest.read_text(encoding="utf-8"))
    # The single-paper probe has only two samples. Use a playable recording so
    # the WebView can exercise the one-play restriction through the ended event.
    with wave.open(str(pack / "audio/suite.wav"), "wb") as audio:
        audio.setparams((1, 2, 8000, 0, "NONE", "not compressed"))
        audio.writeframes(bytes(16000))
    ids = []
    for group in exam["questionGroups"]:
        part = group["section"]
        asset_id = f"e2e-listening-p{part}"
        ids.append(asset_id)
        questions = group["questionIds"]
        paper = {
            "schemaVersion": 1, "examId": asset_id, "questionGroups": [group],
            "questionOrder": questions, "questionCount": len(questions),
            "meta": {**exam["meta"], "title": asset_id, "category": f"P{part}",
                     "audio": "audio/suite.wav", "durationSeconds": 1},
        }
        for key in ("interactionModel", "answerKey", "questionDisplayMap"):
            paper[key] = {q: exam[key][q] for q in questions if q in exam[key]}
        path = pack / f"{asset_id}.json"
        path.write_text(json.dumps(paper), encoding="utf-8")
        index["assets"].append({"id": asset_id, "file": path.name, "sha256": sha256_file(path)})
    manifest.write_text(json.dumps(index), encoding="utf-8")
    return ids


def check_listening_suite(driver: Driver, ids: list[str]) -> dict:
    """Exercise the shared IPC and real exam UI using only local listening assets."""
    prepared = invoke_data(driver, "suite_prepare", {"cmd": {
        "sequence": [{"assetId": asset_id} for asset_id in ids],
        "frequencyScope": "all", "sourceScope": "all"}})
    session = invoke_data(driver, "suite_start", {"cmd": {
        "flowMode": "simulation", "frequencyScope": "all", "sourceScope": "all",
        "selectionMode": "custom", "sequence": prepared["sequence"],
        "fingerprints": {p["assetId"]: p["fingerprint"] for p in prepared["passages"]},
        "idempotencyKey": str(uuid.uuid4())}})
    suite_id = session["sessionId"]
    require(session["activity"] == "listening" and session["timer"]["limitSeconds"] == 1920,
            "listening simulation did not start with 32 minutes")
    driver.script("location.hash = arguments[0]", [f"#/listening/{ids[0]}?suiteSessionId={suite_id}&suiteStart=1"])

    def ready(part):
        wait_for_value(driver, """
            return document.querySelectorAll('.listening-section-nav__item')[arguments[0]]?.ariaPressed === 'true'
                && !!document.querySelector('[data-suite-mode] #submit-btn:enabled')
                && !!document.querySelector('[data-listening-play-once]')
                && !!document.querySelector('.listening-audio__seek:disabled');
        """, args=[part - 1], label=f"listening simulation P{part}")

    ready(1)
    require(driver.script("""
        const arrows = document.querySelector('#floating-passage-nav').getBoundingClientRect();
        const footer = document.querySelector('[data-unified-practice-nav]').getBoundingClientRect();
        return arrows.height > 0 && arrows.bottom <= footer.top;
    """), "listening part navigation overlaps the submit controls")
    wait_for_value(driver, "return !!document.querySelector('.listening-audio__play:enabled')", label="local audio")
    driver.script("document.querySelector('.listening-audio__play').click()")
    wait_for_value(driver, """return document.querySelector('[data-listening-audio] audio')?.ended
        && !!document.querySelector('.listening-audio__play:disabled')""", label="single playback ended")
    for question, answer in (("q1", "waterproof"), ("q2", "cotton")):
        require(fill_native_answer(driver, question, answer).get("value") == answer, f"cannot answer {question}")
    driver.script("document.querySelector('[data-question-id=q1] .q-item').focus()")
    wait_for_value(driver, "return !!document.querySelector('[data-question-id=q1] [data-question-flag]')")
    driver.script("document.querySelector('[data-question-id=q1] [data-question-flag]').click()")
    select_listening_section(driver, 2)
    ready(2)
    checkpoint = invoke_data(driver, "suite_get", {"suiteId": suite_id})
    position = checkpoint["workflow"]["passages"][0]["position"]
    require(position["audioPositionMs"] >= 990, f"audio checkpoint lost: {position}")
    select_listening_section(driver, 1)
    ready(1)
    wait_for_value(driver, """return document.querySelector('#question-groups input[name=q1]')?.value === 'waterproof'
        && !!document.querySelector('[data-question-id=q1] .q-item.is-marked')
        && !!document.querySelector('.listening-audio__play:disabled')
        && document.querySelector('[data-listening-audio] audio')?.readyState >= 1""",
        label="restored answer, flag and completed recording")
    driver.screenshot(REPORT.parent / "suite-listening-simulation.png")
    for part, kind, answers in (
        (2, "radio", [("q3", "B")]), (3, "checkbox", [("q4", "A"), ("q4", "C")]),
        (4, "radio", [("q5", "B"), ("q6", "A")]),
    ):
        select_listening_section(driver, part)
        ready(part)
        for question, answer in answers:
            require(click_native_control(driver, question, kind, answer).get("checked"),
                    f"cannot select {question} {answer}")
    driver.script("document.querySelector('#submit-btn').click()")
    wait_for_value(driver, """return document.querySelectorAll('[data-listening-suite-scores] [data-suite-review-part]').length === 4
        && !!document.querySelector('[data-listening-review] [data-review-question-id=q1]')""",
        label="merged listening review")
    completed = invoke_data(driver, "suite_get", {"suiteId": suite_id})
    score = completed["aggregate"]
    require(completed["status"] == "completed" and score["submittedPassages"] == 4
            and score["correct"] == 4 and score["totalQuestions"] == 7, f"listening suite result: {score}")
    driver.script("""document.querySelector('[data-suite-review-part="3"]').click()""")
    wait_for_value(driver, "return !!document.querySelector('[data-listening-review] [data-review-question-id=q6]')",
                   label="listening P4 review")
    require(driver.script("""
        const buttons = document.querySelectorAll('.listening-section-nav__item');
        return buttons.length === 1 && buttons[0].querySelector('.part-nav-name').textContent.trim() === 'Part 4'
            && document.querySelector('[data-suite-review-part="3"]').textContent.includes('P4 · 0/2');
    """), "merged review lost the active section number or showed empty parts")
    driver.screenshot(REPORT.parent / "suite-listening-review.png")
    rows = invoke_data(driver, "list_history", {"query": {"activity": "listening", "offset": 0, "limit": 200}})["items"]
    require(sum(item["id"] == suite_id for item in rows) == 1
            and not any(item.get("suiteId") == suite_id and item["id"] != suite_id for item in rows),
            "listening suite history missing or duplicated")
    return {"sessionId": suite_id, "score": score, "firstPartPosition": position}


def wait_for_listening_view(driver: Driver, marker: str, timeout_seconds: int = 30):
    """Wait for the listening page marker; a page-level error fails immediately."""
    deadline = time.time() + timeout_seconds
    last = None
    while time.time() < deadline:
        last = driver.script("""
            const page = document.querySelector('[data-listening-practice]');
            const failure = document.querySelector('[data-listening-practice] [role=alert]');
            return {
              ready: Boolean(page && page.querySelector(arguments[0])),
              error: failure ? failure.textContent.trim() : '',
              hash: location.hash
            };
        """, [marker])
        if isinstance(last, dict) and last.get("error"):
            raise RuntimeError(f"Listening view failed: {last}")
        if isinstance(last, dict) and last.get("ready"):
            return last
        time.sleep(0.1)
    raise RuntimeError(f"Listening view did not become ready: {last}")


def fill_native_answer(driver: Driver, question_id: str, value: str) -> dict:
    """Type one answer into the rendered native control, the way a learner does.

    The answer store only moves on a real DOM event (the same controls and
    handler the reading page uses), so this check cannot pass by writing the
    store directly. A disabled or read-only control would swallow a scripted
    write while no learner could use it, so its real state is reported back and
    asserted by the caller.
    """
    return driver.script(r"""
        const input = document.querySelector('#question-groups input[type="text"][name="' + arguments[0] + '"]')
          || document.querySelector('#question-groups textarea[name="' + arguments[0] + '"]')
          || document.querySelector('#question-groups input[name="' + arguments[0] + '"]');
        if (!input) return {found: false};
        if (input.disabled || input.readOnly) {
          return {found: true, blocked: true, disabled: input.disabled, readOnly: input.readOnly};
        }
        input.focus();
        input.value = arguments[1];
        input.dispatchEvent(new Event('input', {bubbles: true}));
        input.dispatchEvent(new Event('change', {bubbles: true}));
        return {found: true, name: input.name, value: input.value};
    """, [question_id, value])


def click_native_control(driver: Driver, question_id: str, control_type: str, value: str) -> dict:
    """Tick one radio or checkbox with a real click.

    `single_choice`, `multi_choice` and `matching` are answered by clicking a
    rendered input; the page learns the answer only from the input/change
    events those controls fire. Typing into a text box proves none of that.
    """
    return driver.script(r"""
        const selector = '#question-groups input[type="' + arguments[1] + '"][name="' + arguments[0] + '"]';
        const input = Array.from(document.querySelectorAll(selector))
          .find((node) => String(node.value || '').trim() === arguments[2]);
        if (!input) {
          return {found: false, options: Array.from(document.querySelectorAll(selector))
            .map((node) => String(node.value || '').trim())};
        }
        if (input.disabled) return {found: true, blocked: true, disabled: true};
        input.click();
        return {found: true, name: input.name, value: input.value,
                checked: input.checked === true, type: input.type};
    """, [question_id, control_type, value])


def select_listening_section(driver: Driver, section: int) -> dict:
    """Open one section the way a learner does, through the section nav."""
    return driver.script(r"""
        const buttons = Array.from(document.querySelectorAll('.listening-section-nav__item'));
        const button = buttons[arguments[0] - 1];
        if (!button) return {found: false, count: buttons.length};
        if (button.disabled) return {found: true, blocked: true};
        button.click();
        return {found: true, pressed: button.getAttribute('aria-pressed')};
    """, [section])


def wait_for_listening_progress(driver: Driver, answered: int, total: int) -> str:
    """The footer counter must show exactly this many answered questions."""
    expected = f"已作答 {answered} / {total} 题"
    return wait_for_value(driver, r"""
        const node = document.querySelector('.listening-practice__progress');
        if (!node) return null;
        const text = node.textContent.replace(/\s+/g, ' ').trim();
        return text === arguments[0] ? text : null;
    """, 15, label="listening answered counter", args=[expected])


def check_listening_ipc(driver: Driver) -> dict:
    """listening_list_assets / payload / audio through the real command bridge."""
    exam = listening_fixture()["exam"]
    exam_id = exam["examId"]
    listing = driver.script("return window.__TAURI_INTERNALS__.invoke('listening_list_assets')")
    require(isinstance(listing, dict) and listing.get("ok") is True, f"listening_list_assets failed: {listing}")
    assets = listing.get("data")
    require(isinstance(assets, list) and bool(assets), f"listening_list_assets returned no assets: {listing}")
    require(all(isinstance(entry, dict) and entry.get("activity") == "listening" for entry in assets),
            f"listening_list_assets returned a non-listening asset: {assets}")
    indexed = {str(entry.get("id")) for entry in assets}
    require(exam_id in indexed, f"staged listening fixture {exam_id} is not indexed: {sorted(indexed)}")
    payload = driver.script(
        "return window.__TAURI_INTERNALS__.invoke('listening_get_asset_payload', {assetId: arguments[0]})",
        [exam_id])
    require(isinstance(payload, dict) and payload.get("ok") is True and isinstance(payload.get("data"), dict),
            f"listening_get_asset_payload failed for {exam_id}: {payload}")
    view = payload["data"]
    require(view.get("examId") == exam_id,
            f"listening payload lost the fixture examId: {view.get('examId')!r}")
    require(view.get("questionOrder") == exam["questionOrder"],
            f"listening payload questionOrder differs from the fixture: {view.get('questionOrder')!r}")
    require(view.get("answerKey") == exam["answerKey"],
            "listening payload answer key differs from the fixture")
    groups = view.get("questionGroups")
    require(isinstance(groups, list) and len(groups) == len(exam["questionGroups"]),
            f"listening payload questionGroups are incomplete: {groups}")
    expected_groups = [(group["groupId"], int(group["section"]), group["kind"], list(group["questionIds"]))
                       for group in exam["questionGroups"]]
    actual_groups = [(group.get("groupId"), int(group.get("section") or 0), group.get("kind"),
                      list(group.get("questionIds") or [])) for group in groups]
    require(actual_groups == expected_groups,
            f"listening payload questionGroups differ from the fixture: {actual_groups}")
    # The ielts-audio protocol streams the recording; a real <audio> element
    # proves the URL, CSP and range handling work end to end.
    audio_url = driver.script(
        "const url = window.__TAURI_INTERNALS__.convertFileSrc(arguments[0], 'ielts-audio');"
        "const el = new Audio(); window.__ieltsAudioProbe = {url, el};"
        "el.preload = 'metadata'; el.src = url; return url;",
        [exam_id])
    require(isinstance(audio_url, str) and "ielts-audio" in audio_url, f"unexpected listening audio URL: {audio_url!r}")
    deadline = time.time() + 15
    duration = 0
    while time.time() < deadline and not duration:
        duration = driver.script(
            "const el = window.__ieltsAudioProbe.el; return el.error ? -1 : (el.duration || 0);") or 0
        require(duration >= 0, "listening audio element reported a load error")
        if not duration: time.sleep(0.25)
    require(duration > 0, f"listening audio never reported a duration for {audio_url}")
    return {"assetId": exam_id, "assetCount": len(assets),
            "questionGroups": len(groups), "questions": len(view["questionOrder"]),
            "audioUrl": audio_url, "audioDuration": duration}


def wait_for_listening_control(driver: Driver, question_id: str, control_type: str,
                               timeout_seconds: int = 15) -> dict:
    """Wait for a section's rendered control; navigation renders it a tick later."""
    return wait_for_value(driver, r"""
        const input = document.querySelector(
          '#question-groups input[type="' + arguments[1] + '"][name="' + arguments[0] + '"]');
        return input ? {found: true, disabled: input.disabled === true, type: input.type} : null;
    """, timeout_seconds, label=f"listening {control_type} {question_id}",
        args=[question_id, control_type])


def wait_for_listening_draft(driver: Driver, asset_id: str, expected_answers: dict) -> dict:
    """Poll `listening_get_open_draft` until the latest autosave is complete.

    The page debounces draft saves, so the first reads after the final edit can
    still see an earlier snapshot: returning null keeps polling. Every returned
    row must already carry the learner's final answer and real effort numbers.
    """
    return wait_for_value(driver, r"""
        return window.__TAURI_INTERNALS__.invoke('listening_get_open_draft', {assetId: arguments[0]})
          .then((response) => {
            if (!response || response.ok !== true || !response.data) return null;
            const attempt = response.data;
            const rows = Array.isArray(attempt.answers) ? attempt.answers : [];
            if (rows.length !== Object.keys(arguments[1]).length) return null;
            const byId = {};
            rows.forEach((row) => { byId[row.questionId] = row; });
            const stored = Object.keys(arguments[1]).every(
              (questionId) => byId[questionId]
                && JSON.stringify(byId[questionId].answer) === JSON.stringify(arguments[1][questionId]));
            const tracked = rows.every(
              (row) => Number(row.visitCount) >= 1 && Number(row.elapsedMs) > 0);
            if (!stored || !tracked || Number(byId.q1?.changeCount) < 1) return null;
            return {attemptId: attempt.id, answers: rows.map((row) => ({
              questionId: row.questionId,
              answer: row.answer,
              changeCount: Number(row.changeCount),
              visitCount: Number(row.visitCount),
              elapsedMs: Number(row.elapsedMs),
              marked: row.marked === true
            }))};
          });
    """, 20, label="listening open draft", args=[asset_id, expected_answers])


def check_listening_highlights(driver: Driver):
    for button, color in (("btnHL", "rgb(99, 64, 70)"), ("btnHL", "rgb(187, 51, 159)"),
                          ("btnNote", "rgb(29, 53, 173)")):
        driver.script("""
            const lead = document.querySelector('#question-groups .listening-group__lead p')
            const node = lead.querySelector('.hl')?.firstChild || lead.firstChild
            const start = node.data.indexOf('booking form')
            const range = new Range()
            range.setStart(node, start)
            range.setEnd(node, start + 'booking form'.length)
            getSelection().removeAllRanges()
            getSelection().addRange(range)
            document.dispatchEvent(new Event('selectionchange'))
        """)
        wait_for_value(driver, "return !!document.querySelector('#selbar.is-open')")
        driver.script("document.getElementById(arguments[0]).click()", [button])
        wait_for_value(driver, """
            const marks = document.querySelectorAll('#question-groups .hl')
            return marks.length === 1 && marks[0].textContent === 'booking form' &&
                getComputedStyle(marks[0]).backgroundColor === arguments[0]
        """, args=[color], label=f"listening selection {color}")
    wait_for_value(driver, "return document.querySelector('#reading-note-editor textarea').value.includes('booking form')")
    driver.script("document.querySelector('#reading-note-editor .reading-note-close').click()")
    select_listening_section(driver, 2)
    wait_for_listening_control(driver, "q3", "radio")
    require(not driver.script("return !!document.querySelector('#question-groups .hl')"), "mark leaked across parts")
    select_listening_section(driver, 1)
    wait_for_value(driver, """return document.querySelector('#question-groups .hl[data-hl-type=note]')?.textContent
        === 'booking form'""", label="listening note restored from the first part")


def check_listening_view(driver: Driver) -> dict:
    """Answer every control family in the fixture, submit, then read the review.

    The paper renders two text inputs, a `single_choice` radio, a `multi_choice`
    checkbox group (two marks) and two `matching` radios. Typing q1 twice proves
    the change counter; clicking each radio/checkbox proves the page hears the
    input/change events a learner actually produces, not just a typed store.
    """
    exam = listening_fixture()["exam"]
    exam_id = exam["examId"]
    sections = listening_sections(exam)
    section_counts = {section: sum(1 for value in sections.values() if value == section)
                      for section in (1, 2, 3, 4)}
    total_questions = len(exam["questionOrder"])
    marks = listening_total_marks(exam)
    # questionId -> (the learner's final answer, whether the key scores it right)
    expected = {
        "q1": ("waterproof", True),   # typed "cotton" first -> one recorded change
        "q2": ("cotton", False),
        "q3": ("B", True),
        "q4": (["A", "C"], True),     # multi_choice: two ticked letters, two marks
        "q5": ("B", False),           # key is "A"
        "q6": ("A", False),           # key is "B"
    }
    expected_answers = {question_id: answer for question_id, (answer, _) in expected.items()}
    expected_correct = {question_id: is_correct for question_id, (_, is_correct) in expected.items()}
    driver.script("location.hash = arguments[0]; return true",
                  [f"#/listening/{urllib.parse.quote(exam_id, safe='')}"])
    wait_for_listening_view(driver, "[data-listening-question-groups]")
    audio = wait_for_value(driver, r"""
        const element = document.querySelector('[data-listening-practice] audio');
        const src = element ? element.getAttribute('src') || '' : '';
        if (!src) return null;
        const play = document.querySelector('.listening-audio__play');
        const seek = document.querySelector('.listening-audio__seek');
        return {src, expected: window.__TAURI_INTERNALS__.convertFileSrc(arguments[0], 'ielts-audio'),
                controls: Boolean(play && !play.disabled && seek)};
    """, 30, label="listening audio element", args=[exam_id])
    require(audio.get("controls") is True, f"listening audio transport is unavailable: {audio}")
    require(audio["src"] == audio.get("expected"),
            f"listening audio element lost its protocol URL: {audio}")
    nav = driver.script(r"""
        return Array.from(document.querySelectorAll('.listening-section-nav__item')).map((button) => ({
          text: button.textContent.replace(/\s+/g, ' ').trim(),
          disabled: button.disabled === true,
          pressed: button.getAttribute('aria-pressed')
        }));
    """)
    require(isinstance(nav, list) and len(nav) == 4,
            f"listening page does not render four section controls: {nav}")
    for section in (1, 2, 3, 4):
        control = nav[section - 1]
        require(f"{section_counts[section]} 题" in str(control.get("text") or ""),
                f"section {section} control shows the wrong question count: {control}")
        require(control.get("disabled") is (section_counts[section] == 0),
                f"section {section} control enabled/disabled state is wrong: {control}")

    # Section 1: q1 wrong then right, q2 wrong. Both are native text inputs.
    wait_for_listening_control(driver, "q1", "text")
    first = fill_native_answer(driver, "q1", "cotton")
    require(first.get("found") is True and not first.get("blocked") and first.get("value") == "cotton",
            f"listening q1 input did not take the wrong answer: {first}")
    corrected = fill_native_answer(driver, "q1", "waterproof")
    require(corrected.get("found") is True and corrected.get("value") == "waterproof",
            f"listening q1 input did not take the corrected answer: {corrected}")
    second = fill_native_answer(driver, "q2", "cotton")
    require(second.get("found") is True and second.get("value") == "cotton",
            f"listening q2 input did not take the answer: {second}")
    wait_for_listening_progress(driver, 2, total_questions)
    check_listening_highlights(driver)

    # Section 2: single_choice is a radio.
    select_listening_section(driver, 2)
    wait_for_listening_control(driver, "q3", "radio")
    q3 = click_native_control(driver, "q3", "radio", "B")
    require(q3.get("found") is True and q3.get("checked") is True,
            f"listening q3 radio did not take the answer: {q3}")
    wait_for_listening_progress(driver, 3, total_questions)

    # Section 3: multi_choice is a checkbox group; tick the two correct letters.
    select_listening_section(driver, 3)
    wait_for_listening_control(driver, "q4", "checkbox")
    for letter in ("A", "C"):
        ticked = click_native_control(driver, "q4", "checkbox", letter)
        require(ticked.get("found") is True and ticked.get("checked") is True,
                f"listening q4 checkbox {letter} did not stay ticked: {ticked}")
    wait_for_listening_progress(driver, 4, total_questions)

    # Section 4: two matching radios, both deliberately wrong.
    select_listening_section(driver, 4)
    wait_for_listening_control(driver, "q5", "radio")
    q5 = click_native_control(driver, "q5", "radio", "B")
    require(q5.get("found") is True and q5.get("checked") is True,
            f"listening q5 radio did not take the answer: {q5}")
    wait_for_listening_control(driver, "q6", "radio")
    q6 = click_native_control(driver, "q6", "radio", "A")
    require(q6.get("found") is True and q6.get("checked") is True,
            f"listening q6 radio did not take the answer: {q6}")
    wait_for_listening_progress(driver, total_questions, total_questions)

    # The page autosaves through listening_save_draft; read the same draft back
    # through listening_get_open_draft before submit so both commands are
    # proven on the real bridge with real timeline numbers.
    draft = wait_for_listening_draft(driver, exam_id, expected_answers)
    draft_rows = {row["questionId"]: row for row in draft["answers"]}
    require(len(draft["answers"]) == total_questions,
            f"open draft has {len(draft['answers'])} answer rows, expected {total_questions}")
    require(draft_rows["q1"]["changeCount"] == 1,
            f"q1 draft should record exactly one change: {draft}")
    for row in draft["answers"]:
        require(row["visitCount"] >= 1 and row["elapsedMs"] > 0,
                f"draft timeline lost effort for {row['questionId']}: {draft}")
    require(all(row["marked"] is False for row in draft["answers"]),
            f"the fixture never marks a question: {draft}")

    submitted = driver.script("""
        const button = document.querySelector('.listening-practice__submit');
        if (!button || button.disabled) return false;
        button.click();
        return true;
    """)
    require(submitted is True, "listening submit button was not clickable")
    route = wait_for_value(driver, r"""
        const match = location.hash.match(/^#\/listening\/([^/]+)\/review\/([^/?#]+)/);
        if (!match) return null;
        return {assetId: decodeURIComponent(match[1]), attemptId: decodeURIComponent(match[2])};
    """, 60, label="listening review route")
    require(route.get("assetId") == exam_id, f"listening review route lost the asset: {route}")
    attempt_id = str(route.get("attemptId") or "")
    require(bool(attempt_id), f"listening review route has no attempt id: {route}")
    review = {"rows": 0, "questionIds": [], "correct": 0, "wrong": 0, "answers": []}
    for section in (1, 2, 3, 4):
        select_listening_section(driver, section)
        section_review = wait_for_value(driver, r"""
        const panel = document.querySelector('[data-listening-review]');
        const score = document.querySelector('[data-listening-score]');
        if (!panel) return null;
        const activePart = document.querySelector('.listening-section-nav__item[aria-pressed="true"]');
        if (!activePart?.getAttribute('aria-label').startsWith(`Part ${arguments[0]}，`)) return null;
        const rows = Array.from(panel.querySelectorAll('[data-review-question-id]'));
        return {
          rows: rows.length,
          questionIds: rows.map((row) => row.getAttribute('data-review-question-id')),
          correct: panel.querySelectorAll('.listening-review__row.is-correct').length,
          wrong: panel.querySelectorAll('.listening-review__row.is-wrong').length,
          answers: Array.from(panel.querySelectorAll('.listening-review__answers dd'))
            .map((node) => node.textContent.trim()),
          // The score is two adjacent elements ("4" and "/ 7"), so read the
          // rendered numbers instead of matching concatenated textContent.
          score: score ? {
            correct: score.querySelector('.listening-score__value strong')?.textContent.trim() || '',
            total: score.querySelector('.listening-score__value span')?.textContent.trim() || '',
            percent: score.querySelector('.listening-score__percent')?.textContent.trim() || ''
          } : null
        };
    """, 60, label="listening review content", args=[section])
        require(section_review["rows"] == section_counts[section],
                f"review must show only Part {section}: {section_review}")
        for key in ("rows", "correct", "wrong"):
            review[key] += section_review[key]
        for key in ("questionIds", "answers"):
            review[key].extend(section_review[key])
        review["score"] = section_review["score"]
    require(review["rows"] == total_questions,
            f"listening review rendered {review['rows']} rows, expected {total_questions}")
    require(sorted(review["questionIds"]) == sorted(exam["questionOrder"]),
            f"listening review rows differ from the exam: {review['questionIds']}")
    correct_questions = {question_id for question_id, (_, ok) in expected.items() if ok}
    wrong_questions = set(expected) - correct_questions
    require(review["correct"] == len(correct_questions) and review["wrong"] == len(wrong_questions),
            f"listening review verdicts are wrong: {review}")
    correct_marks = sum(listening_answer_marks(exam, question_id) for question_id in correct_questions)
    score = review.get("score") or {}
    # Questions and marks are different denominators on purpose: the review
    # lists 6 questions but the ratio score weighs q4 as two marks (4 / 7).
    require(score.get("correct") == str(int(correct_marks)),
            f"listening review score is not {int(correct_marks)} correct marks: {review.get('score')!r}")
    require(score.get("total") == f"/ {int(marks)}",
            f"listening review denominator is not /{int(marks)}: {review.get('score')!r}")
    require(score.get("percent") == f"{round(correct_marks / marks * 1000) / 10}%",
            f"listening review percentage is not {int(correct_marks)}/{int(marks)}: {review.get('score')!r}")
    require("waterproof" in review["answers"] and "cotton" in review["answers"],
            f"listening review lost the typed answers: {review['answers']}")
    driver.screenshot(LISTENING_SCREENSHOT)
    return {"assetId": exam_id, "attemptId": attempt_id,
            "answers": expected_answers, "correct": expected_correct,
            "draftChangeCount": draft_rows["q1"]["changeCount"],
            "draftVisitCount": sum(row["visitCount"] for row in draft["answers"]),
            "scoreCorrect": score["correct"], "scoreTotal": score["total"],
            "scorePercent": score["percent"],
            "screenshot": str(LISTENING_SCREENSHOT.resolve())}



def assert_listening_ledger(app_data: Path, exam: dict, asset_id: str, attempt_id: str,
                            expected_answers: dict, expected_correct: dict) -> dict:
    """The listening attempt, its answers and its ledger, read from SQLite."""
    kinds = listening_question_kinds(exam)
    sections = listening_sections(exam)
    marks = listening_total_marks(exam)
    correct_marks = sum(listening_answer_marks(exam, question_id)
                        for question_id, is_correct in expected_correct.items() if is_correct)
    with closing(database_connection(app_data)) as conn:
        conn.execute("BEGIN")
        attempt = conn.execute("SELECT * FROM attempts WHERE id=?", (attempt_id,)).fetchone()
        require(attempt is not None, f"listening attempt {attempt_id} is not in SQLite")
        require(attempt["activity"] == "listening", f"attempt activity is {attempt['activity']!r}")
        require(attempt["status"] == "completed" and attempt["completed_at"] and attempt["submitted_at"],
                f"listening attempt is not terminal: {dict(attempt)}")
        require(attempt["asset_id"] == asset_id, f"attempt asset is {attempt['asset_id']!r}")
        require(attempt["score_scale"] == "ratio", f"attempt score scale is {attempt['score_scale']!r}")
        # question_count is the weighted mark total (7), not the 6 questions:
        # the multi_choice question weighs two marks.
        require(attempt["question_count"] == int(marks),
                f"attempt question_count is {attempt['question_count']}, expected {int(marks)}")
        require(math.isclose(float(attempt["correct_count"] or 0), correct_marks, abs_tol=1e-9),
                f"attempt correct_count is {attempt['correct_count']}, expected {correct_marks}")
        require(math.isclose(float(attempt["score_value"] or 0), correct_marks / marks, abs_tol=1e-9),
                f"attempt score_value {attempt['score_value']} != {correct_marks}/{int(marks)}")
        answers = conn.execute(
            "SELECT question_id,answer_json,is_correct,question_kind,weight,change_count "
            "FROM attempt_answers WHERE attempt_id=? ORDER BY question_id", (attempt_id,)).fetchall()
        require(len(answers) == len(exam["questionOrder"]),
                f"attempt has {len(answers)} answer rows, expected {len(exam['questionOrder'])}")
        require(all(row["question_kind"] for row in answers),
                "a listening attempt answer row has no question_kind")
        require(all(row["question_kind"] == kinds[row["question_id"]] for row in answers),
                "a listening answer kind differs from the fixture, "
                f"{[(row['question_id'], row['question_kind']) for row in answers]}")
        by_question = {row["question_id"]: row for row in answers}
        # Every question was driven through a rendered control, so every row is
        # answered -- an empty row here would mean the gate silently skipped a
        # control type.
        answered = [row for row in answers
                    if json.loads(row["answer_json"]) not in ("", [], None)]
        require(len(answered) == len(exam["questionOrder"]),
                f"unexpected answered rows: {[(row['question_id'], row['answer_json']) for row in answers]}")
        for question_id, expected_answer in expected_answers.items():
            row = by_question.get(question_id)
            require(row is not None, f"attempt has no answer row for {question_id}")
            require(json.loads(row["answer_json"]) == expected_answer,
                    f"attempt stored {row['answer_json']} for {question_id}, expected {expected_answer!r}")
            require(row["is_correct"] == (1 if expected_correct[question_id] else 0),
                    f"{question_id} is_correct is {row['is_correct']}, "
                    f"expected {expected_correct[question_id]}")
        # q1 was typed wrong, then corrected: the ledger must remember the edit.
        require(by_question["q1"]["change_count"] == 1,
                f"q1 change_count is {by_question['q1']['change_count']}, expected 1")
        # q4 is the multi_choice question: two ticked letters, two marks.
        require(math.isclose(float(by_question["q4"]["weight"]), 2.0, abs_tol=1e-9),
                f"q4 weight is {by_question['q4']['weight']}, expected 2")
        require(by_question["q4"]["is_correct"] == 1, "q4 was not scored correct")
        events = conn.execute(
            "SELECT * FROM learning_events WHERE attempt_id=? ORDER BY event_type,question_id",
            (attempt_id,)).fetchall()
        completed = [row for row in events if row["event_type"] == "attempt_completed"]
        outcomes = [row for row in events if row["event_type"] == "listening_question_outcome"]
        require(len(completed) == 1,
                f"attempt has {len(completed)} attempt_completed events, expected 1")
        require(len(outcomes) == len(exam["questionOrder"]),
                f"attempt has {len(outcomes)} listening_question_outcome events, "
                f"expected {len(exam['questionOrder'])}")
        require(len(events) == len(completed) + len(outcomes),
                f"attempt carries unrelated learning events: {[row['event_type'] for row in events]}")
        require(all(row["activity"] == "listening" for row in events),
                "a listening learning event has the wrong activity")
        require(all(row["asset_id"] == asset_id and row["attempt_id"] == attempt_id for row in events),
                "a listening learning event is bound to another attempt/asset")
        seeded = {row[0] for row in conn.execute(
            "SELECT skill_key FROM skill_catalog WHERE activity='listening' AND active=1")}
        missing_skills = set(LISTENING_SKILL_KEYS) - seeded
        require(not missing_skills,
                f"seeded listening skill keys are missing or inactive: {sorted(missing_skills)}")
        summary = json.loads(completed[0]["payload_json"])
        require(summary.get("correctCount") == attempt["correct_count"]
                and summary.get("questionCount") == attempt["question_count"]
                and summary.get("scoreValue") == attempt["score_value"],
                f"attempt_completed payload disagrees with the attempt: {summary}")
        for row in outcomes:
            payload = json.loads(row["payload_json"])
            question_id = row["question_id"]
            require(question_id in sections, f"ledger question {question_id} is not in the exam")
            require(payload.get("section") == sections[question_id] and payload["section"] in (1, 2, 3, 4),
                    f"ledger question {question_id} carries section {payload.get('section')!r}")
            require(row["skill_key"] in seeded,
                    f"ledger question {question_id} skill {row['skill_key']!r} is not a seeded listening key")
            require(row["skill_key"] == f"listening.{kinds[question_id]}"
                    and payload.get("skillKey") == row["skill_key"],
                    f"ledger question {question_id} skill {row['skill_key']!r} disagrees with its kind")
            # Every rendered control was driven, so every outcome carries real
            # effort instead of the all-zero timeline an unwired page submits.
            require(payload.get("visitCount", 0) >= 1 and payload.get("elapsedMs", 0) > 0,
                    f"ledger question {question_id} lost its effort: {payload}")
        outcomes_by_question = {
            row["question_id"]: json.loads(row["payload_json"]) for row in outcomes}
        first_try = outcomes_by_question["q1"]
        require(first_try.get("isCorrect") is True,
                f"q1 outcome is not correct: {first_try}")
        require(first_try.get("changeCount") == 1,
                f"q1 outcome changeCount is {first_try.get('changeCount')}, expected 1")
        require(first_try.get("firstTryCorrect") is False,
                f"q1 firstTryCorrect is {first_try.get('firstTryCorrect')}, expected False")
    return {"attemptId": attempt_id, "answers": len(answers), "events": len(events),
            "outcomes": len(outcomes), "skillKeys": len(seeded),
            "correctMarks": correct_marks, "questionCount": int(marks)}


def check_listening_submit_boundary(driver: Driver, app_data: Path, exam: dict, asset_id: str,
                                    attempt_id: str, expected_answers: dict,
                                    expected_correct: dict) -> dict:
    """Idempotent replay and the terminal-attempt boundary, proven in SQLite."""
    receipt = assert_listening_ledger(app_data, exam, asset_id, attempt_id,
                                      expected_answers, expected_correct)
    with closing(database_connection(app_data)) as conn:
        key_row = conn.execute(
            "SELECT idempotency_key FROM attempt_idempotency "
            "WHERE scope='listening.submit' AND attempt_id=?", (attempt_id,)).fetchone()
    require(key_row is not None, f"listening submit left no idempotency receipt for {attempt_id}")
    submission_key = key_row[0]

    def counts() -> dict:
        with closing(database_connection(app_data)) as conn:
            conn.execute("BEGIN")
            return {
                "attempts": conn.execute("SELECT COUNT(*) FROM attempts WHERE id=?", (attempt_id,)).fetchone()[0],
                "answers": conn.execute("SELECT COUNT(*) FROM attempt_answers WHERE attempt_id=?",
                                        (attempt_id,)).fetchone()[0],
                "events": conn.execute("SELECT COUNT(*) FROM learning_events WHERE attempt_id=?",
                                       (attempt_id,)).fetchone()[0],
            }

    before = counts()
    replay = invoke_data(driver, "listening_submit_attempt", {"cmd": {
        "attemptId": attempt_id, "assetId": asset_id, "answers": expected_answers,
        "markedQuestions": [], "questionTimeline": [], "idempotencyKey": submission_key}})
    require(replay["attempt"]["id"] == attempt_id and replay.get("idempotentReplay") is True,
            f"replayed listening submit was not idempotent: {replay}")
    require(counts() == before,
            f"replayed listening submit changed ledger rows: {before} -> {counts()}")
    fresh = driver.script("""
        return window.__TAURI_INTERNALS__.invoke('listening_submit_attempt', {cmd: {
          attemptId: arguments[0], assetId: arguments[1], answers: {},
          markedQuestions: [], questionTimeline: [], idempotencyKey: 'e2e-listening-fresh-key'
        }});
    """, [attempt_id, asset_id])
    require(isinstance(fresh, dict) and fresh.get("ok") is False,
            f"a completed listening attempt accepted a fresh-key submit: {fresh}")
    error = fresh.get("error") or {}
    require(error.get("code") == "listening.error", f"fresh-key submit failed with the wrong code: {fresh}")
    require("only an open listening attempt" in str(error.get("message") or ""),
            f"fresh-key submit failed for the wrong reason: {error}")
    require(counts() == before, f"rejected listening submit changed ledger rows: {before} -> {counts()}")
    return receipt


class RouteCheck(NamedTuple):
    name: str
    route: str
    selector: str
    screenshot: Path
    timeout_seconds: int = 15
    ready_selector: str = ""


def packaged_routes() -> tuple[RouteCheck, ...]:
    exam_id = urllib.parse.quote(listening_fixture()["exam"]["examId"], safe="")
    return (
        RouteCheck("library", "#/", "[data-practice-reading-home]", LIBRARY_SCREENSHOT),
        RouteCheck("compose", "#/writing", ".compose-page", COMPOSE_SCREENSHOT),
        RouteCheck("topics", "#/topics", ".topic-manage-page", TOPICS_SCREENSHOT),
        RouteCheck("settings", "#/settings", "[data-writing-settings]", SETTINGS_SCREENSHOT),
        RouteCheck("history", "#/history", ".history-page", HISTORY_SCREENSHOT),
        RouteCheck("listeningLibrary", "#/listening", "[data-listening-library]", LISTENING_LIBRARY_SCREENSHOT,
                   timeout_seconds=30, ready_selector=f'[data-listening-asset-id] a[href$="#/listening/{exam_id}"]'),
        RouteCheck("notebook", "#/notebook", "[data-notebook]", NOTEBOOK_SCREENSHOT),
    )


def wait_for_route(driver: Driver, check: RouteCheck) -> None:
    driver.script("location.hash = arguments[0]", [check.route])
    wait_for_value(driver, """
        const [route, selector, readySelector] = arguments;
        const root = document.querySelector(selector);
        const ready = readySelector ? root?.querySelector(readySelector) : root;
        const visible = node => node && node.getBoundingClientRect().width > 0
          && node.getBoundingClientRect().height > 0 && getComputedStyle(node).visibility === 'visible';
        const transitioning = document.documentElement.hasAttribute('data-route-motion')
          || document.querySelector('.page-enter-active, .page-enter-to, .page-leave-active, .page-leave-to');
        return location.hash === route && visible(root) && visible(ready) && !transitioning;
    """, check.timeout_seconds, args=[check.route, check.selector, check.ready_selector],
        label=f"Vue route {check.name} {check.route} waiting for {check.selector} {check.ready_selector}".rstrip())


def capture_route_visual(driver: Driver, check: RouteCheck) -> dict:
    # Route transitions (View Transitions, or Vue classes as fallback) can
    # end one frame before the outgoing page is actually gone. Capture stable route pixels only.
    time.sleep(0.45)
    metrics = driver.script(f"""
        const root = document.querySelector({check.selector!r});
        if (location.hash !== {check.route!r} || !root) return null;
        const rect = root.getBoundingClientRect();
        const offenders = Array.from(document.body.querySelectorAll('*'))
          .map((element) => {{
            const value = element.getBoundingClientRect();
            const style = getComputedStyle(element);
            const className = typeof element.className === 'string'
              ? element.className
              : (element.className?.baseVal || '');
            return {{
              tag: element.tagName,
              id: element.id || '',
              className,
              left: value.left,
              right: value.right,
              width: value.width,
              display: style.display,
              position: style.position
            }};
          }})
          .filter((item) => item.display !== 'none' && item.width > 0 && (item.left < -2 || item.right > innerWidth + 2))
          .sort((left, right) => Math.max(right.right - innerWidth, -right.left) - Math.max(left.right - innerWidth, -left.left))
          .slice(0, 12);
        return {{
          width: rect.width,
          height: rect.height,
          scrollWidth: Math.max(document.documentElement.scrollWidth, document.body.scrollWidth),
          viewportWidth: innerWidth,
          textLength: root.textContent.trim().length,
          offenders
        }};
    """)
    driver.screenshot(check.screenshot)
    if not isinstance(metrics, dict) or metrics.get("width", 0) < 320 or metrics.get("height", 0) < 120:
        raise RuntimeError(f"route {check.route} root is missing or collapsed: {metrics}")
    if metrics.get("scrollWidth", 0) > metrics.get("viewportWidth", 0) + 24:
        raise RuntimeError(f"route {check.route} has unexpected horizontal overflow: {metrics}")
    return {**metrics, "screenshot": str(check.screenshot.resolve())}


def check_vue_routes(driver: Driver, checks: dict, metadata: dict) -> None:
    routes = metadata["vueRoutes"] = {}
    visuals = metadata["uiRouteVisuals"] = {}
    for check in packaged_routes():
        receipt = {"route": check.route, "selector": check.selector, "readySelector": check.ready_selector,
                   "timeoutSeconds": check.timeout_seconds, "status": "failed"}
        routes[check.name] = receipt
        try:
            wait_for_route(driver, check)
        except Exception as exc:
            checks["vueRoutes"] = "failed"
            raise RuntimeError(f"{check.name} ({check.route}) failed to load: {exc}") from exc
        receipt["status"] = "passed"
        try:
            visuals[check.name] = capture_route_visual(driver, check)
        except Exception as exc:
            checks["uiRouteVisuals"] = "failed"
            raise RuntimeError(f"{check.name} ({check.route}) visual check failed: {exc}") from exc
    checks["vueRoutes"] = "passed"
    checks["uiRouteVisuals"] = "passed"


def main() -> int:
    explicit_app = os.environ.get("TAURI_APP_BINARY")
    app_candidates = (ROOT / "target/release/ielts-evo-tauri.exe",
                      ROOT / "target/debug/ielts-evo-tauri.exe")
    app = Path(explicit_app) if explicit_app else next((path for path in app_candidates if path.is_file()), app_candidates[0])
    tauri = resolve_executable("TAURI_DRIVER", ("tauri-driver",),
                               (Path.home() / ".cargo/bin/tauri-driver.exe",))
    # The native driver must match the installed WebView2 runtime's major version.
    native, native_selection, native_problem = None, None, None
    try:
        native_selection = select_native_driver()
        native = native_selection.path
    except DriverSelectionError as exc:
        native_problem = str(exc)
    build_performed = False
    build_detail = None
    try:
        app, build_performed, build_detail = ensure_current_binary(app, bool(explicit_app))
    except Exception as exc:
        return blocked("current packaged executable could not be built", [str(exc)])
    missing = []
    if not app.is_file(): missing.append(f"packaged executable: {app} (set TAURI_APP_BINARY)")
    if not tauri: missing.append("tauri-driver (install cargo-tauri-driver or set TAURI_DRIVER)")
    if not native: missing.append(native_problem or "msedgedriver/chromedriver (set TAURI_NATIVE_DRIVER)")
    if missing:
        missing.extend(filter(None, [f"tauri-driver version: {executable_version(tauri) or 'unknown'}",
                                     f"native driver version: {executable_version(native) or 'unknown'}"]))
        return blocked("packaged WebView dependencies are unavailable; no fallback is permitted", missing)

    configured_url = os.environ.get("TAURI_WEBDRIVER_URL")
    configured_port = None
    if configured_url:
        parsed_url = urllib.parse.urlparse(configured_url)
        if parsed_url.hostname not in {"127.0.0.1", "localhost"} or parsed_url.port is None:
            return blocked("TAURI_WEBDRIVER_URL must use a local host and explicit port", [configured_url])
        configured_port = parsed_url.port
    driver_port, native_port = pick_ports(configured_port)
    driver_url = configured_url or f"http://127.0.0.1:{driver_port}"
    driver = Driver(driver_url)
    checks = {}
    local_now = datetime.now().astimezone()
    weekly_now = weekly_fake_now(local_now).isoformat(timespec="seconds")
    weekday_now = weekday_fake_now(local_now).isoformat(timespec="seconds")
    metadata = binary_metadata(app, tauri, native, build_performed)
    metadata["webview2RuntimeVersion"] = native_selection.runtime_version if native_selection else installed_webview2_version()
    if native_selection:
        metadata["nativeDriverSource"] = native_selection.source
        metadata["nativeDriverMatchedRuntime"] = native_selection.checked_against_runtime
        metadata["nativeDriversSkipped"] = [
            {"source": source, "path": path, "version": version} for source, path, version in native_selection.skipped]
    metadata["driverLog"] = str(DRIVER_LOG.resolve())
    metadata["driverUrl"] = driver_url
    metadata["nativeDriverPort"] = native_port
    if build_detail:
        metadata["buildDetail"] = build_detail
    proc = None
    driver_log = None
    staged_runtime = None
    isolated_app_data = None
    fake_agent_provider = None
    fake_coach_provider = None
    try:
        isolated_app_data = tempfile.TemporaryDirectory(prefix="ielts-tauri-appdata-", ignore_cleanup_errors=True)
        previous_rows = seed_previous_release(Path(isolated_app_data.name))
        staged_runtime, runtime_app, sidecar_metadata = stage_test_runtime(
            app, {"listening": LISTENING_FIXTURE})
        listening_parts = stage_listening_parts(runtime_app.parent / "listening")
        metadata["stagedExternalBin"] = sidecar_metadata
        fake_agent_provider = FakeAgentProvider()
        fake_agent_provider.start()
        fake_coach_provider = FakeCoachProvider()
        fake_coach_provider.start()
        metadata["stagedRuntimePath"] = str(runtime_app)
        DRIVER_LOG.parent.mkdir(parents=True, exist_ok=True)
        driver_log = DRIVER_LOG.open("w", encoding="utf-8", errors="replace")
        launch_env = {
            **os.environ,
            "APPDATA": isolated_app_data.name,
            "WEBVIEW2_USER_DATA_FOLDER": str(Path(isolated_app_data.name) / "webview"),
        }
        # The app reads its weekly clock from this env (inherited through
        # tauri-driver). Until the weekly scenario it is pinned to a weekday, so
        # a CI run on a real weekend cannot complete a weekly pass early.
        metadata["fakeNow"] = {"daily": weekday_now, "weekly": weekly_now}
        proc = start_tauri_driver(driver, tauri, native, (driver_port, native_port),
                                  {**launch_env, FAKE_NOW_ENV: weekday_now}, driver_log)
        driver.create(str(runtime_app))
        checks["launch"] = "passed"
        wait_for_vue(driver)
        metadata["databaseUpgrade"] = check_silent_upgrade(driver, Path(isolated_app_data.name), previous_rows)
        checks["databaseUpgrade"] = "passed"
        # Opening settings on an upgraded profile must not implicitly enroll it.
        driver.script("location.hash='#/settings'; return true")
        wait_for_value(driver, "return !!document.querySelector('#settings-sync [data-settings-open=devices]')",
                       label="desktop sync settings ready")
        sync = driver.script("return window.__TAURI_INTERNALS__.invoke('device_sync', {action:'status'})")
        require(sync.get("ok") and sync["data"]["phase"] == "off" and not sync["data"]["paired"],
                "device sync must stay off after upgrade")
        metadata["syncDefaultOff"] = True
        metadata["deviceNames"] = check_device_names(driver)
        auto = invoke_data(driver, "backup_status_get", {}).get("latestAuto")
        wait_for_value(driver, "return !!document.querySelector('[data-save-point]:enabled')", label="manual save ready")
        driver.script("document.querySelector('[data-save-point]').click()")
        wait_for_value(driver, "return !!document.querySelector('#settings-data .inline-message-success')", label="manual save")
        require(invoke_data(driver, "backup_status_get", {}).get("latestAuto") == auto, "manual save changed latest auto")
        first = next(item for item in invoke_data(driver, "list_backups", {}) if item["source"] == "manual")
        for _ in range(3):
            saved = driver.script("return window.__TAURI_INTERNALS__.invoke('create_restore_point')")
            require(saved.get("ok"), f"manual save failed: {saved}")
        points = [item for item in invoke_data(driver, "list_backups", {}) if item["source"] == "manual"]
        require(len(points) == 3 and all(item["name"] != first["name"] for item in points), "manual rotation failed")
        require(invoke_data(driver, "backup_status_get", {}).get("latestAuto") == auto, "manual rotation changed automatic save")
        manual = points[0]
        preview = invoke_data(driver, "import_backup_path", {"grantId": manual["grantId"], "dryRun": True})
        require(preview.get("ok"), "manual save cannot be restored")
        checks["manualRestorePoint"] = "passed"
        check_vue_routes(driver, checks, metadata)
        result = driver.script("return window.__TAURI_INTERNALS__ ? window.__TAURI_INTERNALS__.invoke('reading_list_assets') : null")
        assets = (result or {}).get("data") if isinstance(result, dict) else None
        if not assets: raise RuntimeError("Tauri IPC bridge unavailable or reading_list_assets returned empty")
        checks["readingIpc"] = "passed"
        # The real packaged command table must reject product release writes.
        # Missing args or a business error is NOT evidence that a command is
        # unreachable; even a forged passing verdict must be refused before any
        # handler runs. The M10 teaching-strategy and M11 prompt/skill commands
        # were deleted, so the app ACL (built from generate_handler!) does not
        # know them and a release build refuses them as "not allowed by ACL".
        # check_ipc_acl.py separately keeps them out of generate_handler!.
        for command in (
            "eval_run_case", "prompt_approve_candidate",
            "prompt_promote_candidate", "prompt_rollback",
            "prompt_list_versions", "prompt_get_active",
            "prompt_propose_candidate", "skill_list_versions",
            "teaching_strategy_select", "teaching_strategy_promote_candidate",
            "teaching_strategy_user_state",
        ):
            rejected = driver.script("""
                return window.__TAURI_INTERNALS__.invoke(arguments[0], {
                  command: {
                    candidateId: 'e2e-forged-candidate', approvedBy: 'e2e',
                    targetKind: 'prompt', targetVersionId: 'e2e-forged-version',
                    rolledBackBy: 'e2e',
                    results: [{caseId: 'e2e-forged-case', passed: true,
                               score: 1, grading: {allPassed: true}}]
                  }
                }).then(value => ({resolved: true, value}))
                  .catch(error => ({resolved: false, error: String(error)}));
            """, [command])
            if (not isinstance(rejected, dict) or rejected.get("resolved") is not False
                    or rejected.get("error") != f"Command {command} not allowed by ACL"):
                raise RuntimeError(f"product prompt authority still exposed: {command}: {rejected}")
        checks["promptAuthorityBoundary"] = "passed"
        assert_host_only(driver, ("learning_observations_rebuild", "cognitive_runtime_restart"))
        checks["ipcAllowList"] = "passed"
        assert_host_only(driver, WORKBENCH_COMMANDS)
        checks["workbenchAccessDenied"] = "passed"
        missing_agent_run = driver.script(
            "return window.__TAURI_INTERNALS__.invoke('agent_get_run', {runId: 'e2e-missing-agent-run'})"
        )
        if (not isinstance(missing_agent_run, dict) or not missing_agent_run.get("ok")
                or missing_agent_run.get("data") is not None):
            raise RuntimeError(f"agent_get_run command contract failed: {missing_agent_run}")
        invalid_agent_request = driver.script("""
            return window.__TAURI_INTERNALS__.invoke('agent_run_attempt_review', {
              request: {attemptId: '', configId: null}
            })
        """)
        invalid_agent_error = (
            invalid_agent_request.get("error") if isinstance(invalid_agent_request, dict) else None
        ) or {}
        if (not isinstance(invalid_agent_request, dict) or invalid_agent_request.get("ok")
                or invalid_agent_error.get("code") != "agent.invalid_request"):
            raise RuntimeError(f"agent_run_attempt_review empty-attempt boundary failed: {invalid_agent_request}")
        checks["agentIpcBoundary"] = "passed"
        ai_config = driver.script("""
            return window.__TAURI_INTERNALS__.invoke('ai_upsert_config', {cmd: {
              id: 'packaged-agent-e2e', configName: 'Packaged Agent E2E',
              provider: 'openai', baseUrl: arguments[0],
              defaultModel: 'packaged-fake-model-requested', isEnabled: true,
              apiKey: 'packaged-local-only-key'
            }})
        """, [fake_agent_provider.base_url])
        ai_config_data = (ai_config or {}).get("data") if isinstance(ai_config, dict) else None
        if not isinstance(ai_config, dict) or not ai_config.get("ok") or not isinstance(ai_config_data, dict):
            raise RuntimeError(f"packaged Agent fake provider config failed: {ai_config}")
        selected_ai = driver.script(
            "return window.__TAURI_INTERNALS__.invoke('ai_set_default_config', {id: arguments[0]})",
            [ai_config_data["id"]],
        )
        if not isinstance(selected_ai, dict) or not selected_ai.get("ok"):
            raise RuntimeError(f"packaged Agent default provider selection failed: {selected_ai}")

        metadata["companionContinuity"] = check_conversation_continuity(
            driver, fake_agent_provider, Path(isolated_app_data.name))
        agent_calls = model_calls(fake_agent_provider)
        require(agent_calls == 3, f"Unexpected companion model call count {agent_calls}")
        checks["companionContinuity"] = "passed"
        archive = driver.script(
            "return window.__TAURI_INTERNALS__.invoke('reading_export_archive')"
        )
        archive_data = (archive or {}).get("data") if isinstance(archive, dict) else None
        if not isinstance(archive, dict) or not archive.get("ok") or not isinstance(archive_data, dict):
            raise RuntimeError(f"reading_export_archive failed: {archive}")
        if archive_data.get("schemaVersion") != "practice-history-archive.v2":
            raise RuntimeError(f"reading_export_archive returned a non-canonical schema: {archive_data}")
        rejected_archive = driver.script("""
            return window.__TAURI_INTERNALS__.invoke('reading_import_archive', {value: {
              activity: 'reading', schemaVersion: 'practice-history-archive.v2',
              exportedAt: '2026-01-01T00:00:00Z', count: 1, submissions: [{}]
            }})
        """)
        rejected_data = (rejected_archive or {}).get("data") if isinstance(rejected_archive, dict) else None
        if (not isinstance(rejected_archive, dict) or not rejected_archive.get("ok")
                or not isinstance(rejected_data, dict) or rejected_data.get("committed")
                or rejected_data.get("imported") != 0):
            raise RuntimeError(f"reading_import_archive did not fail closed: {rejected_archive}")
        checks["readingArchiveBoundary"] = "passed"
        asset_id = assets[0].get("id") or assets[0].get("assetId") or assets[0].get("asset_id")
        if not asset_id:
            raise RuntimeError(f"reading_list_assets returned an entry without an id: {assets[0]}")
        payload = driver.script("return window.__TAURI_INTERNALS__.invoke('reading_get_asset_payload', {assetId: arguments[0]})", [asset_id])
        payload_data = payload.get("data") if isinstance(payload, dict) else None
        if not isinstance(payload, dict) or not payload.get("ok") or not isinstance(payload_data, dict):
            raise RuntimeError(f"reading_get_asset_payload failed for {asset_id}: {payload}")
        if not isinstance(payload_data.get("asset"), dict) or "payload" not in payload_data:
            raise RuntimeError(f"reading payload is not canonical {{asset,payload}}: {payload_data}")
        if isinstance(payload_data.get("payload"), dict) and "asset" in payload_data["payload"] and "payload" in payload_data["payload"]:
            raise RuntimeError("reading payload is double wrapped")
        checks["bundledResources"] = "passed"
        metadata["readingRecall"] = check_reading_recall(driver)
        daily_id = start_daily_task(driver)
        metadata["coachReceipts"] = check_coach(
            driver, Path(isolated_app_data.name), str(asset_id), payload_data["payload"], fake_coach_provider, checks,
            runtime_app.parent,
        )
        require(model_calls(fake_agent_provider) == agent_calls, "Coach requests contaminated Agent provider")
        checks["coachReceipts"] = "passed"
        require(daily_task(driver, daily_id)["status"] == "open", "blank coach submission counted as practice")
        metadata["mistakeBook"] = check_mistake_book(driver)
        metadata["todayStudy"] = verify_daily_task(driver, daily_id)
        checks["mistakeBook"] = "passed"
        metadata["companionComposer"] = check_companion_composer(driver)
        navigation_samples = []
        encoded_asset_id = urllib.parse.quote(str(asset_id), safe="")
        for sample_index in range(5):
            driver.script("location.hash = '#/'; return true")
            wait_for_value(driver, "return !document.querySelector('[data-practice-reading-page]')")
            route = f"#/reading/{encoded_asset_id}?e2eSample={sample_index}"
            driver.script(
                "window.__e2eReadingStart = performance.now(); location.hash = arguments[0]; return true",
                [route],
            )
            wait_for_reading_view(driver)
            elapsed = driver.script("return performance.now() - window.__e2eReadingStart")
            navigation_samples.append(round(float(elapsed), 2))
        p95_index = max(0, math.ceil(len(navigation_samples) * 0.95) - 1)
        reading_p95_ms = sorted(navigation_samples)[p95_index]
        metadata["readingNavigationMs"] = navigation_samples
        metadata["readingP95Ms"] = reading_p95_ms
        metadata["readingP95BudgetMs"] = READING_P95_BUDGET_MS
        if reading_p95_ms > READING_P95_BUDGET_MS:
            raise RuntimeError(
                f"reading view P95 {reading_p95_ms}ms exceeds {READING_P95_BUDGET_MS}ms"
            )
        checks["readingView"] = "passed"
        checks["readingPerformance"] = "passed"
        layout = driver.script("""
            const rect = (selector) => {
              const element = document.querySelector(selector);
              if (!element) return null;
              const value = element.getBoundingClientRect();
              return {x: value.x, y: value.y, width: value.width, height: value.height};
            };
            const workspace = document.querySelector('[data-practice-reading-page]');
            const style = workspace ? getComputedStyle(workspace) : null;
            return {
              viewport: {width: innerWidth, height: innerHeight, devicePixelRatio},
              workspace: rect('[data-practice-reading-page]'),
              left: rect('#left'),
              right: rect('#right'),
              divider: rect('[data-practice-reading-page] > #reading-divider'),
              passageHtml: rect('#left .passage-html'),
              gridTemplateColumns: style?.gridTemplateColumns || '',
              display: style?.display || '',
              children: workspace ? Array.from(workspace.children).map((element) => {
                const childRect = element.getBoundingClientRect();
                const childStyle = getComputedStyle(element);
                return {
                  tag: element.tagName,
                  id: element.id,
                  className: element.className,
                  x: childRect.x,
                  y: childRect.y,
                  width: childRect.width,
                  height: childRect.height,
                  position: childStyle.position,
                  gridColumn: childStyle.gridColumn,
                  gridRow: childStyle.gridRow
                };
              }) : []
            };
        """)
        metadata["readingLayout"] = layout
        if not isinstance(layout, dict):
            raise RuntimeError(f"reading layout metrics unavailable: {layout}")
        for pane_name in ("left", "right", "passageHtml"):
            pane = layout.get(pane_name) or {}
            if float(pane.get("width") or 0) < 240:
                raise RuntimeError(f"reading {pane_name} collapsed: {layout}")
        driver.screenshot(READING_SCREENSHOT)
        metadata["readingScreenshot"] = str(READING_SCREENSHOT.resolve())
        check_notes_dialog(driver)
        checks["notesDialog"] = "passed"
        negative = driver.script("""
            return window.__TAURI_INTERNALS__.invoke('reading_submit_attempt', {cmd: {
              attemptId: 'e2e-negative-submit', assetId: arguments[0], answers: {},
              markedQuestions: [], questionTimeline: [], idempotencyKey: 'e2e-negative-key',
              payload: {answerKey: {q1: 'forged'}}
            }}).then(value => ({resolved: true, value})).catch(error => ({resolved: false, error: String(error)}));
        """, [asset_id])
        if isinstance(negative, dict) and negative.get("resolved") and (negative.get("value") or {}).get("ok"):
            raise RuntimeError("reading_submit_attempt accepted forbidden client payload/answerKey")
        checks["readingSubmitBoundary"] = "passed"
        from reading_suite_workflow import check_reading_suites
        suite_ai_config_id=str(uuid.uuid4())
        try:
            config=invoke_data(driver,"ai_upsert_config",{"cmd":{"id":suite_ai_config_id,"configName":"Packaged Suite Review E2E","provider":"openai","baseUrl":fake_coach_provider.base_url,"defaultModel":"packaged-coach-requested","isEnabled":True,"apiKey":"packaged-local-only-key"}})
            invoke_data(driver,"ai_set_default_config",{"id":config["id"]})
            metadata["readingSuiteWorkflow"] = check_reading_suites(driver, invoke_data, wait_for_value, require, REPORT.parent, database_connection, Path(isolated_app_data.name), fake_coach_provider)
        finally:
            cleanup_test_ai_config(driver,suite_ai_config_id)
        checks["readingSuiteWorkflow"] = "passed"
        listening_exam = listening_fixture()["exam"]
        metadata["listeningIpc"] = check_listening_ipc(driver)
        checks["listeningIpc"] = "passed"
        metadata["listeningView"] = check_listening_view(driver)
        checks["listeningView"] = "passed"
        listening_view = metadata["listeningView"]
        metadata["listeningSubmitBoundary"] = check_listening_submit_boundary(
            driver, Path(isolated_app_data.name), listening_exam, listening_view["assetId"],
            listening_view["attemptId"], listening_view["answers"], listening_view["correct"])
        checks["listeningSubmitBoundary"] = "passed"
        metadata["listeningSuiteWorkflow"] = check_listening_suite(driver, listening_parts)
        checks["listeningSuiteWorkflow"] = "passed"
        created_backup = driver.script(
            "return window.__TAURI_INTERNALS__.invoke('create_backup', {appVersion: null})"
        )
        if not isinstance(created_backup, dict) or not created_backup.get("ok"):
            raise RuntimeError(f"create_backup failed: {created_backup}")
        created_file = Path(created_backup["data"]["path"])
        backup_dir = Path(isolated_app_data.name) / "IELTS EVO" / "backups"
        if created_file.parent != backup_dir or not created_file.is_file():
            raise RuntimeError(f"backup was not created in the app data directory: {created_file}")
        app_data_backup = backup_dir / "ielts-evo-backup-1700000000000.json"
        shutil.copy2(created_file, app_data_backup)
        backups = driver.script("return window.__TAURI_INTERNALS__.invoke('list_backups')")
        backup_items = (backups or {}).get("data", []) if isinstance(backups, dict) else []
        if not backup_items:
            raise RuntimeError(f"list_backups returned no authorized grants: {backups}")
        if any("path" in item or not item.get("grantId") for item in backup_items):
            raise RuntimeError(f"list_backups leaked raw callable paths: {backup_items}")
        for path in (created_file, app_data_backup):
            item = next((entry for entry in backup_items if entry.get("name") == path.name), None)
            if not item or not item.get("createdAt"):
                raise RuntimeError(f"backup missing from Time Machine: {path.name}")
            preview = driver.script(
                "return window.__TAURI_INTERNALS__.invoke('import_backup_path', {grantId: arguments[0], dryRun: true})",
                [item["grantId"]],
            )
            if not isinstance(preview, dict) or not preview.get("ok") or not preview.get("data", {}).get("ok"):
                raise RuntimeError(f"authorized backup dry-run failed: {preview}")
        forged_grant = driver.script(
            "return window.__TAURI_INTERNALS__.invoke('import_backup_path', {grantId: 'forged-e2e-grant', dryRun: true})"
        )
        if not isinstance(forged_grant, dict) or forged_grant.get("ok"):
            raise RuntimeError(f"forged backup path grant was not rejected: {forged_grant}")
        forged_error = forged_grant.get("error") or {}
        if forged_error.get("code") != "backup.path_grant":
            raise RuntimeError(f"forged backup rejection used the wrong boundary: {forged_grant}")
        checks["backupPathBoundary"] = "passed"
        restart_without_install = driver.script("""
            return window.__TAURI_INTERNALS__.invoke('restart_after_update')
              .then(value => ({resolved: true, value}))
              .catch(error => ({resolved: false, error: String(error)}));
        """)
        if not isinstance(restart_without_install, dict) or restart_without_install.get("resolved"):
            raise RuntimeError(f"restart_after_update bypassed install state: {restart_without_install}")
        ota_status = driver.script("return window.__TAURI_INTERNALS__.invoke('ota_check')")
        if (not isinstance(ota_status, dict) or ota_status.get("configured") is not False
                or ota_status.get("app") is not None or ota_status.get("content") != []):
            raise RuntimeError(f"development OTA channel did not fail closed: {ota_status}")
        checks["updaterBoundary"] = "passed"
        marker = f"e2e-{int(time.time())}"
        saved = driver.script("return window.__TAURI_INTERNALS__.invoke('upsert_setting', {cmd:{namespace:'frontend-preferences', key:'restartMarker', value:arguments[0]}})", [marker])
        if not isinstance(saved, dict) or not saved.get("ok"): raise RuntimeError(f"upsert_setting failed: {saved}")
        widget_layout = {"limit": 30, "widgets": [
            {"id": "writing-radar", "width": "wide"},
            {"id": "reading-trend", "width": "standard"},
        ]}
        widget_command = """
            return window.__TAURI_INTERNALS__.invoke('upsert_setting', {cmd: {
                namespace: 'frontend-preferences', key: 'history-widgets', value: arguments[0]
            }})
        """
        invalid_widgets = driver.script(widget_command, [{"limit": 7, "widgets": widget_layout["widgets"]}])
        require(invalid_widgets.get("error", {}).get("code") == "settings.invalid_history_widgets",
                f"invalid history widget layout accepted: {invalid_widgets}")
        saved_widgets = driver.script(widget_command, [widget_layout])
        require(saved_widgets.get("ok"), f"could not save history widgets: {saved_widgets}")
        from reading_suite_workflow import check_suite_restart, edit_before_forced_exit, read_forced_exit_checkpoint
        edit_before_forced_exit(driver, invoke_data, wait_for_value, metadata["readingSuiteWorkflow"])
        close_native_app(driver, runtime_app, force=True)
        with closing(database_connection(Path(isolated_app_data.name))) as conn:
            read_forced_exit_checkpoint(conn, require, metadata["readingSuiteWorkflow"])
        local_day = date.today()
        yesterday, today = (local_day - timedelta(days=1)).isoformat(), local_day.isoformat()
        provider_counts = (model_calls(fake_agent_provider), model_calls(fake_coach_provider))
        driver.create(str(runtime_app))
        wait_for_vue(driver)
        wait_for_value(driver, """
            return window.__TAURI_INTERNALS__.invoke('device_sync', {action:'status'})
              .then(r => r.data?.phase === 'off' && r.data?.names?.local === arguments[0]);
        """, args=[metadata["deviceNames"]["custom"]], label="device name persisted across restart")
        checks["deviceNames"] = "passed"
        restored = driver.script("return window.__TAURI_INTERNALS__.invoke('list_settings', {namespace:'frontend-preferences'})")
        values = (restored or {}).get("data", []) if isinstance(restored, dict) else []
        checks["sqliteRestart"] = "passed" if any(x.get("key") == "restartMarker" and x.get("value") == marker for x in values) else "failed"
        require(any(entry.get("key") == "history-widgets" and entry.get("value") == widget_layout for entry in values),
                "history widget layout did not survive restart")
        driver.script("location.hash = '#/history'")
        wait_for_value(driver, """
            const fold = document.querySelector('.history-trends.is-collapsed .history-trends__head-actions [aria-expanded=false]');
            fold?.click();
            const cards = [...document.querySelectorAll('.history-trends [data-widget]')];
            return cards.map(card => card.dataset.widget).join(',') === 'writing-radar,score-trends'
                && !!cards[1].querySelector('[data-trend-scale=reading]')
                && cards[0].classList.contains('history-widget--wide');
        """, label="restored history widget order and width")
        checks["historyWidgets"] = "passed"
        check_suite_restart(driver, invoke_data, wait_for_value, require, metadata["readingSuiteWorkflow"])
        metadata["readingSuiteRecoveredAfterForcedExit"] = True
        close_native_app(driver, runtime_app)
        seed_closed_daily_attempt(Path(isolated_app_data.name), yesterday)
        driver.create(str(runtime_app))
        wait_for_vue(driver)
        daily = wait_daily_receipts(Path(isolated_app_data.name), yesterday, today)
        previous = (local_day - timedelta(days=3)).isoformat()
        providers = (fake_agent_provider, fake_coach_provider)
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            with closing(database_connection(Path(isolated_app_data.name))) as conn:
                ready = conn.execute(
                    "SELECT COUNT(*) FROM daily_journals WHERE journal_date IN (?,?) AND status='published' "
                    "AND rendered_markdown=?", (yesterday, previous, DAILY_NOTE)).fetchone()[0]
            if ready == 2:
                break
            time.sleep(0.25)
        require(ready == 2, "both closed days must retain model commentary")
        requested = [day for provider in providers for body in provider.requests if (day := daily_request_day(body))]
        require(sorted(requested) == [previous, yesterday], f"unexpected daily model requests: {requested}")
        after = tuple(model_calls(provider) for provider in providers)
        require(sum(after) == sum(provider_counts) + 2, "unexpected non-weekly provider requests")
        provider_counts = after
        daily = wait_daily_receipts(Path(isolated_app_data.name), yesterday, today)
        metadata["automaticDaily"] = daily
        checks["automaticDaily"] = "passed"
        close_native_app(driver, runtime_app)
        driver.create(str(runtime_app))
        wait_for_vue(driver)
        replay = wait_daily_receipts(Path(isolated_app_data.name), yesterday, today)
        require(replay == daily, f"Daily restart duplicated receipts: {daily} -> {replay}")
        # Recheck after one worker scan interval, so a delayed duplicate cannot pass.
        deadline = time.monotonic() + 65
        while time.monotonic() < deadline:
            current = daily_receipts(Path(isolated_app_data.name), yesterday, today)
            require(current == daily, f"Daily replay changed receipts or content hashes: {daily} -> {current}")
            require(provider_counts == (model_calls(fake_agent_provider), model_calls(fake_coach_provider)),
                    f"Daily replay called a model provider: {provider_counts} -> {(model_calls(fake_agent_provider), model_calls(fake_coach_provider))}; "
                    f"last agent request: {json.dumps(fake_agent_provider.requests[-1], ensure_ascii=False)[:600]}")
            time.sleep(0.25)
        checks["dailyRestartDedupe"] = "passed"
        check_notebook_day(driver, yesterday, (date.fromisoformat(yesterday) - timedelta(days=2)).isoformat())
        checks["dailyNotebook"] = "passed"

        listed_ids = (item.get("id") or item.get("assetId") or item.get("asset_id") for item in assets)
        asset_ids = list(dict.fromkeys([str(asset_id), *(str(item) for item in listed_ids if item)]))
        app_data = Path(isolated_app_data.name)
        scored = ensure_weekly_evidence(driver, app_data, asset_ids, weekly_now)
        # Relaunch on the first Sunday 10:00 after this practice: the only way to
        # vary the app's env is a new tauri-driver.
        close_native_app(driver, runtime_app)
        stop_process(proc)
        driver_port, native_port = pick_ports(configured_port)
        driver.base = configured_url.rstrip("/") if configured_url else f"http://127.0.0.1:{driver_port}"
        proc = start_tauri_driver(driver, tauri, native, (driver_port, native_port),
                                  {**launch_env, FAKE_NOW_ENV: weekly_now}, driver_log)
        driver.create(str(runtime_app))
        wait_for_vue(driver)
        weekly_run = wait_weekly_run(app_data)
        with closing(database_connection(app_data)) as conn:
            receipt = conn.execute("SELECT receipt_id FROM checklist_tasks WHERE id='weekly-probe'").fetchone()
        require(receipt is not None and receipt[0] in ("packaged-weekly-attempt-0", "packaged-weekly-attempt-1"),
                "the weekly probe did not receive a fresh reading submission")
        weekly_run["probeReceipt"] = receipt[0]
        week = check_notebook_week(driver, weekly_run)
        weekly_requests = sum(is_weekly_request(body) for provider in (fake_agent_provider, fake_coach_provider)
                              for body in provider.requests)
        require(weekly_requests == 1, f"expected exactly one weekly provider request, got {weekly_requests}")
        pack = next(weekly_pack(body) for provider in (fake_agent_provider, fake_coach_provider)
                    for body in provider.requests if is_weekly_request(body))
        outcomes = (pack or {}).get("taskOutcomes", [])
        require(any(row.get("execution") == "submitted" and row.get("result", {}).get("total", 0) > 0
                    and row.get("baseline") is not None for row in outcomes),
                f"weekly model did not receive a measured task outcome: {outcomes}")
        require("private-fixture-title" not in str(outcomes), "task title leaked into verification")
        metadata["weeklyReport"] = {**weekly_run, "fakeNow": weekly_now, "scoredOutcomes": scored,
                                    "providerRequests": weekly_requests, "notebookWeek": week,
                                    "screenshot": str(NOTEBOOK_WEEKLY_SCREENSHOT.resolve())}
        checks["weeklyReport"] = "passed"
        metadata["libraryProgressAndZyz"] = check_library_progress_and_zyz(driver)
        checks["libraryProgressAndZyz"] = "passed"
        metadata["vocabularyDictation"] = check_vocabulary_dictation(driver, app_data)
        checks["vocabularyDictation"] = "passed"
        metadata["passageReview"] = check_passage_review(driver)
        checks["passageReview"] = "passed"
        metadata["writingStreamingEvaluation"] = check_writing_streaming_evaluation(driver)
        checks["writingStreamingEvaluation"] = "passed"
        metadata["writingDraftNativeClose"] = check_writing_draft_native_close(driver, runtime_app, app_data)
        driver.create(str(runtime_app))
        wait_for_vue(driver)
        writing_draft = invoke_data(driver, "writing_get_draft", {"attemptId": "compose-compose-essay"})
        require(writing_draft["contentText"] == WRITING_CLOSE_DRAFT, "latest writing draft did not survive restart")
        metadata["writingDraftNativeClose"]["draftRestoredAfterRestart"] = True
        checks["writingDraftNativeClose"] = "passed"
        metadata["databaseStartupRecovery"] = check_database_startup_recovery(driver, runtime_app, app_data)
        checks["databaseStartupRecovery"] = "passed"
        report = flow_report(metadata, checks)
    except Exception as exc:
        if driver_log:
            driver_log.flush()
        report = flow_report(metadata, checks, str(exc))
        report["driverLogTail"] = log_tail(DRIVER_LOG)
    finally:
        driver.close()
        stop_process(proc)
        if fake_agent_provider:
            fake_agent_provider.close()
        if fake_coach_provider:
            fake_coach_provider.close()
        if driver_log:
            driver_log.close()
        if staged_runtime:
            staged_runtime.cleanup()
        if isolated_app_data:
            isolated_app_data.cleanup()
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    REPORT.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return report["exitCode"]


if __name__ == "__main__": raise SystemExit(main())
