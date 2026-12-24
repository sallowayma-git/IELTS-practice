#!/usr/bin/env python3
"""Phase 10 static gate for the shipping Tauri 2 application.

This gate deliberately ignores the retired root HTML/Electron/Fastify host.
It verifies the only shipping path: Vue build -> Tauri frontendDist -> Rust
workspace, plus source reading-data integrity while that migration is active.
"""
from __future__ import annotations

import hashlib
import json
import os
import platform
import re

# CI hosts are Windows (npm.cmd); local dev on POSIX uses npm directly.
NPM = "npm.cmd" if os.name == "nt" else "npm"
import subprocess
import sys
import time
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parents[3]
REPORT = ROOT / "developer/tests/e2e/reports/static-ci-report.json"
JS_COVERAGE = "JavaScript test coverage"
JS_TEST_SUFFIXES = (".test.js", ".test.mjs", ".test.cjs")
# These are inputs or outputs of other runners, never standalone Node tests.
JS_EXCLUDED_DIRS = {
    "fixture": "test input",
    "fixtures": "test inputs",
    "__fixtures__": "test inputs",
    "node_modules": "third-party dependency",
    "e2e": "browser and packaged-app harness",
    "reports": "generated test evidence",
}

for stream in (sys.stdout, sys.stderr):
    try:
        stream.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, OSError):
        pass


def execute_command(name: str, command: list[str], cwd: Path = ROOT) -> dict[str, Any]:
    started = time.monotonic()
    environment = os.environ.copy()
    environment["PYTHONUTF8"] = "1"
    environment["PYTHONIOENCODING"] = "utf-8"
    retries = 0
    while True:
        try:
            completed = subprocess.run(
                command,
                cwd=cwd,
                env=environment,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=1200 if command[0] == "cargo" and os.environ.get("GITHUB_ACTIONS") else 300,
                check=False,
            )
        except (OSError, subprocess.TimeoutExpired) as exc:
            return {"name": name, "status": "fail", "detail": str(exc), "seconds": round(time.monotonic() - started, 3)}
        linker_busy = (
            sys.platform == "win32"
            and command[0] == "cargo" and "test" in command
            and re.search(r"LNK1104:[^\r\n]*[\\/]target[\\/]debug[\\/]deps[\\/][^\r\n]+\.exe", completed.stderr)
        )
        if completed.returncode == 0 or not linker_busy or retries == 2:
            break
        retries += 1
        time.sleep(1)

    output = "\n".join(part.strip() for part in (completed.stdout, completed.stderr) if part.strip())
    if retries:
        output += f"\nWindows test executable linker LNK1104 retries: {retries}"
    return {
        "name": name,
        "status": "pass" if completed.returncode == 0 else "fail",
        "exitCode": completed.returncode,
        "seconds": round(time.monotonic() - started, 3),
        "detail": output[-4000:],
    }


# A plain `#[tauri::command] fn` runs on the main thread.
MAIN_THREAD_COMMAND = re.compile(
    r"#\[tauri::command(?:\((?!async\b)[^)]*\))?\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?fn\s+(\w+)(.*?)^\}", re.S | re.M
)


def main_thread_dialogs(source: str) -> list[str]:
    """Commands that wait for a native dialog on the thread macOS draws it from."""
    return [name for name, body in MAIN_THREAD_COMMAND.findall(source) if ".blocking_" in body]


def check_tauri_contract() -> dict[str, Any]:
    config_path = ROOT / "src-tauri/tauri.conf.json"
    try:
        config = json.loads(config_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return {"name": "Tauri shipping contract", "status": "fail", "detail": str(exc)}

    build = config.get("build") or {}
    failures: list[str] = []
    if build.get("frontendDist") != "../dist/writing":
        failures.append("frontendDist must be ../dist/writing")
    if not str(build.get("beforeBuildCommand") or "").startswith("npm --prefix apps/writing-vue"):
        failures.append("beforeBuildCommand must build apps/writing-vue")
    capabilities = ((config.get("app") or {}).get("security") or {}).get("capabilities")
    if capabilities != ["main"]:
        failures.append("shipping window must only receive the main capability")

    capability_dir = ROOT / "src-tauri/capabilities"
    capability_files = sorted(path.name for path in capability_dir.glob("*.json"))
    if capability_files != ["main.json"]:
        failures.append(f"unexpected capability files: {capability_files}")

    bundle = config.get("bundle") or {}
    if bundle.get("createUpdaterArtifacts") is not False:
        failures.append("base config must disable updater artifacts; release overlay enables them")
    if ((bundle.get("windows") or {}).get("allowDowngrades")) is not False:
        failures.append("Windows installers must reject version downgrades")
    resources = bundle.get("resources") or {}
    writing_catalog_source = "../assets/generated/writing-topics"
    if resources.get(writing_catalog_source) != "writing-topics":
        failures.append("bundled writing catalog must be mapped to the writing-topics resource directory")
    writing_catalog = ROOT / "assets/generated/writing-topics/bc-task2-2024-12_2025-01.catalog.json"
    if not writing_catalog.is_file():
        failures.append("bundled writing catalog source file is missing")
    ecdict_source = "../assets/wordlists/ecdict_reading.bundle.js"
    if resources.get(ecdict_source) != "wordlists/ecdict_reading.bundle.js":
        failures.append("bundled ECDICT dictionary must ship as wordlists/ecdict_reading.bundle.js (dictionary_lookup reads it)")
    if not (ROOT / "assets/wordlists/ecdict_reading.bundle.js").is_file():
        failures.append("bundled ECDICT dictionary source file is missing")
    for icon in bundle.get("icon") or []:
        if not (ROOT / "src-tauri" / icon).is_file():
            failures.append(f"bundle icon does not exist: {icon}")

    updater = (config.get("plugins") or {}).get("updater") or {}
    if set(updater).difference({"endpoints", "pubkey", "windows"}):
        failures.append("updater config contains non-Tauri fields")
    if updater.get("endpoints") or updater.get("pubkey"):
        failures.append("base updater config must be unconfigured; release overlay injects public inputs")

    cargo_toml = (ROOT / "src-tauri/Cargo.toml").read_text(encoding="utf-8")
    rust_shell = (ROOT / "src-tauri/src/lib.rs").read_text(encoding="utf-8")
    # Startup DB writers live in app/startup.rs (skipped when the DB is damaged).
    startup_writes = (ROOT / "src-tauri/src/app/startup.rs").read_text(encoding="utf-8")
    content_seed = rust_shell + startup_writes + (ROOT / "src-tauri/src/commands/ota.rs").read_text(encoding="utf-8")
    if "seed_content_at_startup" not in startup_writes or "startup::setup_writes" not in rust_shell:
        failures.append("native startup does not seed bundled/OTA content packs")
    for needle in ("seed_builtin_writing_catalog", "seed_builtin_reading_pack", "bc-task2-2024-12_2025-01.catalog.json"):
        if needle not in content_seed:
            failures.append(f"native startup does not seed the bundled writing catalog ({needle})")
    for plugin in ("tauri-plugin-fs", "tauri-plugin-process"):
        if plugin in cargo_toml:
            failures.append(f"unused privileged plugin dependency remains: {plugin}")
    for plugin in ("tauri_plugin_fs", "tauri_plugin_process"):
        if plugin in rust_shell:
            failures.append(f"unused privileged plugin registration remains: {plugin}")
    if "tauri-plugin-shell" not in cargo_toml or "tauri_plugin_shell" not in rust_shell:
        failures.append("M3 host-owned sidecar requires the Rust-only shell plugin")
    capability_text = "\n".join(
        path.read_text(encoding="utf-8")
        for path in (ROOT / "src-tauri/capabilities").glob("*.json")
    )
    if "shell:" in capability_text:
        failures.append("WebView capabilities must not expose shell permissions")
    diagnostics = (ROOT / "src-tauri/src/commands/diagnostics.rs").read_text(encoding="utf-8")
    for command in ("install_update", "restart_after_update"):
        if command not in diagnostics or command not in rust_shell:
            failures.append(f"native updater command is not registered: {command}")
    for path in sorted((ROOT / "src-tauri/src").rglob("*.rs")):
        for name in main_thread_dialogs(path.read_text(encoding="utf-8")):
            failures.append(f"{name} blocks the main thread on a native dialog; use #[tauri::command(async)]")
    evaluating_page = (ROOT / "apps/writing-vue/src/views/EvaluatingPage.vue").read_text(encoding="utf-8")
    if "Math.random" in evaluating_page:
        failures.append("evaluation progress animation must not use random timing")
    serialized = json.dumps(config).lower()
    for retired in ("electron", "fastify", "file://"):
        if retired in serialized:
            failures.append(f"retired host reference in tauri.conf.json: {retired}")

    return {
        "name": "Tauri shipping contract",
        "status": "fail" if failures else "pass",
        "detail": failures or "Tauri-only host, least privilege, and release-overlay contract verified",
    }


def check_required_sources() -> dict[str, Any]:
    required = [
        ROOT / "apps/writing-vue/package.json",
        ROOT / "apps/writing-vue/src/main.js",
        ROOT / "src-tauri/Cargo.toml",
        ROOT / "src-tauri/src/main.rs",
        ROOT / "crates/ielts-domain/Cargo.toml",
        ROOT / "crates/ielts-db/Cargo.toml",
    ]
    missing = [str(path.relative_to(ROOT)) for path in required if not path.is_file()]
    return {
        "name": "Shipping source layout",
        "status": "fail" if missing else "pass",
        "detail": {"missing": missing},
    }


def javascript_tests(root: Path) -> tuple[set[str], dict[str, str]]:
    files, excluded = set(), {}
    tests = root / "developer/tests"
    for path in tests.rglob("*.test.*"):
        if not path.name.endswith(JS_TEST_SUFFIXES) or not path.is_file():
            continue
        relative = path.relative_to(root).as_posix()
        reasons = (JS_EXCLUDED_DIRS.get(part) for part in path.relative_to(tests).parts[:-1])
        reason = next(filter(None, reasons), None)
        if reason:
            excluded[relative] = reason
        else:
            files.add(relative)
    return files, excluded


def collect_checks(run_command) -> list[dict[str, Any]]:
    """Use the same file inventory and command arguments for execution and release reuse."""
    files, excluded = javascript_tests(ROOT)
    scheduled = Counter()
    dispatched = set()
    groups = []

    def run_once(name, command, cwd=ROOT):
        if command[0] != "node":
            return run_command(name, command, cwd=cwd)
        paths = [arg for arg in command if arg.endswith(JS_TEST_SUFFIXES)]
        groups.append({"name": name, "command": command})
        scheduled.update(paths)
        invalid = [path for path in paths if path not in files or scheduled[path] > 1]
        if not paths or (len(paths) > 1 and "--test" not in command):
            return {"name": name, "status": "fail", "detail": "Node groups require explicit files and --test for multiple files"}
        if invalid:
            return {"name": name, "status": "fail", "detail": {"invalidTestFiles": invalid}}
        dispatched.update(paths)
        return run_command(name, command, cwd=cwd)

    checks = registered_checks(run_once)
    for path in sorted(files - scheduled.keys()):
        checks.append(run_once(f"JavaScript test {path}", ["node", "--test", path]))

    missing = sorted(files - dispatched)
    stale = sorted(scheduled.keys() - files)
    duplicate = sorted(path for path, count in scheduled.items() if count > 1)
    checks.append({
        "name": JS_COVERAGE,
        "status": "fail" if missing or stale or duplicate else "pass",
        "detail": {"groups": groups, "excluded": excluded, "missing": missing, "stale": stale, "duplicate": duplicate},
    })
    return checks


def registered_checks(run_command) -> list[dict[str, Any]]:
    """Preserve established check names, grouping and runtime flags."""
    return [
        check_required_sources(),
        check_tauri_contract(),
        run_command(
            "Current document drift",
            [sys.executable, "developer/tests/ci/check_doc_drift.py"],
        ),
        run_command(
            "Coach eval corpus format",
            [sys.executable, "developer/tests/tools/coach-eval/eval_coach.py", "--validate-only"],
        ),
        run_command("Vue typecheck", [NPM, "--prefix", "apps/writing-vue", "run", "typecheck"]),
        run_command(
            "Registered UI messages and literal translations",
            [sys.executable, "developer/tests/ci/check_i18n_dead_keys.py", "--quiet", "--check-missing"],
        ),
        run_command(
            "Writing feedback asset and issue taxonomy contracts",
            [sys.executable, "developer/tests/ci/check_writing_feedback_assets.py"],
        ),
        run_command(
            "Writing feedback annotations",
            ["node", "developer/tests/js/writingAnnotations.test.mjs"],
        ),
        run_command(
            "Writing feedback dev mock",
            ["node", "developer/tests/dev-mock/mock-writing-review.test.mjs"],
        ),
        run_command(
            "Reading payload contract",
            ["node", "developer/tests/js/readingAssetPayloadShape.test.mjs"],
        ),
        run_command(
            "Touch long-press and context-menu policy",
            ["node", "--test", "developer/tests/js/longPress.test.mjs", "developer/tests/js/contextMenuPolicy.test.mjs", "developer/tests/js/transcriptWord.test.mjs"],
        ),
        run_command(
            "LAN tablet shim and mode gating",
            ["node", "--test", "developer/tests/js/lanShim.test.mjs", "developer/tests/js/lanMode.test.mjs", "developer/tests/js/lanGatingStatic.test.mjs", "developer/tests/js/tabletAnnotation.test.mjs"],
        ),
        run_command(
            "Device sync names, management and refresh",
            ["node", "--test", "developer/tests/js/deviceSyncCard.test.mjs", "developer/tests/js/deviceSyncRefresh.test.mjs"],
        ),
        run_command(
            "Navigation layout preferences",
            ["node", "--test", "developer/tests/js/navLayout.test.mjs"],
        ),
        run_command(
            "Checklist views and focus timer",
            ["node", "--test", "developer/tests/js/checklistCore.test.mjs", "developer/tests/js/focusTimer.test.mjs", "developer/tests/js/activeTime.test.mjs", "developer/tests/js/calendarCore.test.mjs", "developer/tests/js/companionScheduleEdits.test.mjs"],
        ),
        run_command(
            "Reading explanation resource export",
            ["node", "--test", "developer/tests/js/readingExplanationExport.test.mjs"],
        ),
        run_command(
            "Reading drag keyboard behavior",
            ["node", "developer/tests/js/readingDragSelection.test.mjs"],
        ),
        run_command("Reading tablet touch drag", ["node", "--test", "developer/tests/js/readingTouchDrag.test.mjs"]),
        run_command(
            "Reading unified checkbox answers",
            ["node", "developer/tests/js/readingUnifiedCheckbox.test.mjs"],
        ),
        run_command(
            "Reading highlight core",
            ["node", "developer/tests/js/readingHighlightCore.test.mjs"],
        ),
        run_command(
            "Reading mode flow core",
            ["node", "developer/tests/js/readingModeFlowCore.test.mjs"],
        ),
        run_command(
            "Reading mode idempotency",
            ["node", "developer/tests/js/modeIdempotency.test.mjs"],
        ),
        run_command(
            "Reading suite submission recovery",
            ["node", "--test", "developer/tests/js/readingSuiteRecovery.test.mjs"],
        ),
        run_command(
            "Draft restore keeps typed answers and writing early text",
            ["node", "--test", "developer/tests/js/draftRestoreFillIns.test.mjs", "developer/tests/js/writingDraftHydration.test.mjs"],
        ),
        run_command(
            "Reading Library truth contract",
            ["node", "developer/tests/js/practiceReadingCore10.test.js"],
        ),
        run_command(
            "Reading browse question-kind filter",
            ["node", "developer/tests/js/readingBrowseFilter.test.mjs"],
        ),
        run_command(
            "Reading asset list boundary",
            ["node", "developer/tests/js/readingAssetList.test.mjs"],
        ),
        run_command(
            "History view-model contract",
            ["node", "developer/tests/js/historyViewModel.test.mjs"],
        ),
        run_command("Mistake book scope and Markdown", ["node", "--test", "developer/tests/js/mistakeBook.test.mjs"]),
        run_command(
            "Writing source-mode contract",
            ["node", "developer/tests/js/writingMode.test.mjs"],
        ),
        run_command(
            "Tauri Vue shell contract",
            ["node", "developer/tests/js/practiceVueShell.test.js"],
        ),
        run_command(
            "Phase 10 release contract",
            [sys.executable, "developer/tests/ci/release_contract_test.py"],
        ),
        run_command("Memory evidence navigation contract", ["node", "developer/tests/js/memoryEvidence.test.mjs"]),
        run_command("Notebook prose composition", ["node", "developer/tests/js/notebookCompose.test.mjs"]),
        run_command("Notebook daily findings", ["node", "--test", "developer/tests/js/notebookDaily.test.mjs"]),
        run_command("Notebook phrasing bank", ["node", "developer/tests/js/notebookPhrasing.test.mjs"]),
        run_command("Notebook weekly report", ["node", "developer/tests/js/notebookWeekly.test.mjs"]),
        run_command("Integrated UI and mock contracts", ["node", "--test", "developer/tests/js/integrationContracts.test.mjs", "developer/tests/js/dashboardCore.test.js", "developer/tests/js/readingTags.test.js", "developer/tests/js/moodFor.test.js", "developer/tests/js/jiufenLibraryListening.test.mjs"]),
        run_command("Reading Coach hydration contract", ["node", "developer/tests/js/readingCoachHydration.test.mjs"]),
        run_command("Reading Coach streaming, lifecycle and panel contract", ["node", "--test", "developer/tests/js/readingCoachStreaming.test.mjs", "developer/tests/js/readingCoachLifecycle.test.mjs", "developer/tests/js/readingCoachPanelContract.test.mjs"]),
        run_command("Reading Coach preference card and feedback entry points", ["node", "--test", "developer/tests/js/readingCoachMemoryCard.test.mjs"]),
        run_command("Reading question flags (mark for review)", ["node", "--test", "developer/tests/js/readingQuestionFlag.test.mjs"]),
        run_command("Reading notes dialog focus trap", ["node", "--test", "developer/tests/js/readingNotesFocusTrap.test.mjs"]),
        run_command("Reading AI review is opt-in",["node", "developer/tests/js/readingReviewOptIn.test.mjs"]),
        run_command("Coach feedback / re-ask contract", ["node", "developer/tests/js/coachFeedbackContract.test.mjs"]),
        run_command("Vocabulary list view model", ["node", "developer/tests/js/vocabListView.test.mjs"]),
        run_command("Vocabulary pagination", ["node", "--test", "developer/tests/js/vocabPagination.test.mjs"]),
        run_command("Idictation product bridge boundaries", ["node", "--experimental-vm-modules", "--test", "developer/tests/js/idictationBridge.test.mjs"]),
        run_command("Idictation Reader material lifecycle", ["node", "--test", "developer/tests/js/idictationReader.test.mjs"]),
        run_command("Idictation vocabulary online lifecycle", ["node", "--test", "developer/tests/js/idictationTraining.test.mjs"]),
        run_command("Idictation article playback and lifecycle", ["node", "--test", "developer/tests/js/idictationArticleAudio.test.mjs", "developer/tests/js/idictationArticleLifecycle.test.mjs"]),
        run_command("Vocabulary session queue core", ["node", "developer/tests/js/vocabSessionCore.test.mjs"]),
        run_command("Memory curve, review feedback and passage review queue", ["node", "--test", "developer/tests/js/memoryModel.test.mjs", "developer/tests/js/reviewQueue.test.mjs", "developer/tests/js/vocabFeedback.test.mjs"]),
        run_command("Vocabulary dictation practice core", ["node", "--test", "developer/tests/js/dictationCore.test.mjs", "developer/tests/js/dictationSettings.test.mjs", "developer/tests/js/dictationStats.test.mjs", "developer/tests/js/dictationMistakes.test.mjs"]),
        run_command("Notebook preference contract", ["node", "--test", "developer/tests/js/notebookPreferences.test.mjs"]),
        run_command("Vocabulary file import/export and list switching", ["node", "--test", "developer/tests/js/vocabFileIO.test.mjs", "developer/tests/js/vocabListSwitch.test.mjs", "developer/tests/js/reading_vocab_shelf.test.mjs"]),
        run_command("Listening spelling and writing subscription recovery", ["node", "--test", "developer/tests/js/listeningSpelling.test.mjs", "developer/tests/js/writingSubscriptionRecovery.test.mjs"]),
        run_command("Atlas vocabulary progress restore", ["cargo", "test", "-p", "ielts-db", "--lib", "vocab::progress", "--locked", "--offline"]),
        run_command("Rust vocabulary book membership and backup", ["cargo", "test", "-p", "ielts-db", "--lib", "vocab::books", "--locked", "--offline"]),
        run_command("Rust vocabulary dictation receipts and backup compatibility", ["cargo", "test", "-p", "ielts-db", "--lib", "vocab::answer_log::dictation_tests", "--locked", "--offline"]),
        run_command("Rust remote provider cache isolation", ["cargo", "test", "-p", "ielts-db", "--lib", "transient_assets", "--locked", "--offline"]),
        run_command("Atlas history import", ["cargo", "test", "-p", "ielts-db", "--lib", "zyz_import", "--locked", "--offline"]),
        run_command("Atlas and EVO import confirmation", ["node", "--test", "developer/tests/js/atlasImport.test.mjs"]),
        run_command("Checklist migration and recurring tasks", ["cargo", "test", "-p", "ielts-db", "--lib", "checklist", "--locked", "--offline"]),
        run_command("Vue production build", [NPM, "--prefix", "apps/writing-vue", "run", "build"]),
        run_command("Rust workspace check", ["cargo", "check", "--workspace", "--locked"]),
        run_command(
            "Rust cognitive runtime contract",
            # Includes fixed workspace fallback/junction/grant boundaries as
            # well as runtime authority. Do not leave host security un-gated.
            ["cargo", "test", "-p", "ielts-evo-tauri", "--lib"],
        ),
        run_command(
            "Rust Windows updater launch contract",
            ["cargo", "test", "-p", "tauri-plugin-updater", "--lib", "--locked"],
        ),
        run_command(
            "Rust developer-tools build (memory generation)",
            ["cargo", "check", "-p", "ielts-evo-tauri", "--features", "developer-tools", "--tests", "--locked"],
        ),
        run_command(
            "E2E harness: packaged receipts and WebDriver/WebView2 matching",
            [sys.executable, "-m", "unittest", "test_packaged_receipts", "test_packaged_weekly", "test_webdriver_select"],
            cwd=ROOT / "developer/tests/e2e",
        ),
        run_command(
            "Rust memory proposal validator",
            ["cargo", "test", "-p", "ielts-application", "--lib", "memory"],
        ),
        run_command(
            "Rust memory proposal wire contract",
            ["cargo", "test", "-p", "ielts-application", "--test", "memory_proposal_contract"],
        ),
        run_command(
            "Rust memory application service contract",
            ["cargo", "test", "-p", "ielts-application", "--test", "memory_service_contract"],
        ),
        run_command(
            "Rust data-truth regressions",
            [
                "cargo",
                "test",
                "-p",
                "ielts-db",
                "--test",
                "phase3_migration",
                "--test",
                "phase4_history_settings",
                "--test",
                "phase7_modes",
                "--test",
                "phase5_writing_eval",
                "--test",
                "phase8_annotations_coach",
                "--test",
                "learning_events",
                "--test",
                "backup_full_roundtrip",
                "--test",
                "history_retention",
                "--test",
                "reading_archive_transaction",
                "--test",
                "practice_library_progress",
                "--test",
                "learning_observations",
                "--test",
                "cognitive_read",
                "--test",
                "memory_profile_core",
                "--test",
                "memory_supersede_identity",
                "--test",
                "learner_model",
                # Round-3 audit remediation (2026-08-31): these suites carry
                # the regression tests for the fixes landed in that pass and
                # were outside every gate until then.
                #   consolidation    — M8 memory lifecycle: user feedback and
                #                      the stale sweep archive (never delete)
                #                      and propagate to dependent supports.
                #   cross_module     — W3-4 weekly promotion from activity
                #                      scopes to global memory, idempotent and
                #                      capacity-safe.
                #   writing_coach_context — W3-3b host-resolved writing
                #                      evidence: completed attempt + evaluation,
                #                      no cross-scene fallback.
                "--test",
                "consolidation",
                "--test",
                "cross_module",
                "--test",
                "writing_coach_context",
                # Startup recovery must survive duplicate windows and must
                # not reset terminal retry budgets on every reboot.
                "--test",
                "background_jobs",
                # W3-2 listening data layer: pack seeding/index/audio and the
                # draft/submit/ledger pipeline.
                "--test",
                "listening_assets",
                "--test",
                "listening_attempt",
                "--test",
                "listening_suite",
            ],
        ),
        run_command(
            "Rust reading and listening suite history",
            ["cargo", "test", "-p", "ielts-db", "--lib", "--locked", "--offline", "--",
             "history::listening_suite_tests", "modes::remote_suite::tests"],
        ),
        run_command(
            "Rust in-flight model cancellation",
            ["cargo", "test", "-p", "ielts-application", "--lib", "agent::", "--locked", "--offline"],
        ),
        run_command(
            "Rust M7–M12 phase repairs",
            ["cargo", "test", "-p", "ielts-db", "--test", "journal", "--test", "journal_lifecycle", "--test", "agent_thread", "--test", "agent_runs", "--test", "reading_asset_revision", "--locked", "--offline"],
        ),
        run_command(
            "Rust canonical Coach evidence",
            ["cargo", "test", "-p", "ielts-application", "--test", "coach_canonical", "--locked", "--offline"],
        ),
        run_command(
            "Rust Coach prompt cache layout and chunked history",
            ["cargo", "test", "-p", "ielts-application", "--lib", "coach::", "--locked", "--offline"],
        ),
        run_command(
            "Rust weekly dream receipts, weekly report blocks and input pack",
            ["cargo", "test", "-p", "ielts-db", "--test", "weekly_digest", "--test", "weekly_pack", "--test", "weekly_report_store", "--test", "weekly_report_facts", "--test", "weekly_soul_v3", "--locked", "--offline"],
        ),
        run_command(
            "Rust weekly report block skills and narrative whitelist",
            ["cargo", "test", "-p", "ielts-db", "-p", "ielts-domain", "--lib", "weekly_report", "--locked", "--offline"],
        ),
        run_command(
            "Rust weekly dream host path (pack, gate, retry predicate)",
            ["cargo", "test", "-p", "ielts-evo-tauri", "--lib", "commands::journal", "--locked", "--offline"],
        ),
        run_command(
            "Rust production Coach trace and daily job receipts",
            ["cargo", "test", "-p", "ielts-db", "--test", "coach_trace", "--test", "background_jobs", "--locked", "--offline"],
        ),
        run_command(
            "Rust automatic Daily worker",
            ["cargo", "test", "-p", "ielts-evo-tauri", "--lib", "app::daily_worker", "--locked", "--offline"],
        ),
        run_command(
            "Rust data isolation and delete safety",
            ["cargo", "test", "-p", "ielts-db", "--test", "data_safety", "--locked", "--offline"],
        ),
        run_command(
            "Rust Coach v0 authority",
            ["cargo", "test", "-p", "ielts-db", "--test", "coach_feedback", "--locked", "--offline"],
        ),
        run_command(
            "Rust Coach feedback legacy authority",
            ["cargo", "test", "-p", "ielts-db", "--lib", "coach_feedback", "--locked", "--offline"],
        ),
        run_command(
            "Rust M4 domain learner contract",
            ["cargo", "test", "-p", "ielts-domain", "--locked", "--offline"],
        ),
        run_command(
            "Rust M4 application learner contract",
            ["cargo", "test", "-p", "ielts-application", "--lib", "learner", "--locked", "--offline"],
        ),
        run_command(
            "AI configuration security",
            [sys.executable, "developer/tests/ci/check_ai_config_security.py"],
        ),
        run_command(
            "Reading source data integrity",
            [sys.executable, "developer/tests/ci/check_reading_data_integrity.py"],
        ),
        run_command(
            "Native reading resource checksums",
            [sys.executable, "developer/tests/ci/verify_reading_resources.py"],
        ),
        run_command(
            "OTA channel tooling contract",
            [sys.executable, "developer/tests/ci/ota_channel_test.py"],
        ),
        run_command(
            "OTA frontend policy and failure reporting",
            ["node", "--test", "developer/tests/js/appUpdates.test.mjs", "developer/tests/js/readingUpdateRecovery.test.mjs"],
        ),
        run_command(
            "OTA client core (manifest, signature, sources, packs)",
            ["cargo", "test", "-p", "ielts-ota", "--locked", "--offline"],
        ),
        run_command(
            "Reading resource checkout and upgrade compatibility",
            [sys.executable, "developer/tests/ci/reading_resource_test.py"],
        ),
        run_command(
            "Python cognitive protocol",
            [
                sys.executable,
                "-m",
                "unittest",
                "discover",
                "-s",
                "agent-runtime-python/tests",
                "-p",
                "test_*.py",
            ],
        ),
        run_command(
            "M3 contract boundary",
            [sys.executable, "developer/tests/ci/check_m3_contracts.py"],
        ),
        run_command(
            "M4 learner model contract",
            [sys.executable, "developer/tests/ci/check_m4_contracts.py"],
        ),
        run_command(
            "Frontend mock contract (commands, skill keys, enums vs Rust)",
            [sys.executable, "developer/tests/ci/check_mock_contracts.py"],
        ),
        run_command(
            "IPC command allow-list (capability vs registered vs frontend)",
            [sys.executable, "developer/tests/ci/check_ipc_acl.py"],
        ),
        run_command(
            "Learner skill label contract",
            ["node", "developer/tests/js/learnerSkillLabels.test.mjs"],
        ),
        run_command(
            "Writing score confidence wording",
            ["node", "developer/tests/js/scoreConfidence.test.mjs"],
        ),
    ]


def windows_native_context() -> dict[str, str]:
    """Identify the x64 native build inputs independently of hosted image rotation."""
    programs = Path(os.environ["ProgramFiles(x86)"])
    vswhere = programs / "Microsoft Visual Studio/Installer/vswhere.exe"
    installation = subprocess.check_output([
        str(vswhere), "-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
        "-property", "installationPath",
    ], text=True, timeout=10).strip()
    vc = Path(installation) / "VC"
    version = (vc / "Auxiliary/Build/Microsoft.VCToolsVersion.default.txt").read_text().strip()
    tools = vc / "Tools/MSVC" / version / "bin/Hostx64/x64"
    kits = programs / "Windows Kits/10/Lib"
    sdks = sorted(p.name for p in kits.iterdir() if (p / "um/x64/kernel32.lib").is_file())
    if not installation or not version or not sdks:
        raise ValueError("missing native toolchain")
    result = {"windows": platform.version(), "msvc": version, "sdk": ",".join(sdks)}
    for name in ("cl.exe", "link.exe"):
        result[name] = hashlib.sha256((tools / name).read_bytes()).hexdigest()
    return result


def build_context() -> dict[str, str]:
    """Compare actual toolchains, runner image and frozen sidecar inputs across jobs."""
    def version(tool: str) -> str:
        return subprocess.check_output([tool, "--version"], text=True, timeout=10).strip()

    fingerprint = ROOT / "src-tauri/binaries/ielts-agent-runtime-x86_64-pc-windows-msvc.source-fingerprint"
    return {
        **{key: os.environ[key] for key in ("RUNNER_OS", "RUNNER_ARCH", "ImageVersion", "IELTS_REQUIRE_FROZEN_SIDECAR")},
        "python": platform.python_version(), "node": version("node"), "npm": version(NPM),
        "rustc": version("rustc"), "cargo": version("cargo"),
        "sidecarSource": fingerprint.read_text(encoding="ascii").strip(),
        "devDebug": os.getenv("CARGO_PROFILE_DEV_DEBUG", "default"),
        "testDebug": os.getenv("CARGO_PROFILE_TEST_DEBUG", "default"),
        **windows_native_context(),
    }


def recheck_native(digest: str) -> tuple[list[dict], dict]:
    # Only the preceding trusted step supplies this digest. Never execute artifact commands.
    data = REPORT.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("branch report changed after verification")
    original = json.loads(data)
    verified = {item["name"]: item for item in original["checks"]}
    reused = []

    def run(name, command, cwd=ROOT):
        # Rebuild Vue before Cargo. New or platform-dependent commands default to execution.
        if command[0] == "node" or (command[0] == sys.executable and command[1].startswith("developer/tests/ci/check_")):
            reused.append(name)
            return verified[name]
        return execute_command(name, command, cwd=cwd)

    checks = collect_checks(run)
    return checks, {"source": original["ci"], "sha256": digest, "reused": reused}


def main(recheck: str = "") -> int:
    reuse = None
    if recheck:
        checks, reuse = recheck_native(recheck)
    else:
        checks = collect_checks(execute_command)
    passed = all(check["status"] == "pass" for check in checks)
    report = {
        "schemaVersion": 2,
        "generatedAt": datetime.now(timezone.utc).isoformat(),
        "scope": "tauri-vue-shipping-baseline",
        "status": "pass" if passed else "fail",
        "summary": {
            "total": len(checks),
            "passed": sum(check["status"] == "pass" for check in checks),
            "failed": sum(check["status"] == "fail" for check in checks),
        },
        "checks": checks,
        "excludedRetiredHosts": ["Electron", "Fastify", "root index.html", "file:// E2E host"],
    }
    if reuse:
        report["partialReuse"] = reuse
    if passed and os.environ.get("GITHUB_EVENT_NAME") == "push" and os.environ.get("GITHUB_REF") == "refs/heads/IELTS-EVO":
        try:
            report["ci"] = {
                "workflow": os.environ["GITHUB_WORKFLOW_REF"], "sha": os.environ["GITHUB_SHA"],
                "run": int(os.environ["GITHUB_RUN_ID"]), "attempt": int(os.environ["GITHUB_RUN_ATTEMPT"]),
                "build": build_context(),
            }
        except (KeyError, ValueError, OSError, subprocess.SubprocessError) as error:
            print(f"::warning::Static evidence unavailable for release reuse ({type(error).__name__})")
    REPORT.parent.mkdir(parents=True, exist_ok=True)
    REPORT.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main(os.environ.pop("STATIC_RECHECK", "")))
