#!/usr/bin/env python3
"""Static test aggregation for the IELTS practice app.

This module verifies the presence and basic structure of the
static end-to-end harness and HTML regression tests.  It is designed to be
invoked locally or inside CI before changes are merged.
"""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import zipfile
from difflib import SequenceMatcher
from datetime import datetime, timezone
from html.parser import HTMLParser
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

REPO_ROOT = Path(__file__).resolve().parents[3]
os.environ.setdefault("PYTHONIOENCODING", "utf-8")


class _HTMLDoctypeParser(HTMLParser):
    """Detects a <!DOCTYPE html> declaration in a HTML document."""

    def __init__(self) -> None:
        super().__init__()
        self.has_doctype = False

    def handle_decl(self, decl: str) -> None:  # pragma: no cover - html.parser API
        if decl.lower().strip() == "doctype html":
            self.has_doctype = True


def _check_html_doctype(path: Path) -> Tuple[bool, str]:
    try:
        parser = _HTMLDoctypeParser()
        parser.feed(path.read_text(encoding="utf-8"))
        parser.close()
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, f"无法解析 HTML：{exc}"
    return parser.has_doctype, "检测到 <!DOCTYPE html>" if parser.has_doctype else "缺少 <!DOCTYPE html>"

class _AppStructureParser(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.nav_views: List[str] = []
        self.settings_button_ids: List[str] = []
        self._nav_depth = 0
        self._settings_depth = 0

    def handle_starttag(self, tag: str, attrs: List[Tuple[str, Optional[str]]]) -> None:  # pragma: no cover - HTMLParser API
        attr_dict = {name: value for name, value in attrs}

        if tag == "nav" and attr_dict.get("class") and "main-nav" in attr_dict.get("class", ""):
            self._nav_depth += 1
        elif self._nav_depth > 0 and tag == "nav":
            self._nav_depth += 1

        if self._nav_depth > 0 and tag == "button":
            data_view = attr_dict.get("data-view")
            if data_view:
                self.nav_views.append(data_view)

        if tag == "div" and attr_dict.get("id") == "settings-view":
            self._settings_depth += 1
        elif self._settings_depth > 0 and tag == "div":
            self._settings_depth += 1

        if self._settings_depth > 0 and tag == "button":
            button_id = attr_dict.get("id")
            if button_id:
                self.settings_button_ids.append(button_id)

    def handle_endtag(self, tag: str) -> None:  # pragma: no cover - HTMLParser API
        if tag == "nav" and self._nav_depth > 0:
            self._nav_depth -= 1
        if tag == "div" and self._settings_depth > 0:
            self._settings_depth -= 1


def _parse_app_structure(index_path: Path) -> _AppStructureParser:
    parser = _AppStructureParser()
    parser.feed(index_path.read_text(encoding="utf-8"))
    parser.close()
    return parser


def _load_interaction_targets(path: Path) -> Tuple[Optional[Dict[str, List[str]]], str]:
    if not path.exists():
        return None, "配置文件缺失"
    try:
        content = path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - file IO errors
        return None, f"读取失败：{exc}"

    match = re.search(r"Object\.freeze\(\s*(\{[\s\S]*?\})\s*\)", content)
    if not match:
        return None, "未找到交互目标对象"

    try:
        data = json.loads(match.group(1))
    except json.JSONDecodeError as exc:
        return None, f"解析失败：{exc}"

    if not isinstance(data, dict):
        return None, "数据结构不是对象"

    for key in ("mainNavigationViews", "settingsButtonIds"):
        if key not in data or not isinstance(data[key], list):
            return None, f"缺少字段：{key}"

    return data, "已解析交互目标"


def _check_contains(path: Path, snippet: str) -> Tuple[bool, str]:
    try:
        text = path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, f"读取失败：{exc}"
    present = snippet in text
    return present, ("已包含片段" if present else f"缺少片段：{snippet}")


def _extract_script_srcs_from_html(source: str) -> List[str]:
    return [
        match.group(1).strip()
        for match in re.finditer(r"<script\b[^>]*\bsrc\s*=\s*['\"]([^'\"]+)['\"][^>]*>", source, re.IGNORECASE)
        if match.group(1).strip()
    ]

def _strip_verified_diagnostic_bootstrap(source: str) -> str:
    """Allow only the generated A2 payload plus a data-only installation hook."""
    payload_path = REPO_ROOT / 'assets/generated/diagnostics/bootstrap-inline.js'
    if not payload_path.exists():
        return source
    payload = payload_path.read_text(encoding='utf-8').strip()
    block = re.compile(r'<!-- DIAGNOSTIC_BOOTSTRAP_START -->\s*<script>\s*([\s\S]*?)</script>\s*<!-- DIAGNOSTIC_BOOTSTRAP_END -->')

    def replace(match: re.Match) -> str:
        body = match.group(1).strip()
        if not body.startswith(payload):
            return match.group(0)
        hook = re.fullmatch(r'globalThis\.AppDiagnosticBootstrap\.install\((\{[^\n]*\})\);', body[len(payload):].strip())
        if not hook:
            return match.group(0)
        try:
            options = json.loads(hook.group(1))
        except ValueError:
            return match.group(0)
        keys = {'context', 'requiredResources', 'optionalResources'}
        context = options.get('context')
        if context in ('listening', 'legacy'):
            keys |= {'entryCoverage', 'optionalMedia'}
            coverage = options.get('entryCoverage')
            entries = ('listening-wrapper', 'listening-bridge') if context == 'listening' else ('legacy-enhancer',)
            if (not isinstance(coverage, dict) or set(coverage) != {'entry', 'capture'}
                    or coverage.get('entry') not in entries or coverage.get('capture') != 'before-dependencies'
                    or options.get('optionalMedia') is not True):
                return match.group(0)
        if set(options) != keys or context not in ('main', 'reading', 'listening', 'legacy'):
            return match.group(0)
        if not all(isinstance(options[key], list) and all(isinstance(item, str) for item in options[key])
                   for key in ('requiredResources', 'optionalResources')):
            return match.group(0)
        return '\n' * match.group(0).count('\n')

    return block.sub(replace, source, count=1)


def _extract_css_hrefs_from_html(source: str) -> List[str]:
    return [
        match.group(1).strip()
        for match in re.finditer(
            r"<link\b[^>]*\brel\s*=\s*['\"]stylesheet['\"][^>]*\bhref\s*=\s*['\"]([^'\"]+)['\"][^>]*>",
            source,
            re.IGNORECASE,
        )
        if match.group(1).strip()
    ]

def _strip_js_comments(source: str) -> str:
    without_block = re.sub(r"/\*[\s\S]*?\*/", "", source)
    without_line = re.sub(r"//.*$", "", without_block, flags=re.MULTILINE)
    return without_line

def _is_forward_only_js_source(source: str) -> bool:
    cleaned = _strip_js_comments(source)
    normalized = re.sub(r"\s+", " ", cleaned).strip()
    if not normalized:
        return True

    if re.fullmatch(r"export\s+(\*\s+from|\{[^}]+\}\s+from)\s+['\"][^'\"]+['\"]\s*;?\s*", normalized):
        return True
    if re.fullmatch(r"module\.exports\s*=\s*require\(['\"][^'\"]+['\"]\)\s*;?\s*", normalized):
        return True

    function_count = len(re.findall(r"\bfunction\b", cleaned))
    direct_alias = re.search(
        r"(window|globalThis|global)\.[A-Za-z_$][\w$]*\s*=\s*(window|globalThis|global)\.[A-Za-z_$][\w$]*\s*;?",
        cleaned,
    )
    object_assign_alias = re.search(
        r"(window|globalThis|global)\.[A-Za-z_$][\w$]*\s*=\s*Object\.assign\(\{\}\s*,\s*(window|globalThis|global)\.[A-Za-z_$][\w$]*\s*\|\|\s*\{\}\s*\)\s*;?",
        cleaned,
    )
    return function_count <= 1 and bool(direct_alias or object_assign_alias)

def _check_features_no_forward_only_files(features_dir: Path) -> Tuple[bool, dict]:
    if not features_dir.exists():
        return True, {"scanned": 0, "forwardOnlyFiles": [], "note": "js/features 已完全收敛删除"}

    forward_only_files: List[str] = []
    scanned = 0
    for js_path in sorted(features_dir.rglob("*.js")):
        scanned += 1
        try:
            source = js_path.read_text(encoding="utf-8")
        except Exception as exc:  # pragma: no cover - defensive guard
            return False, {"error": f"读取失败：{js_path}: {exc}"}
        if _is_forward_only_js_source(source):
            forward_only_files.append(str(js_path.relative_to(REPO_ROOT)).replace("\\", "/"))

    return len(forward_only_files) == 0, {
        "scannedCount": scanned,
        "forwardOnlyFiles": forward_only_files,
    }

def _check_index_css_convergence(index_path: Path) -> Tuple[bool, dict]:
    try:
        source = index_path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取失败：{exc}"}

    css_hrefs = _extract_css_hrefs_from_html(source)
    allowed = {
        "css/main.css",
        "css/heroui-bridge.css",
        "css/theme-switcher-scroll.css",
        "css/onboarding.css",
        "css/vocab-reader.css",
    }
    unexpected = sorted([href for href in css_hrefs if href not in allowed])
    missing_required = sorted([href for href in allowed if href not in css_hrefs])

    passed = not unexpected and not missing_required
    return passed, {
        "cssLinks": css_hrefs,
        "unexpectedCssLinks": unexpected,
        "missingRequiredCssLinks": missing_required,
    }

def _check_build_bundles_no_deleted_refs(build_script: Path) -> Tuple[bool, dict]:
    removed_scripts = [
        "js/features/session/examSessionService.js",
        "js/features/session/sessionFeature.js",
        "js/features/app/app-init.js",
        "js/features/practice/practice-sync.js",
        "js/features/overview/overview-runtime.js",
        "js/runtime/mainRuntime.js",
        "js/runtime/legacyPublicAPI.js",
        "js/utils/storage.js",
        "js/core/storageProviderRegistry.js",
        "js/data/dataSources/storageDataSource.js",
        "js/data/repositories/",
        "js/data/index.js",
        "js/core/practiceRecordAPI.js",
        "js/core/backupAPI.js",
        "js/core/practiceStore.js",
        "js/utils/stateSerializer.js",
        "js/utils/simpleStorageWrapper.js",
        "js/core/scoreStorage.js",
        "js/patches/runtime-fixes.js",
    ]
    try:
        source = build_script.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取失败：{exc}"}

    stale_refs = sorted([item for item in removed_scripts if item in source])
    return len(stale_refs) == 0, {
        "checkedRemovedScripts": removed_scripts,
        "staleRefs": stale_refs,
    }


def _check_bundle_outputs_current(build_script: Path) -> Tuple[bool, dict]:
    try:
        completed = subprocess.run(
            ["node", str(build_script), "--check"],
            cwd=REPO_ROOT,
            check=False,
            capture_output=True,
            text=True,
            timeout=60,
            encoding="utf-8",
        )
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"bundle check 执行失败：{exc}"}
    output = ((completed.stdout or "") + (completed.stderr or "")).strip()
    return completed.returncode == 0, {
        "exitCode": completed.returncode,
        "output": output,
    }


def _check_v2_data_architecture() -> Tuple[bool, dict]:
    v2_modules = (
        "js/data/v2/dataCatalog.js",
        "js/data/v2/dataKernel.js",
        "js/data/v2/appData.js",
    )
    v2_bundle_names = {
        "core-foundation.bundle.js",
        "reading-page.bundle.js",
        "practice-page-enhancer.bundle.js",
        "listening-record-bridge.bundle.js",
        "listening-wrapper.bundle.js",
    }
    removed_v1_markers = (
        "js/utils/storage.js",
        "js/core/storageProviderRegistry.js",
        "js/data/dataSources/storageDataSource.js",
        "js/data/repositories/",
        "js/data/index.js",
        "js/core/practiceRecordAPI.js",
        "js/core/backupAPI.js",
        "js/core/practiceStore.js",
        "js/utils/stateSerializer.js",
        "js/utils/simpleStorageWrapper.js",
        "js/core/scoreStorage.js",
        "js/patches/runtime-fixes.js",
    )

    bundle_errors: List[str] = []
    for bundle_path in sorted((REPO_ROOT / "js" / "bundles").glob("*.bundle.js")):
        source = bundle_path.read_text(encoding="utf-8")
        expected = bundle_path.name in v2_bundle_names
        for module in v2_modules:
            count = source.count(f"/* ===== {module} ===== */")
            if count != (1 if expected else 0):
                bundle_errors.append(f"{bundle_path.name}:{module}:count={count}")
        for marker in removed_v1_markers:
            if marker in source:
                bundle_errors.append(f"{bundle_path.name}:v1={marker}")

    raw_storage_pattern = re.compile(
        r"(?<![\w$])(?:(?:window|global|globalThis)\s*\.\s*)?"
        r"(?:localStorage|sessionStorage|indexedDB)\s*(?:\.|\[|:|=|,)"
    )
    old_global_pattern = re.compile(
        r"(?:(?:window|global|globalThis|this\.win)\.)"
        r"(?:storage|persistentStore|preferenceStore|dataRepositories|PracticeRecordAPI|BackupAPI|ScoreStorage|ExternalBackupService|simpleStorageWrapper|dataIntegrityManager)\b"
        r"|\b(?:StateSerializer|StorageFacade|StorageManager|SimpleStorageWrapper|DataIntegrityManager)\b"
    )
    legacy_state_pattern = re.compile(
        r"\b(?:getExamIndexState|setExamIndexState|getPracticeRecordsState|setPracticeRecordsState)\b"
        r"|(?:window|global|globalThis)\.(?:examIndex|practiceRecords)\b"
        r"|(?:(?:window|this\.win)\.)?appStateService\.(?:get|set)(?:ExamIndex|PracticeRecords)\b"
        r"|\bstateService\.(?:get|set)(?:ExamIndex|PracticeRecords)\b"
        r"|(?:(?:window|this\.win)\.)?app\.state\.(?:examIndex|practiceRecords|exam\.index|practice\.records)\b"
        r"|(?:getState|setState)\(\s*['\"](?:exam\.index|practice\.records)['\"]"
    )
    legacy_key_names = (
        "practice_records", "practice_record_summaries", "user_stats", "active_sessions",
        "temp_practice_records", "user_settings", "system_settings", "exam_index",
        "user_achievements", "exam_index_configurations", "active_exam_index_key",
        "exam_path_map", "library_path_map", "interrupted_records", "rejected_completion_payloads",
        "ielts_sim_session", "manual_backups", "backup_settings", "export_history", "import_history",
        "vocab_words", "vocab_user_config", "vocab_active_list_id", "vocab_lists",
        "vocab_list_reading_highlights", "vocab_review_queue", "ui_preferences", "browse_sort_mode",
        "browse_frequency_filter", "browse_view_preferences_v2", "learning_goals",
        "achievement_manual_state", "practice_custom_widget", "ielts_reading_timer_preferences_v2",
        "ielts_listening_timer_preferences_v1", "suite_auto_advance_after_submit", "__ielts_test_env__",
        "namespace_test_practice",
    )
    legacy_key_alternatives = "|".join(re.escape(key) for key in legacy_key_names)
    legacy_key_pattern = re.compile(
        rf"(?P<quote>['\"`])(?:{legacy_key_alternatives}|"
        r"(?:exam_system_)?(?:(?:exam_index_|exam_path_map__|ielts_sim_draft::|vocab_list_)[^'\"`]*|practice_record_(?!recovery['\"`])[^'\"`]*))"
        r"(?P=quote)"
    )
    patterns = (
        ("raw-storage", raw_storage_pattern),
        ("old-global", old_global_pattern),
        ("legacy-state", legacy_state_pattern),
        ("legacy-key", legacy_key_pattern),
    )

    def in_region(source: str, offset: int, start_marker: str, end_marker: str) -> bool:
        start = source.rfind(start_marker, 0, offset + 1)
        if start < 0:
            return False
        end = source.find(end_marker, start + len(start_marker))
        return end < 0 or offset < end

    def is_allowed(relative: str, label: str, match: re.Match[str], line_text: str, source: str) -> bool:
        token = match.group(0)
        offset = match.start()
        if relative == "js/data/v2/dataKernel.js":
            if label == "raw-storage":
                return True
            if label == "legacy-key":
                return in_region(
                    source,
                    offset,
                    "const LEGACY_UNPREFIXED_WEB_KEYS",
                    "function clone",
                )
        if relative == "js/core/externalBackupService.js" and label == "raw-storage":
            return True
        if relative == "js/diagnostics/diagnosticStore.js" and label == "raw-storage":
            # A3 owns a separate diagnostic database and lifecycle tombstone,
            # intentionally outside learning-data transactions and backup catalogs.
            return True
        if relative == "js/core/externalBackupService.js" and label == "old-global" and "ExternalBackupService" in token:
            return True
        if relative == "js/core/siteDataReset.js" and label == "raw-storage":
            return True
        if relative == "js/core/siteDataReset.js" and label == "old-global" and "ExternalBackupService" in token:
            return True
        if relative == "js/presentation/indexInteractions.js" and label == "old-global" and "ExternalBackupService" in token:
            return "openModal" in line_text
        if relative == "js/data/v2/appData.js":
            if label == "raw-storage" and "sessionStorage" in token:
                return in_region(source, offset, "const windowSession", "async function readRecovery")
            if label == "legacy-key":
                return in_region(
                    source,
                    offset,
                    "function extractLegacyPracticeRecords",
                    "function entityRowFromLayer",
                ) or in_region(
                    source,
                    offset,
                    "const LEGACY_DOCUMENT_ALIASES",
                    "const ready = kernel.initialize",
                )

        if relative == "developer/tests/js/dataKernelV2.test.js" and label == "raw-storage":
            return True
        if relative == "developer/tests/js/dataKernelV2.test.js" and label == "legacy-key":
            return in_region(source, offset, "async function main()", "\nmain().catch")
        if relative == "developer/tests/js/legacyMigrationBrickRegression.test.js":
            if label == "raw-storage":
                return in_region(source, offset, "function harness", "async function run")
            if label == "legacy-key":
                return in_region(source, offset, "function harness", "\nrun().catch")
        if relative == "developer/tests/js/libraryManagerImportConfig.test.js" and label == "legacy-key":
            return in_region(
                source,
                offset,
                "async function testBrokenLegacyActiveLibraryFallsBackToReadingManifest",
                "\nasync function test",
            )
        if relative == "developer/tests/js/appDataV2.test.js" and label == "raw-storage":
            return True
        if relative == "developer/tests/js/dataLossBaseline.test.js" and label == "raw-storage":
            # This harness executes the real AppData/LegacyMigration boundary in a VM. Raw browser
            # storage is test-fixture infrastructure here; production and ordinary business tests
            # remain subject to the guard.
            return True
        if relative == "developer/tests/js/externalBackupServiceV2.test.js" and label == "raw-storage":
            return True
        if (
            relative == "developer/tests/js/practiceLightProjectionRenderContract.test.js"
            and label == "raw-storage"
        ):
            # This contract test boots the real dataCatalog/dataKernel/appData stack in a VM so the
            # light projection runs as production code. The in-memory localStorage/sessionStorage
            # stubs are the kernel's backing store fixture, not business access to raw storage.
            return True
        if relative == "developer/tests/js/siteDataReset.test.js" and label == "raw-storage":
            return True
        if relative == "developer/tests/js/diagnosticStore.test.js":
            if label == "raw-storage":
                return True  # Real isolated IndexedDB fault/lifecycle fixtures.
            if label == "old-global" and "ExternalBackupService" in token:
                return True  # SiteDataReset's existing backup preparation contract.
        if relative == "developer/tests/e2e/diagnostic_channel.node.js" and label == "raw-storage":
            # Isolated channel fixtures delete the dedicated diagnostic database
            # and clear storage during full reset, then check for stale recreation.
            return "indexedDB" in token or (
                token == "localStorage." and line_text.strip() == "localStorage.clear();"
                and in_region(
                    source, offset,
                    "} else if (scenario === 'reset-fresh-connection') {",
                    "} else if (scenario === 'queue-overflow-pending-ack') {",
                )
            )
        if relative == "developer/tests/e2e/full_reset_flow.py" and label == "raw-storage":
            return True
        if relative == "developer/tests/e2e/diagnostic_acceptance.node.js" and label == "raw-storage":
            # C4 faults only the diagnostics database and enumerates names after
            # the supported reset API; it never seeds raw business storage.
            return "indexedDB" in token and (
                "indexedDB.databases()" in line_text or in_region(
                    source, offset, "} else if (scenario.startsWith('storage-')) {",
                    "} else if (scenario === 'hostile-propagation-and-storm') {",
                )
            )
        if relative == "developer/tests/e2e/diagnostic_settings.node.js" and label == "raw-storage":
            # B3's isolated browser fixture verifies diagnostic deletion and
            # preservation of one unrelated key; business storage stays guarded.
            return ("learning-data-sentinel" in line_text
                    or "indexedDB.open('IELTSAtlasDiagnosticsV1'" in line_text
                    or "indexedDB.deleteDatabase = " in line_text
                    # Fault injection is confined to the diagnostic database;
                    # the retry regression checks that no deletion is attempted.
                    or ("indexedDB" in token and in_region(
                        source, offset, "await page.addInitScript(() => {",
                        "await page.reload();",
                    )))
        if relative == "developer/tests/e2e/full_reset_flow.py" and label == "old-global" and "ExternalBackupService" in token:
            return True
        if relative == "developer/tests/js/appDataV2.test.js" and label == "legacy-key":
            return in_region(
                source,
                offset,
                "async function testLegacyImportAdapterNormalizesLibraryProvenance",
                "\nasync function test",
            ) or in_region(
                source,
                offset,
                "async function testBackupBoundaryAndRestoreReplace",
                "\nasync function test",
            ) or "VALIDATION" in line_text or (
                "add(" in line_text
                and token.strip("'\"`") in {"practice_records", "system_settings"}
            )
        if relative == "developer/tests/js/practiceRecorder.test.js" and label == "legacy-key":
            return "practice_records" in line_text
        if relative == "developer/tests/e2e/fixtures/data-integrity-import-sample.json" and label == "legacy-key":
            return token.strip("'\"`") in {"practice_records", "system_settings"}

        if relative == "developer/tests/js/practiceCore.guard.test.js" and label in {"raw-storage", "old-global", "legacy-key"}:
            return True
        if relative == "developer/tests/js/unifiedReadingNotesMigration.test.js" and label == "raw-storage":
            return "doesNotMatch" in line_text
        if relative == "developer/tests/js/practiceCustomCard.test.js" and label == "legacy-key":
            return "assertNotContains" in line_text
        if relative == "developer/tests/e2e/suite_practice_flow.py" and label == "old-global":
            return "console_errors" in line_text.lower() or "storagefacade" in line_text.lower()
        return False

    candidate_paths = set((REPO_ROOT / "js").rglob("*.js"))
    tests_root = REPO_ROOT / "developer" / "tests"
    candidate_paths.update(
        path for path in tests_root.rglob("*")
        if path.is_file() and path.suffix.lower() in {".js", ".py", ".html", ".json"}
        and "reports" not in path.relative_to(tests_root).parts
    )
    candidate_paths.add(REPO_ROOT / "index.html")
    candidate_paths.update((REPO_ROOT / "templates").rglob("*.html"))
    generated_root = REPO_ROOT / "assets" / "generated"
    if generated_root.exists():
        candidate_paths.update(generated_root.rglob("*.html"))
    candidate_paths.discard(Path(__file__).resolve())

    bundle_marker_pattern = re.compile(r"/\* ===== ([^=]+?) ===== \*/")
    source_errors: List[str] = []
    test_state_errors: List[str] = []
    html_errors: List[str] = []
    seen_errors = set()
    ordered_candidates = sorted(
        candidate_paths,
        key=lambda path: ("bundles" in path.parts, path.as_posix()),
    )
    for source_path in ordered_candidates:
        if not source_path.exists() or not source_path.is_file():
            continue
        relative_path = source_path.relative_to(REPO_ROOT)
        relative = relative_path.as_posix()
        source = source_path.read_text(encoding="utf-8", errors="replace")
        bundle_markers = list(bundle_marker_pattern.finditer(source)) if "bundles" in relative_path.parts else []
        for label, pattern in patterns:
            for match in pattern.finditer(source):
                effective_relative = relative
                if bundle_markers:
                    preceding = next((marker for marker in reversed(bundle_markers) if marker.start() <= match.start()), None)
                    if preceding:
                        effective_relative = preceding.group(1).strip()
                line = source.count("\n", 0, match.start()) + 1
                line_start = source.rfind("\n", 0, match.start()) + 1
                line_end = source.find("\n", match.end())
                if line_end < 0:
                    line_end = len(source)
                line_text = source[line_start:line_end]
                if is_allowed(effective_relative, label, match, line_text, source):
                    continue
                error_key = (effective_relative, label, match.group(0), line_text.strip())
                if error_key in seen_errors:
                    continue
                seen_errors.add(error_key)
                mapped = f"=>{effective_relative}" if effective_relative != relative else ""
                detail = f"{relative}:{line}{mapped}:{label}:{match.group(0)}"
                if relative.startswith("developer/tests/"):
                    test_state_errors.append(detail)
                elif source_path.suffix.lower() == ".html":
                    html_errors.append(detail)
                else:
                    source_errors.append(detail)

    forbidden_html_scripts = v2_modules + removed_v1_markers
    html_candidates = sorted(path for path in candidate_paths if path.suffix.lower() == ".html")
    for html_path in html_candidates:
        source = html_path.read_text(encoding="utf-8", errors="replace")
        source = _strip_verified_diagnostic_bootstrap(source)
        for marker in forbidden_html_scripts:
            if marker in source:
                html_errors.append(f"{html_path.relative_to(REPO_ROOT)}:{marker}")

    injection_source = (REPO_ROOT / "js" / "app" / "examSessionMixin.js").read_text(encoding="utf-8")
    listening_wrapper_guard = "doc.documentElement.dataset.listeningWrapper === 'true'" in injection_source
    passed = not bundle_errors and not source_errors and not test_state_errors and not html_errors and listening_wrapper_guard
    return passed, {
        "bundleErrors": bundle_errors[:100],
        "sourceErrors": source_errors[:100],
        "testStateErrors": test_state_errors[:100],
        "htmlErrors": html_errors[:100],
        "errorCounts": {
            "bundle": len(bundle_errors),
            "source": len(source_errors),
            "tests": len(test_state_errors),
            "html": len(html_errors),
        },
        "listeningWrapperGuard": listening_wrapper_guard,
    }

def _check_optional_listening_assets_not_bundled(build_script: Path, core_bundle: Path) -> Tuple[bool, dict]:
    try:
        build_source = build_script.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取 build-bundles 失败：{exc}"}

    forbidden_inputs = [
        "assets/generated/listening-exams/manifest.js",
        "assets/generated/listening-exams/listening-index.compat.js",
    ]
    build_hits = sorted([item for item in forbidden_inputs if item in build_source])
    bundle_hits: List[str] = []
    if core_bundle.exists():
        try:
            core_source = core_bundle.read_text(encoding="utf-8")
        except Exception as exc:  # pragma: no cover - defensive guard
            return False, {"error": f"读取 core-foundation bundle 失败：{exc}"}
        bundle_forbidden = [
            "global.__LISTENING_EXAM_MANIFEST__ = ",
            "global.listeningExamIndex = [",
            "/* ===== assets/generated/listening-exams/listening-index.compat.js ===== */",
        ]
        bundle_hits = sorted([item for item in bundle_forbidden if item in core_source])

    passed = not build_hits and not bundle_hits
    return passed, {
        "forbiddenBuildInputs": build_hits,
        "forbiddenCoreBundlePayloads": bundle_hits,
    }


def _extract_snapshot_html(snapshot_path: Path) -> Tuple[Optional[str], str]:
    if not snapshot_path.exists():
        return None, "快照文件缺失"
    try:
        source = snapshot_path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return None, f"读取失败：{exc}"

    marker = "window.__APP_INDEX_HTML_SNAPSHOT__ = `"
    start = source.find(marker)
    if start < 0:
        return None, "未找到快照模板字面量起点"
    start += len(marker)

    end = source.rfind("`")
    if end <= start:
        return None, "未找到快照模板字面量终点"

    return source[start:end], "已提取快照 HTML"


def _check_index_script_layout(index_path: Path) -> Tuple[bool, dict]:
    try:
        source = index_path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取失败：{exc}"}

    script_srcs = _extract_script_srcs_from_html(source)
    bundle_scripts = sorted({
        src for src in script_srcs if src.startswith("js/bundles/") and src.endswith(".bundle.js")
    })
    expected_bundle_scripts = sorted([
        "js/bundles/runtime-entry.bundle.js",
        "js/bundles/core-foundation.bundle.js",
        "js/bundles/ui-shell.bundle.js",
        "js/bundles/legacy-app.bundle.js",
    ])
    legacy_entry_scripts = sorted([
        "js/main.js",
        "js/app/main-entry.js",
        "js/app.js",
    ])
    legacy_hits = sorted([src for src in script_srcs if src in legacy_entry_scripts])

    mode = "bundle" if bundle_scripts else "source"
    if mode == "bundle":
        missing_bundle_scripts = sorted(set(expected_bundle_scripts) - set(bundle_scripts))
        passed = not missing_bundle_scripts and not legacy_hits
        detail = {
            "mode": mode,
            "bundles": bundle_scripts,
            "missingBundles": missing_bundle_scripts,
            "legacyDirectHits": legacy_hits,
        }
        return passed, detail

    required_legacy_scripts = ["js/main.js", "js/app.js"]
    missing_legacy_scripts = sorted([src for src in required_legacy_scripts if src not in script_srcs])
    passed = not missing_legacy_scripts
    detail = {
        "mode": mode,
        "requiredLegacyScripts": required_legacy_scripts,
        "missingLegacyScripts": missing_legacy_scripts,
    }
    return passed, detail


def _check_index_no_inline_runtime(index_path: Path) -> Tuple[bool, dict]:
    try:
        source = index_path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取失败：{exc}"}

    source = _strip_verified_diagnostic_bootstrap(source)
    inline_event_hits = [
        {"line": line_no, "text": line.strip()}
        for line_no, line in enumerate(source.splitlines(), start=1)
        if re.search(r"\son[a-z]+\s*=", line, re.IGNORECASE)
    ]
    inline_style_blocks = [
        {"line": source.count("\n", 0, match.start()) + 1, "text": "<style>"}
        for match in re.finditer(r"<style\b", source, re.IGNORECASE)
    ]
    inline_scripts = []
    for match in re.finditer(r"<script\b([^>]*)>", source, re.IGNORECASE):
        attrs = match.group(1) or ""
        if not re.search(r"\bsrc\s*=", attrs, re.IGNORECASE):
            inline_scripts.append({
                "line": source.count("\n", 0, match.start()) + 1,
                "text": match.group(0)
            })

    passed = not inline_event_hits and not inline_style_blocks and not inline_scripts
    return passed, {
        "inlineEventHits": inline_event_hits,
        "inlineStyleBlocks": inline_style_blocks,
        "inlineScripts": inline_scripts,
    }


def _check_index_listening_filter_initially_hidden(index_path: Path) -> Tuple[bool, dict]:
    try:
        source = index_path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取失败：{exc}"}

    match = re.search(
        r"<button\b(?=[^>]*\bdata-filter-type\s*=\s*['\"]listening['\"])([^>]*)>",
        source,
        re.IGNORECASE | re.DOTALL,
    )
    if not match:
        return True, {"listeningFilterButton": "not-present"}

    attrs = match.group(1) or ""
    hidden = bool(re.search(r"(^|\s)hidden(\s|=|$)", attrs, re.IGNORECASE))
    return hidden, {
        "listeningFilterButton": "present",
        "hidden": hidden,
    }


def _check_index_snapshot_script_sync(index_path: Path, snapshot_path: Path) -> Tuple[bool, dict]:
    try:
        index_source = index_path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取 index 失败：{exc}"}

    snapshot_html, snapshot_detail = _extract_snapshot_html(snapshot_path)
    if snapshot_html is None:
        return False, {"error": snapshot_detail}

    index_scripts = sorted(set(_extract_script_srcs_from_html(index_source)))
    snapshot_scripts = sorted(set(_extract_script_srcs_from_html(snapshot_html)))
    missing_in_snapshot = sorted(set(index_scripts) - set(snapshot_scripts))
    only_in_snapshot = sorted(set(snapshot_scripts) - set(index_scripts))
    passed = not missing_in_snapshot and not only_in_snapshot
    detail = {
        "indexScriptCount": len(index_scripts),
        "snapshotScriptCount": len(snapshot_scripts),
        "missingInSnapshot": missing_in_snapshot,
        "onlyInSnapshot": only_in_snapshot,
    }
    return passed, detail


def _check_release_zip_runtime_payload() -> Tuple[bool, dict]:
    dist_dir = REPO_ROOT / "dist"
    if not dist_dir.exists():
        return True, {"skipped": True, "reason": "dist 目录缺失，跳过已生成 zip 内容检查"}

    candidates = sorted(
        dist_dir.glob("ielts-practice-*.zip"),
        key=lambda path: path.stat().st_mtime,
        reverse=True,
    )
    if not candidates:
        return True, {"skipped": True, "reason": "未找到 ielts-practice-*.zip，跳过已生成 zip 内容检查"}

    archive_path = candidates[0]
    try:
        with zipfile.ZipFile(archive_path, "r") as archive:
            names = [name.rstrip("/") for name in archive.namelist()]
            release_manifest = json.loads(archive.read("assets/generated/diagnostics/build-manifest.json"))
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取压缩包失败：{exc}", "zip": str(archive_path.relative_to(REPO_ROOT))}

    name_set = set(names)
    bundled_scripts = sorted(
        name for name in name_set
        if name.startswith(("js/bundles/", "assets/christmas-2026/")) and name.endswith(".bundle.js")
    )
    expected_bundles = sorted([
        "js/bundles/runtime-entry.bundle.js",
        "js/bundles/core-foundation.bundle.js",
        "js/bundles/ui-shell.bundle.js",
        "js/bundles/legacy-app.bundle.js",
        "js/bundles/browse.bundle.js",
        "js/bundles/practice.bundle.js",
        "js/bundles/session.bundle.js",
        "js/bundles/diagnostics.bundle.js",
        "js/bundles/more.bundle.js",
        "js/bundles/theme.bundle.js",
        "assets/christmas-2026/christmas-visual.bundle.js",
        "js/bundles/vocabulary.bundle.js",
        "js/bundles/reading-tools.bundle.js",
        "js/bundles/reading-library.bundle.js",
        "js/bundles/dictionary.bundle.js",
        "js/bundles/reading-page.bundle.js",
        "js/bundles/practice-page-enhancer.bundle.js",
        "js/bundles/listening-record-bridge.bundle.js",
        "js/bundles/listening-wrapper.bundle.js",
    ])
    missing_bundles = sorted(set(expected_bundles) - set(bundled_scripts))
    required_diagnostics = {
        "assets/generated/listening-exams/listening-practice-unified.html",
        "assets/generated/diagnostics/bootstrap-inline.js",
        "assets/generated/diagnostics/build-manifest.json", "css/incident-center.css", "assets/christmas-2026/christmas-visual.css",
    }
    missing_diagnostics = sorted(required_diagnostics - name_set)
    unexpected_bundles = sorted(set(bundled_scripts) - set(expected_bundles))
    seasonal_prefix = "assets/christmas-2026/"
    seasonal_expected = {
        entry["path"] for entry in release_manifest["inputs"] if entry["path"].startswith(seasonal_prefix)
    }
    seasonal_actual = {name for name in name_set if name.startswith(seasonal_prefix)}
    missing_seasonal = sorted(seasonal_expected - seasonal_actual)
    unexpected_seasonal = sorted(seasonal_actual - seasonal_expected)

    forbidden_templates = sorted([name for name in name_set if name == "templates" or name.startswith("templates/")])
    forbidden_listening = sorted([
        name for name in name_set
        if name == "ListeningPractice/vip" or name.startswith("ListeningPractice/vip/")
    ])
    unexpected_listening_roots = sorted([
        name for name in name_set
        if name.startswith("ListeningPractice/")
        and not any(name == f"ListeningPractice/{part}" or name.startswith(f"ListeningPractice/{part}/") for part in ("P1", "P2", "P3", "P4", "vip"))
    ])
    listening_parts_present = sorted([
        part for part in ("P1", "P2", "P3", "P4")
        if any(name == f"ListeningPractice/{part}" or name.startswith(f"ListeningPractice/{part}/") for name in name_set)
    ])
    optional_listening_generated = sorted([
        name for name in name_set
        if name == "assets/generated/listening-exams" or name.startswith("assets/generated/listening-exams/")
    ])
    optional_listening_generated_files = sorted([
        name for name in optional_listening_generated
        if name not in {"assets/generated/listening-exams",
                        "assets/generated/listening-exams/listening-practice-unified.html"}
    ])
    expected_optional_generated = {
        "assets/generated/listening-exams/manifest.js",
        "assets/generated/listening-exams/listening-index.compat.js",
    }
    optional_generated_present = set(optional_listening_generated_files)
    has_optional_listening_payload = bool(listening_parts_present)
    forbidden_default_listening_generated = (
        optional_listening_generated_files
        if not has_optional_listening_payload
        else []
    )
    missing_optional_listening_generated = sorted(
        expected_optional_generated - optional_generated_present
    ) if has_optional_listening_payload else []
    unexpected_optional_listening_generated = sorted(
        optional_generated_present - expected_optional_generated
    ) if has_optional_listening_payload else []
    forbidden_source_js = sorted([
        name for name in name_set
        if re.match(r"^js/(app|core|data|runtime|services|utils|components|presentation|views)/", name)
    ])
    forbidden_assets_py = sorted([
        name for name in name_set
        if name.startswith("assets/scripts/") and name.endswith(".py")
    ])
    forbidden_listening_video = sorted([
        name for name in name_set
        if name.startswith("ListeningPractice/") and re.search(r"\.(MOV|mov|MP4|mp4)$", name)
    ])
    forbidden_temp_office = sorted([
        name for name in name_set
        if re.search(r"(^|/)~\$[^/]*$", name)
    ])

    passed = (
        not missing_bundles
        and not missing_diagnostics
        and not unexpected_bundles
        and not missing_seasonal
        and not unexpected_seasonal
        and not forbidden_templates
        and not forbidden_listening
        and not unexpected_listening_roots
        and not forbidden_default_listening_generated
        and not missing_optional_listening_generated
        and not unexpected_optional_listening_generated
        and not forbidden_source_js
        and not forbidden_assets_py
        and not forbidden_listening_video
        and not forbidden_temp_office
    )
    detail = {
        "zip": str(archive_path.relative_to(REPO_ROOT)).replace("\\", "/"),
        "bundleCount": len(bundled_scripts),
        "missingBundles": missing_bundles,
        "missingDiagnosticRuntime": missing_diagnostics,
        "unexpectedBundles": unexpected_bundles,
        "missingSeasonalRuntime": missing_seasonal,
        "unexpectedSeasonalRuntime": unexpected_seasonal,
        "forbiddenTemplates": forbidden_templates,
        "forbiddenListeningPractice": forbidden_listening,
        "unexpectedListeningRoots": unexpected_listening_roots,
        "optionalListeningPartsPresent": listening_parts_present,
        "optionalListeningGeneratedAssets": optional_listening_generated,
        "optionalListeningGeneratedFiles": optional_listening_generated_files,
        "forbiddenDefaultListeningGeneratedAssets": forbidden_default_listening_generated,
        "missingOptionalListeningGeneratedAssets": missing_optional_listening_generated,
        "unexpectedOptionalListeningGeneratedAssets": unexpected_optional_listening_generated,
        "forbiddenSourceJs": forbidden_source_js[:20],
        "forbiddenAssetScriptsPy": forbidden_assets_py,
        "forbiddenListeningVideo": forbidden_listening_video,
        "forbiddenTempOfficeFiles": forbidden_temp_office,
    }
    return passed, detail


def _check_release_script_runtime_guards(release_script: Path) -> Tuple[bool, dict]:
    try:
        source = release_script.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取失败：{exc}"}

    required_snippets = [
        'require_entry "js/bundles/runtime-entry.bundle.js"',
        'require_entry "js/bundles/core-foundation.bundle.js"',
        'require_entry "js/bundles/ui-shell.bundle.js"',
        'require_entry "js/bundles/legacy-app.bundle.js"',
        'require_entry "js/bundles/browse.bundle.js"',
        'require_entry "js/bundles/practice.bundle.js"',
        'require_entry "js/bundles/session.bundle.js"',
        'require_entry "js/bundles/diagnostics.bundle.js"',
        'require_entry "js/bundles/more.bundle.js"',
        'require_entry "js/bundles/theme.bundle.js"',
        'require_entry "js/bundles/reading-page.bundle.js"',
        'require_entry "js/bundles/practice-page-enhancer.bundle.js"',
        'require_entry "js/bundles/listening-record-bridge.bundle.js"',
        'require_entry "js/bundles/listening-wrapper.bundle.js"',
        'require_entry "css/main.css"',
        'require_entry "css/heroui-bridge.css"',
        'require_entry "css/theme-switcher-scroll.css"',
        'require_entry "css/onboarding.css"',
        'LISTENING_EXCLUDE_PATTERNS=("assets/generated/listening-exams/" "assets/generated/listening-exams/*" "ListeningPractice/" "ListeningPractice/*")',
        'if [ "${INCLUDE_LOCAL_LISTENING:-0}" = "1" ]; then',
        'INCLUDE_LOCAL_LISTENING=1 requires both assets/generated/listening-exams/manifest.js and listening-index.compat.js',
        'if [ "${INCLUDE_LOCAL_LISTENING:-0}" = "1" ] && [ -f "assets/generated/listening-exams/manifest.js" ]; then',
        'require_entry "assets/generated/listening-exams/listening-practice-unified.html"',
        'require_entry "assets/generated/diagnostics/bootstrap-inline.js"',
        'require_entry "assets/generated/diagnostics/build-manifest.json"',
        'require_entry "css/incident-center.css"',
        'ERROR: default release contains optional listening content',
        'if [ "${INCLUDE_LOCAL_LISTENING:-0}" = "1" ] && [ -d "ListeningPractice" ]; then',
        'reject_entry_prefix "templates/"',
        'reject_entry_prefix "ListeningPractice/vip/"',
        "reject_entry_pattern '(^|/)~\\$[^/]*$'",
        "reject_entry_pattern '^ListeningPractice/.*\\.(MOV|mov|MP4|mp4)$'",
        "reject_entry_pattern '^assets/scripts/.*\\.py$'",
        "reject_entry_pattern '^js/(app|core|data|runtime|services|utils|components|presentation|views)/'",
    ]
    missing = [snippet for snippet in required_snippets if snippet not in source]
    return not missing, {"missing": missing}


def _extract_js_json_assignment(source: str, marker: str, end_marker: str) -> Any:
    start = source.find(marker)
    if start < 0:
        raise ValueError(f"missing marker: {marker}")
    start += len(marker)
    end = source.find(end_marker, start)
    if end < 0:
        raise ValueError(f"missing end marker after: {marker}")
    return json.loads(source[start:end].strip())


def _check_listening_generated_assets(index_path: Path, manifest_path: Path) -> Tuple[bool, dict]:
    if not index_path.exists() and not manifest_path.exists():
        return True, {
            "optional": True,
            "reason": "内置听力 manifest/index 未放置，默认隐藏内置听力入口",
        }
    if not index_path.exists():
        return False, {"error": "listening-index.compat.js 缺失"}
    if not manifest_path.exists():
        return False, {"error": "manifest.js 缺失"}

    try:
        index_source = index_path.read_text(encoding="utf-8")
        manifest_source = manifest_path.read_text(encoding="utf-8")
        index_entries = _extract_js_json_assignment(
            index_source,
            "global.listeningExamIndex = ",
            ";\n    global.listeningExamIndex.pathRoot",
        )
        manifest = _extract_js_json_assignment(
            manifest_source,
            "global.__LISTENING_EXAM_MANIFEST__ = ",
            ";\n})(typeof window",
        )
    except Exception as exc:
        return False, {"error": f"解析失败：{exc}"}

    if not isinstance(index_entries, list) or not isinstance(manifest, dict):
        return False, {
            "error": "听力索引结构错误",
            "indexType": type(index_entries).__name__,
            "manifestType": type(manifest).__name__,
        }

    ids: List[str] = []
    duplicate_ids: List[str] = []
    seen: set[str] = set()
    bad_paths: List[str] = []
    missing_html: List[str] = []
    missing_pdf: List[str] = []
    missing_audio: List[str] = []
    entries_without_pdf: List[str] = []
    indexed_pdf_paths: set[str] = set()
    for entry in index_entries:
        if not isinstance(entry, dict):
            bad_paths.append("<non-object-entry>")
            continue
        exam_id = str(entry.get("examId") or entry.get("id") or "")
        if exam_id in seen:
            duplicate_ids.append(exam_id)
        seen.add(exam_id)
        ids.append(exam_id)

        rel_path = str(entry.get("path") or "")
        filename = str(entry.get("filename") or "")
        pdf_filename = str(entry.get("pdfFilename") or "")
        audio = str(entry.get("audioFilename") or "")
        if (
            rel_path.startswith("ListeningPractice/")
            or not any(rel_path.startswith(f"{part}/") for part in ("P1", "P2", "P3", "P4"))
            or "/vip/" in f"/{rel_path}"
        ):
            bad_paths.append(f"{exam_id}:{rel_path}")
        if filename and not (REPO_ROOT / "ListeningPractice" / rel_path / filename).exists():
            missing_html.append(f"{rel_path}{filename}")
        if pdf_filename:
            pdf_rel = f"{rel_path}{pdf_filename}".replace("\\", "/")
            indexed_pdf_paths.add(pdf_rel)
            if not (REPO_ROOT / "ListeningPractice" / rel_path / pdf_filename).exists():
                missing_pdf.append(pdf_rel)
        elif entry.get("hasPdf") is True:
            missing_pdf.append(f"{exam_id}:hasPdf-without-pdfFilename")
        else:
            entries_without_pdf.append(f"{rel_path}{filename or exam_id}")
        if audio and not (REPO_ROOT / "ListeningPractice" / rel_path / audio).exists():
            missing_audio.append(f"{rel_path}{audio}")

    disk_pdf_paths: set[str] = set()
    listening_root = REPO_ROOT / "ListeningPractice"
    for part in ("P1", "P2", "P3", "P4"):
        part_root = listening_root / part
        if part_root.exists():
            for pdf_path in sorted(part_root.rglob("*.pdf")):
                disk_pdf_paths.add(pdf_path.relative_to(listening_root).as_posix())
    unindexed_disk_pdfs = sorted(disk_pdf_paths - indexed_pdf_paths)

    manifest_ids = set(manifest.keys())
    index_ids = set(ids)
    missing_in_manifest = sorted(index_ids - manifest_ids)
    missing_in_index = sorted(manifest_ids - index_ids)
    path_root_ok = "global.listeningExamIndex.pathRoot = 'ListeningPractice/';" in index_source

    passed = (
        len(index_entries) > 0
        and not duplicate_ids
        and not bad_paths
        and not missing_html
        and not missing_pdf
        and not unindexed_disk_pdfs
        and not missing_in_manifest
        and not missing_in_index
        and path_root_ok
    )
    return passed, {
        "indexCount": len(index_entries),
        "manifestCount": len(manifest),
        "diskPdfCount": len(disk_pdf_paths),
        "indexedPdfCount": len(indexed_pdf_paths),
        "duplicateIds": duplicate_ids[:20],
        "badPaths": bad_paths[:20],
        "missingHtml": missing_html[:20],
        "missingPdf": missing_pdf[:20],
        "unindexedDiskPdfs": unindexed_disk_pdfs[:20],
        "entriesWithoutPdf": entries_without_pdf[:20],
        "missingAudio": missing_audio[:20],
        "missingInManifest": missing_in_manifest[:20],
        "missingInIndex": missing_in_index[:20],
        "pathRootOk": path_root_ok,
    }


def _check_listening_static_bridge_coverage() -> Tuple[bool, dict]:
    listening_root = REPO_ROOT / "ListeningPractice"
    if not listening_root.exists():
        return True, {
            "skipped": True,
            "reason": "ListeningPractice 本地题源目录未放置，跳过静态 bridge 覆盖校验",
        }
    parts = ("P1", "P2", "P3", "P4")
    bridge_name = "listening-record-bridge.bundle.js"
    bridge_target = (REPO_ROOT / "js" / "bundles" / bridge_name).resolve()

    html_files: List[Path] = []
    by_part: Dict[str, int] = {}
    for part in parts:
        part_root = listening_root / part
        part_files = sorted(part_root.rglob("*.html")) if part_root.exists() else []
        by_part[part] = len(part_files)
        html_files.extend(part_files)

    missing_bridge: List[str] = []
    duplicate_bridge: List[str] = []
    missing_marker: List[str] = []
    bad_bridge_path: List[str] = []
    legacy_enhancer: List[str] = []
    bridge_after_body: List[str] = []

    bridge_script_pattern = re.compile(
        r"<script\b(?=[^>]*\bsrc\s*=\s*['\"]([^'\"]*"
        + re.escape(bridge_name)
        + r"[^'\"]*)['\"])([^>]*)>",
        re.IGNORECASE,
    )

    for html_path in html_files:
        rel_html = str(html_path.relative_to(REPO_ROOT)).replace("\\", "/")
        try:
            source = html_path.read_text(encoding="utf-8")
        except Exception as exc:  # pragma: no cover - defensive guard
            missing_bridge.append(f"{rel_html}:读取失败:{exc}")
            continue

        if "practice-page-enhancer.js" in source:
            legacy_enhancer.append(rel_html)

        bridge_matches = list(bridge_script_pattern.finditer(source))
        if not bridge_matches:
            missing_bridge.append(rel_html)
            continue
        if len(bridge_matches) > 1:
            duplicate_bridge.append(rel_html)

        first_match = bridge_matches[0]
        script_src = first_match.group(1)
        script_attrs = first_match.group(0)
        if not re.search(r"\bdata-listening-record-bridge\s*=\s*['\"]true['\"]", script_attrs, re.IGNORECASE):
            missing_marker.append(rel_html)

        clean_src = script_src.split("?", 1)[0].split("#", 1)[0]
        resolved_src = (html_path.parent / clean_src).resolve()
        if resolved_src != bridge_target:
            bad_bridge_path.append(f"{rel_html}:{script_src}")

        body_index = source.lower().rfind("</body>")
        if body_index >= 0 and first_match.start() > body_index:
            bridge_after_body.append(rel_html)

    passed = (
        len(html_files) > 0
        and not missing_bridge
        and not duplicate_bridge
        and not missing_marker
        and not bad_bridge_path
        and not legacy_enhancer
        and not bridge_after_body
    )
    return passed, {
        "htmlCount": len(html_files),
        "byPart": by_part,
        "missingBridge": missing_bridge[:20],
        "duplicateBridge": duplicate_bridge[:20],
        "missingMarker": missing_marker[:20],
        "badBridgePath": bad_bridge_path[:20],
        "legacyPracticeEnhancer": legacy_enhancer[:20],
        "bridgeAfterBody": bridge_after_body[:20],
    }


def _check_main_entry_on_demand(main_entry: Path) -> Tuple[bool, str]:
    try:
        source = main_entry.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, f"读取失败：{exc}"

    required_snippets = [
        "var STRICT_ON_DEMAND = true;",
        "if (STRICT_ON_DEMAND)",
        "bootstrapCoreDataInBackground()",
    ]
    forbidden_snippets = [
        "AppActions.preloadPracticeSuite",
        "ensureLazyGroup('practice-suite')",
        "ensureLazyGroup('browse-view')",
    ]

    missing = [snippet for snippet in required_snippets if snippet not in source]
    forbidden_hits = [snippet for snippet in forbidden_snippets if snippet in source]

    if missing or forbidden_hits:
        detail = {
            "missing": missing,
            "forbiddenHits": forbidden_hits,
        }
        return False, detail
    return True, "严格按需配置存在，未发现旧启动预加载片段"


def _check_app_js_non_blocking_boot(app_js: Path) -> Tuple[bool, str]:
    try:
        source = app_js.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, f"读取失败：{exc}"

    has_boot_signal = "appCoreReady" in source and "dispatchEvent(new CustomEvent('appCoreReady'))" in source
    blocks_on_browse = "browseReady" in source or "awaitBrowse" in source

    if not has_boot_signal:
        return False, "缺少 appCoreReady 收口事件"
    if blocks_on_browse:
        return False, "仍检测到 browseReady/awaitBrowse 启动阻塞逻辑"
    return True, "未检测到 browseReady 阻塞，且包含 appCoreReady 收口事件"


def _check_lazy_loader_dedupe(loader_path: Path) -> Tuple[bool, str]:
    try:
        source = loader_path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, f"读取失败：{exc}"

    required_snippets = [
        "function findExistingScriptTag(url)",
        "var existing = findExistingScriptTag(requestUrl);",
        "scriptStatus[url] = 'loaded';",
    ]
    missing = [snippet for snippet in required_snippets if snippet not in source]
    if missing:
        return False, {"missing": missing}
    return True, "已检测到静态脚本去重逻辑"


def _check_settings_tools_split() -> Tuple[bool, dict]:
    build_script = REPO_ROOT / "scripts" / "build-bundles.mjs"
    lazy_loader = REPO_ROOT / "js" / "runtime" / "lazyLoader.js"
    boot_fallbacks = REPO_ROOT / "js" / "boot-fallbacks.js"
    exam_actions = REPO_ROOT / "js" / "app" / "examActions.js"

    try:
        build_source = build_script.read_text(encoding="utf-8")
        loader_source = lazy_loader.read_text(encoding="utf-8")
        fallback_source = boot_fallbacks.read_text(encoding="utf-8")
        actions_source = exam_actions.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, {"error": f"读取失败：{exc}"}

    required = {
        "loaderCompatibilityGroup": "manifest['settings-tools'] = [];" in loader_source,
        "loaderDependency": "dependencies['settings-tools'] = ['state-core'];" in loader_source,
        "moreUsesStateCore": "dependencies['more-tools'] = ['state-core'];" in loader_source,
        "diagnosticsUsesStateCore": "dependencies['diagnostics-tools'] = ['state-core'];" in loader_source,
        "fallbackUsesAppDataBackups": "AppData.backups" in fallback_source,
        "fallbackImportBackupAfterPreview": (
            fallback_source.find("const preview = await window.AppData.backups.previewImport")
            < fallback_source.find("const backup = await window.AppData.backups.create({ type: 'pre-import' })")
            < fallback_source.find("const result = await window.AppData.backups.commitImport")
        ),
        "examActionsUsesAppDataBackups": "AppData.backups" in actions_source,
    }

    forbidden = {
        "buildSettingsBundle": "'js/bundles/settings.bundle.js'" in build_source,
        "dataIntegrityManager": "DataIntegrityManager" in (build_source + fallback_source + actions_source),
        "dataBackupManager": "DataBackupManager" in (build_source + fallback_source + actions_source),
        "moreDependsOnSettings": "dependencies['more-tools'] = ['state-core', 'settings-tools'];" in loader_source,
        "diagnosticsDependsOnSettings": "dependencies['diagnostics-tools'] = ['state-core', 'settings-tools'];" in loader_source,
    }

    passed = all(required.values()) and not any(forbidden.values())
    return passed, {
        "required": required,
        "forbidden": forbidden,
    }


def _check_practice_recorder_synthetic_guard(recorder_path: Path) -> Tuple[bool, str]:
    try:
        source = recorder_path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, f"读取失败：{exc}"

    required_snippets = [
        "isSyntheticSessionAllowed(payload",
        "活动会话缺失，生产环境拒绝合成数据保存",
        "recordRejectedCompletionPayload",
    ]
    missing = [snippet for snippet in required_snippets if snippet not in source]
    if missing:
        return False, {"missing": missing}
    return True, "已检测到生产环境 synthetic 会话保护逻辑"


def _collect_exam_app_methods(app_dir: Path) -> List[str]:
    pattern = re.compile(r"^\s{8}(?:async\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*\(", re.MULTILINE)
    reserved = {"if", "for", "while", "switch", "catch", "function", "return"}
    methods = set()

    source_paths = [app_dir.parent / "app.js", *sorted(app_dir.glob("*Mixin.js"))]
    for mixin_path in source_paths:
        try:
            content = mixin_path.read_text(encoding="utf-8")
        except Exception:  # pragma: no cover - defensive guard
            continue

        for name in pattern.findall(content):
            if name in reserved:
                continue
            methods.add(name)

    return sorted(methods)


def _extract_js_function_body(source: str, function_name: str) -> Optional[str]:
    pattern = re.compile(
        rf"(?:async\s+)?function\s+{re.escape(function_name)}\s*\([^)]*\)\s*\{{",
        re.MULTILINE,
    )
    match = pattern.search(source)
    if not match:
        return None

    index = match.end()
    depth = 1
    length = len(source)
    body_chars: List[str] = []
    in_single = False
    in_double = False
    in_backtick = False
    escape = False

    while index < length and depth > 0:
        ch = source[index]

        if escape:
            body_chars.append(ch)
            escape = False
        elif ch == "\\":
            body_chars.append(ch)
            if in_single or in_double or in_backtick:
                escape = True
        elif in_single:
            body_chars.append(ch)
            if ch == "'":
                in_single = False
        elif in_double:
            body_chars.append(ch)
            if ch == '"':
                in_double = False
        elif in_backtick:
            body_chars.append(ch)
            if ch == "`":
                in_backtick = False
        else:
            if ch == "'":
                in_single = True
                body_chars.append(ch)
            elif ch == '"':
                in_double = True
                body_chars.append(ch)
            elif ch == "`":
                in_backtick = True
                body_chars.append(ch)
            elif ch == "{":
                depth += 1
                body_chars.append(ch)
            elif ch == "}":
                depth -= 1
                if depth == 0:
                    break
                body_chars.append(ch)
            else:
                body_chars.append(ch)

        index += 1

    if depth != 0:
        return None

    return "".join(body_chars)


def _check_js_function_definition(source: str, function_name: str) -> Tuple[bool, str]:
    pattern = re.compile(
        rf"(function\s+{re.escape(function_name)}\s*\(|(?:const|let|var)\s+{re.escape(function_name)}\s*=)",
        re.MULTILINE,
    )
    exists = bool(pattern.search(source))
    detail = "已检测到定义" if exists else "缺少函数定义"
    return exists, detail


def _check_js_body_forbidden(source: str, function_name: str, forbidden: str) -> Tuple[bool, str]:
    body = _extract_js_function_body(source, function_name)
    if body is None:
        return False, "未找到函数定义"
    if forbidden in body:
        return False, f"发现禁止片段：{forbidden}"
    return True, "未发现禁止片段"


def _check_window_load_library_shim(source: str) -> Tuple[bool, str]:
    """
    Prevent regressions where window.loadLibrary self-calls and causes a stack overflow.
    Expect the shim to delegate to loadLibraryInternal and avoid calling loadLibrary() directly.
    """
    pattern = re.compile(
        r"window\.loadLibrary\s*=\s*function\s*\([^)]*\)\s*\{(?P<body>[\s\S]*?)\}",
        re.MULTILINE,
    )
    match = pattern.search(source)
    if not match:
        return False, "未找到 window.loadLibrary 定义"

    body = match.group("body")
    if "loadLibraryInternal" not in body:
        return False, "未转发到 loadLibraryInternal，可能存在自递归风险"

    recursive_call = re.search(r"\bloadLibrary(?!Internal)\s*\(", body)
    if recursive_call:
        return False, "检测到对 loadLibrary 的直接调用，可能触发自递归"

    return True, "已转发到 loadLibraryInternal，未检测到自递归"


def _check_resolve_exam_base_path(source: str) -> Tuple[bool, dict]:
    body = _extract_js_function_body(source, "resolveExamBasePath")
    if body is None:
        return False, {"error": "未找到 resolveExamBasePath 定义"}

    required_snippets = {
        "mergeRootWithFallback": "需要通过 mergeRootWithFallback 合并根路径",
        "normalizedRelative && normalizedRelative.startsWith(normalizedRoot)": "需要检测重复根前缀",
        "combined = normalizedRoot + normalizedRelative": "需要组合根目录和相对路径",
    }
    missing = [desc for snippet, desc in required_snippets.items() if snippet not in body]
    passed = not missing
    detail = {
        "checked": list(required_snippets.keys()),
        "missing": missing,
    }
    return passed, detail


def _check_metadata_field(path: Path, keyword: str = "pathRoot") -> Tuple[bool, str]:
    try:
        text = path.read_text(encoding="utf-8")
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, f"读取失败：{exc}"

    if keyword in text:
        return True, f"检测到 {keyword} 元数据"
    return False, f"缺少 {keyword} 元数据"


def _check_json_path_map(path: Path) -> Tuple[bool, str]:
    if not path.exists():
        return False, "路径映射文件缺失"
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:  # pragma: no cover - defensive guard
        return False, f"读取失败：{exc}"

    reading_root = (((payload or {}).get("reading") or {}).get("root"))
    listening_root = (((payload or {}).get("listening") or {}).get("root"))
    if isinstance(reading_root, str) and reading_root.strip() and isinstance(listening_root, str) and listening_root.strip():
        return True, "检测到 reading/listening 路径映射"
    return False, "路径映射缺少 reading/listening root"


def _extract_registered_payload(path: Path) -> Optional[dict]:
    try:
        text = path.read_text(encoding="utf-8")
    except Exception:
        return None

    match = re.search(
        r"register\(\s*['\"]([^'\"]+)['\"]\s*,\s*(\{[\s\S]*\})\s*\)\s*;",
        text,
        re.MULTILINE,
    )
    if not match:
        return None

    try:
        payload = json.loads(match.group(2))
    except json.JSONDecodeError:
        payload = _extract_registered_payload_via_node(path)
        if not payload:
            payload = _extract_registered_payload_from_js_object(match.group(2))
    return payload if isinstance(payload, dict) else None


def _extract_registered_payload_via_node(path: Path) -> Optional[dict]:
    script = r"""
const fs = require('fs');
const vm = require('vm');
const file = process.argv[1];
const source = fs.readFileSync(file, 'utf8');
let payload = null;
const registry = {
  register(id, data) {
    payload = data || null;
  }
};
const sandbox = {
  console: { log() {}, warn() {}, error() {}, info() {} },
  __READING_EXAM_DATA__: registry,
  __READING_EXPLANATION_DATA__: registry
};
sandbox.window = sandbox;
sandbox.globalThis = sandbox;
vm.runInNewContext(source, sandbox, { filename: file, timeout: 1000 });
process.stdout.write(JSON.stringify(payload));
"""
    try:
        completed = subprocess.run(
            ["node", "-e", script, str(path)],
            cwd=str(REPO_ROOT),
            capture_output=True,
            text=True,
            encoding="utf-8",
            timeout=5,
            check=False,
        )
    except Exception:
        return None
    if completed.returncode != 0:
        return None
    try:
        payload = json.loads(completed.stdout or "null")
    except Exception:
        return None
    return payload if isinstance(payload, dict) else None


def _extract_registered_payload_from_js_object(source: str) -> Optional[dict]:
    exam_match = re.search(r"\bexamId\s*:\s*['\"]([^'\"]+)['\"]", source)
    if not exam_match:
        return None

    payload: Dict[str, object] = {"examId": exam_match.group(1)}

    title_match = re.search(r"\btitle\s*:\s*['\"]([^'\"]+)['\"]", source)
    if title_match:
        payload["meta"] = {"title": title_match.group(1)}

    display_map_match = re.search(r"\bquestionDisplayMap\s*:\s*\{([\s\S]*?)\}\s*,", source)
    if display_map_match:
        display_map: Dict[str, str] = {}
        for key, value in re.findall(r"\b(q\d+)\s*:\s*['\"]([^'\"]+)['\"]", display_map_match.group(1)):
            display_map[key] = value
        if display_map:
            payload["questionDisplayMap"] = display_map

    order_match = re.search(r"\bquestionOrder\s*:\s*\[([\s\S]*?)\]\s*,", source)
    if order_match:
        order = re.findall(r"['\"](q\d+)['\"]", order_match.group(1))
        if order:
            payload["questionOrder"] = order

    return payload


def _normalize_title_for_similarity(title: str) -> str:
    lowered = (title or "").strip().lower()
    lowered = re.sub(r"\s+", " ", lowered)
    lowered = re.sub(r"[^0-9a-z\u4e00-\u9fff ]+", "", lowered)
    return lowered.strip()


def _extract_exam_question_range(exam_payload: dict) -> Optional[Tuple[int, int]]:
    display_map = exam_payload.get("questionDisplayMap")
    if isinstance(display_map, dict):
        numeric_values = []
        for value in display_map.values():
            try:
                numeric_values.append(int(str(value).strip()))
            except Exception:
                continue
        if numeric_values:
            return min(numeric_values), max(numeric_values)

    question_order = exam_payload.get("questionOrder")
    if isinstance(question_order, list):
        numeric_values = []
        for item in question_order:
            match = re.match(r"^q(\d+)$", str(item).strip(), re.IGNORECASE)
            if match:
                numeric_values.append(int(match.group(1)))
        if numeric_values:
            return min(numeric_values), max(numeric_values)
    return None


def _extract_explanation_question_range(explanation_payload: dict) -> Optional[Tuple[int, int]]:
    question_sections = explanation_payload.get("questionExplanations")
    if not isinstance(question_sections, list):
        return None
    starts: List[int] = []
    ends: List[int] = []
    for section in question_sections:
        if not isinstance(section, dict):
            continue
        question_range = section.get("questionRange")
        if not isinstance(question_range, dict):
            continue
        start = question_range.get("start")
        end = question_range.get("end")
        if isinstance(start, int) and isinstance(end, int):
            starts.append(start)
            ends.append(end)
    if not starts or not ends:
        return None
    return min(starts), max(ends)


def _check_reading_explanation_alignment() -> Tuple[bool, dict]:
    exams_dir = REPO_ROOT / "assets" / "generated" / "reading-exams"
    explanations_dir = REPO_ROOT / "assets" / "generated" / "reading-explanations"
    if not exams_dir.exists() or not explanations_dir.exists():
        return False, {"error": "reading-exams 或 reading-explanations 目录缺失"}

    exam_payloads: Dict[str, dict] = {}
    explanation_payloads: Dict[str, dict] = {}
    manifest_missing_scripts: List[str] = []
    manifest_unregistered_scripts: List[str] = []

    for exam_file in sorted(exams_dir.glob("*.js")):
        payload = _extract_registered_payload(exam_file)
        if not payload:
            continue
        exam_id = str(payload.get("examId") or "").strip()
        if exam_id:
            exam_payloads[exam_id] = payload

    for explanation_file in sorted(explanations_dir.glob("*.js")):
        payload = _extract_registered_payload(explanation_file)
        if not payload:
            continue
        exam_id = str(payload.get("examId") or "").strip()
        if exam_id:
            explanation_payloads[exam_id] = payload

    manifest_path = explanations_dir / "manifest.js"
    try:
        manifest = _extract_js_json_assignment(
            manifest_path.read_text(encoding="utf-8"),
            "global.__READING_EXPLANATION_MANIFEST__ = ",
            ";\n})(typeof window",
        )
    except Exception as exc:
        return False, {"error": f"解析 reading-explanations manifest 失败：{exc}"}

    if not isinstance(manifest, dict):
        return False, {"error": "reading-explanations manifest 结构错误"}

    for exam_id, entry in manifest.items():
        if not isinstance(entry, dict):
            manifest_unregistered_scripts.append(f"{exam_id}:<non-object-entry>")
            continue
        script = str(entry.get("script") or "").strip()
        if not script:
            manifest_missing_scripts.append(f"{exam_id}:<empty-script>")
            continue
        script_path = (explanations_dir / script).resolve()
        if not script_path.exists():
            manifest_missing_scripts.append(f"{exam_id}:{script}")
            continue
        if str(entry.get("examId") or exam_id).strip() not in explanation_payloads:
            manifest_unregistered_scripts.append(f"{exam_id}:{script}")

    missing_explanations = sorted([exam_id for exam_id in exam_payloads.keys() if exam_id not in explanation_payloads])
    mismatches: List[dict] = []

    for exam_id, explanation in explanation_payloads.items():
        exam = exam_payloads.get(exam_id)
        if not exam:
            mismatches.append({
                "examId": exam_id,
                "reason": "explanation_orphan",
                "detail": "存在解析，但找不到同 examId 的阅读题目",
            })
            continue

        exam_meta = exam.get("meta") if isinstance(exam.get("meta"), dict) else {}
        explanation_meta = explanation.get("meta") if isinstance(explanation.get("meta"), dict) else {}
        exam_title = str(exam_meta.get("title") or "")
        explanation_title = str(explanation_meta.get("title") or "")
        normalized_exam_title = _normalize_title_for_similarity(exam_title)
        normalized_explanation_title = _normalize_title_for_similarity(explanation_title)
        similarity = SequenceMatcher(None, normalized_exam_title, normalized_explanation_title).ratio()
        if normalized_exam_title and normalized_explanation_title and similarity < 0.45:
            mismatches.append({
                "examId": exam_id,
                "reason": "title_similarity_low",
                "detail": {
                    "examTitle": exam_title,
                    "explanationTitle": explanation_title,
                    "similarity": round(similarity, 3),
                },
            })

        exam_range = _extract_exam_question_range(exam)
        explanation_range = _extract_explanation_question_range(explanation)
        if exam_range and explanation_range:
            exam_start, exam_end = exam_range
            exp_start, exp_end = explanation_range
            overlap_start = max(exam_start, exp_start)
            overlap_end = min(exam_end, exp_end)
            has_overlap = overlap_start <= overlap_end
            if not has_overlap:
                mismatches.append({
                    "examId": exam_id,
                    "reason": "question_range_mismatch",
                    "detail": {
                        "examRange": [exam_start, exam_end],
                        "explanationRange": [exp_start, exp_end],
                    },
                })

    passed = not mismatches and not manifest_missing_scripts and not manifest_unregistered_scripts
    detail = {
        "examCount": len(exam_payloads),
        "explanationCount": len(explanation_payloads),
        "manifestCount": len(manifest),
        "manifestMissingScripts": manifest_missing_scripts[:20],
        "manifestUnregisteredScripts": manifest_unregistered_scripts[:20],
        "missingExplanations": len(missing_explanations),
        "mismatchCount": len(mismatches),
        "mismatches": mismatches[:20],
    }
    return passed, detail


def _format_result(name: str, passed: bool, detail: str) -> dict:
    return {
        "name": name,
        "status": "pass" if passed else "fail",
        "detail": detail,
    }


def _ensure_exists(path: Path) -> Tuple[bool, str]:
    exists = path.exists()
    return exists, ("已找到" if exists else "文件缺失")


def _run_json_subprocess(
    command: List[str],
    timeout: int,
    *,
    env: Optional[Dict[str, str]] = None,
    parse_mode: str = "stdout",
) -> Tuple[bool, Any]:
    try:
        completed = subprocess.run(
            command,
            check=True,
            capture_output=True,
            text=True,
            timeout=timeout,
            env=env,
            encoding="utf-8"
        )
    except subprocess.TimeoutExpired:
        return False, f"执行超时（{timeout}秒）"
    except subprocess.CalledProcessError as exc:
        output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
        return False, f"执行失败: {output_text.strip()}"

    if parse_mode == "last-line":
        output_lines = [line.strip() for line in (completed.stdout or "").splitlines() if line.strip()]
        parse_target = output_lines[-1] if output_lines else ""
    else:
        parse_target = (completed.stdout or "").strip() or (completed.stderr or "").strip()

    try:
        payload = json.loads(parse_target or "{}")
    except json.JSONDecodeError as parse_error:
        return False, f"输出解析失败: {parse_error}"
    return True, payload


def run_checks() -> Tuple[List[dict], bool]:
    results: List[dict] = []
    all_passed = True

    main_entry = REPO_ROOT / "js" / "app" / "main-entry.js"

    # Core entry point presence
    index_file = REPO_ROOT / "index.html"
    passed, detail = _ensure_exists(index_file)
    results.append(_format_result("index.html 存在性", passed, detail))
    all_passed &= passed
    if passed:
        script_layout_passed, script_layout_detail = _check_index_script_layout(index_file)
        results.append(_format_result("index.html 脚本入口形态守卫", script_layout_passed, script_layout_detail))
        all_passed &= script_layout_passed

        inline_runtime_passed, inline_runtime_detail = _check_index_no_inline_runtime(index_file)
        results.append(_format_result("index.html 禁止内联运行时", inline_runtime_passed, inline_runtime_detail))
        all_passed &= inline_runtime_passed

        listening_filter_hidden_passed, listening_filter_hidden_detail = _check_index_listening_filter_initially_hidden(index_file)
        results.append(_format_result("index.html 听力入口初始隐藏守卫", listening_filter_hidden_passed, listening_filter_hidden_detail))
        all_passed &= listening_filter_hidden_passed

        css_convergence_passed, css_convergence_detail = _check_index_css_convergence(index_file)
        results.append(_format_result("index.html CSS 收敛守卫", css_convergence_passed, css_convergence_detail))
        all_passed &= css_convergence_passed

    features_dir = REPO_ROOT / "js" / "features"
    feature_convergence_passed, feature_convergence_detail = _check_features_no_forward_only_files(features_dir)
    results.append(_format_result("js/features 禁止转发-only 文件", feature_convergence_passed, feature_convergence_detail))
    all_passed &= feature_convergence_passed

    build_script = REPO_ROOT / "scripts" / "build-bundles.mjs"
    build_ref_passed, build_ref_detail = _check_build_bundles_no_deleted_refs(build_script)
    results.append(_format_result("build-bundles 删除脚本引用守卫", build_ref_passed, build_ref_detail))
    all_passed &= build_ref_passed
    bundle_current_passed, bundle_current_detail = _check_bundle_outputs_current(build_script)
    results.append(_format_result("bundle 产物原文同步守卫", bundle_current_passed, bundle_current_detail))
    all_passed &= bundle_current_passed
    diagnostic_runtime_passed, diagnostic_runtime_detail = _run_json_subprocess(
        ["node", str(REPO_ROOT / "scripts/verify-diagnostic-release.mjs"), str(REPO_ROOT)], timeout=30,
    )
    results.append(_format_result("Diagnostic release runtime and mappings", diagnostic_runtime_passed, diagnostic_runtime_detail))
    all_passed &= diagnostic_runtime_passed
    v2_arch_passed, v2_arch_detail = _check_v2_data_architecture()
    results.append(_format_result("v2 数据架构唯一入口守卫", v2_arch_passed, v2_arch_detail))
    all_passed &= v2_arch_passed
    optional_listening_bundle_passed, optional_listening_bundle_detail = _check_optional_listening_assets_not_bundled(
        build_script,
        REPO_ROOT / "js" / "bundles" / "core-foundation.bundle.js",
    )
    results.append(_format_result("内置听力索引禁止硬打包守卫", optional_listening_bundle_passed, optional_listening_bundle_detail))
    all_passed &= optional_listening_bundle_passed
    release_script_passed, release_script_detail = _check_release_script_runtime_guards(REPO_ROOT / "developer" / "release.sh")
    results.append(_format_result("Release 脚本运行时守卫", release_script_passed, release_script_detail))
    all_passed &= release_script_passed
    release_zip_passed, release_zip_detail = _check_release_zip_runtime_payload()
    results.append(_format_result("Release ZIP 运行时内容守卫", release_zip_passed, release_zip_detail))
    all_passed &= release_zip_passed

    # Static regression harnesses should start with a doctype for consistent rendering
    static_html_files = sorted((REPO_ROOT / "developer" / "tests").glob("*.html"))
    for html_path in static_html_files:
        passed, detail = _check_html_doctype(html_path)
        results.append(_format_result(f"{html_path.name} Doctype", passed, detail))
        all_passed &= passed

    # End-to-end runner integrity checks
    e2e_runner = REPO_ROOT / "developer" / "tests" / "e2e" / "app-e2e-runner.html"
    passed, detail = _ensure_exists(e2e_runner)
    results.append(_format_result("E2E runner 文件存在性", passed, detail))
    all_passed &= passed

    if passed:
        runner_checks = {
            "包含 app-frame iframe": 'id="app-frame"',
            "声明 sandbox 权限": 'sandbox="allow-scripts allow-same-origin allow-forms allow-downloads allow-popups"',
        }
        for label, snippet in runner_checks.items():
            check_passed, check_detail = _check_contains(e2e_runner, snippet)
            results.append(_format_result(f"E2E runner: {label}", check_passed, check_detail))
            all_passed &= check_passed

        required_scripts = [
            REPO_ROOT / "developer" / "tests" / "js" / "e2e" / name
            for name in ("indexSnapshot.js", "bootstrapAppFrame.js", "appE2ETest.js")
        ]
        for script_path in required_scripts:
            script_passed, script_detail = _ensure_exists(script_path)
            results.append(_format_result(f"E2E 依赖 {script_path.name}", script_passed, script_detail))
            all_passed &= script_passed
        snapshot_path = REPO_ROOT / "developer" / "tests" / "js" / "e2e" / "indexSnapshot.js"
        snapshot_sync_passed, snapshot_sync_detail = _check_index_snapshot_script_sync(index_file, snapshot_path)
        results.append(_format_result("E2E 快照脚本清单与 index 同步", snapshot_sync_passed, snapshot_sync_detail))
        all_passed &= snapshot_sync_passed

        fixture_path = REPO_ROOT / "developer" / "tests" / "e2e" / "fixtures" / "data-integrity-import-sample.json"
        fixture_passed, fixture_detail = _ensure_exists(fixture_path)
        results.append(_format_result("E2E 导入样例数据", fixture_passed, fixture_detail))
        all_passed &= fixture_passed

        app_data_test = REPO_ROOT / "developer" / "tests" / "js" / "appDataV2.test.js"
        if app_data_test.exists():
            for api_name in ("previewImport", "commitImport", "restore"):
                snippet_passed, snippet_detail = _check_contains(app_data_test, api_name)
                results.append(_format_result(f"AppData v2 导入恢复契约: {api_name}", snippet_passed, snippet_detail))
                all_passed &= snippet_passed

        interaction_path = REPO_ROOT / "developer" / "tests" / "js" / "e2e" / "interactionTargets.js"
        targets, detail = _load_interaction_targets(interaction_path)
        targets_passed = targets is not None
        results.append(_format_result("E2E 交互目标配置", targets_passed, detail))
        all_passed &= targets_passed

        if targets_passed:
            structure = _parse_app_structure(index_file)
            nav_dom = sorted(set(structure.nav_views))
            nav_config = sorted(set(targets["mainNavigationViews"]))
            nav_missing_in_config = sorted(set(nav_dom) - set(nav_config))
            nav_missing_in_dom = sorted(set(nav_config) - set(nav_dom))
            nav_passed = not nav_missing_in_config and not nav_missing_in_dom
            nav_detail = {
                "dom": nav_dom,
                "config": nav_config,
                "domOnly": nav_missing_in_config,
                "configOnly": nav_missing_in_dom,
            }
            results.append(_format_result("导航视图覆盖", nav_passed, nav_detail))
            all_passed &= nav_passed

            settings_dom = sorted(set(structure.settings_button_ids))
            settings_config = sorted(set(targets["settingsButtonIds"]))
            settings_missing_in_config = sorted(set(settings_dom) - set(settings_config))
            settings_missing_in_dom = sorted(set(settings_config) - set(settings_dom))
            settings_passed = not settings_missing_in_config and not settings_missing_in_dom
            settings_detail = {
                "dom": settings_dom,
                "config": settings_config,
                "domOnly": settings_missing_in_config,
                "configOnly": settings_missing_in_dom,
            }
            results.append(_format_result("设置按钮覆盖", settings_passed, settings_detail))
            all_passed &= settings_passed

    reading_e2e = REPO_ROOT / "developer" / "tests" / "e2e" / "reading_single_flow.py"
    reading_exists, reading_detail = _ensure_exists(reading_e2e)
    results.append(_format_result("Reading 单篇 E2E 脚本存在性", reading_exists, reading_detail))
    all_passed &= reading_exists
    if reading_exists:
        reading_checks = {
            "校验主链路 openExam": "window.app.openExam",
            "禁止 fallback 路径": "fallback_hits",
            "禁止 synthetic 路径": "synthetic_hits",
        }
        for label, snippet in reading_checks.items():
            check_passed, check_detail = _check_contains(reading_e2e, snippet)
            results.append(_format_result(f"Reading 单篇 E2E: {label}", check_passed, check_detail))
            all_passed &= check_passed

    browse_toggle_e2e = REPO_ROOT / "developer" / "tests" / "e2e" / "browse_preference_toggle_flow.py"
    browse_toggle_exists, browse_toggle_detail = _ensure_exists(browse_toggle_e2e)
    results.append(_format_result("Browse 偏好切换 E2E 脚本存在性", browse_toggle_exists, browse_toggle_detail))
    all_passed &= browse_toggle_exists
    if browse_toggle_exists:
        browse_toggle_checks = {
            "校验触发按钮": "browse-title-trigger",
            "校验红点显隐": "browse-title-dot",
            "校验偏好写回": "AppData.preferences.getBrowse",
        }
        for label, snippet in browse_toggle_checks.items():
            check_passed, check_detail = _check_contains(browse_toggle_e2e, snippet)
            results.append(_format_result(f"Browse 偏好切换 E2E: {label}", check_passed, check_detail))
            all_passed &= check_passed

    reading_e2e_node = REPO_ROOT / "developer" / "tests" / "e2e" / "reading_single_flow.node.js"
    reading_node_exists, reading_node_detail = _ensure_exists(reading_e2e_node)
    results.append(_format_result("Reading 单篇 E2E Node 回退脚本", reading_node_exists, reading_node_detail))
    all_passed &= reading_node_exists
    if reading_node_exists:
        node_checks = {
            "校验主链路 openExam": "window.app.openExam",
            "禁止 fallback 路径": "fallbackHits",
            "禁止 synthetic 路径": "syntheticHits",
        }
        for label, snippet in node_checks.items():
            check_passed, check_detail = _check_contains(reading_e2e_node, snippet)
            results.append(_format_result(f"Reading Node 回退: {label}", check_passed, check_detail))
            all_passed &= check_passed

    unified_e2e_runner = REPO_ROOT / "developer" / "tests" / "e2e" / "e2e_runner.py"
    unified_exists, unified_detail = _ensure_exists(unified_e2e_runner)
    results.append(_format_result("Unified E2E Runner 存在性", unified_exists, unified_detail))
    all_passed &= unified_exists
    if unified_exists:
        unified_checks = {
            "包含 browse_preference_toggle_flow": "browse_preference_toggle_flow.py",
            "包含 reading_single_flow": "reading_single_flow.py",
            "包含 suite_practice_flow": "suite_practice_flow.py",
            "输出统一报告": "e2e-unified-report.json",
        }
        for label, snippet in unified_checks.items():
            check_passed, check_detail = _check_contains(unified_e2e_runner, snippet)
            results.append(_format_result(f"Unified E2E Runner: {label}", check_passed, check_detail))
            all_passed &= check_passed

    v2_data_layer_files = [
        REPO_ROOT / "js" / "data" / "v2" / name
        for name in ("dataCatalog.js", "dataKernel.js", "appData.js")
    ]
    removed_migration = REPO_ROOT / "js" / "data" / "v2" / "legacyMigration.js"
    if removed_migration.exists():
        results.append(_format_result(
            "v2 不得保留 legacyMigration.js",
            False,
            {"path": str(removed_migration.relative_to(REPO_ROOT))}
        ))
        all_passed = False
    else:
        results.append(_format_result("v2 不得保留 legacyMigration.js", True, {"absent": True}))
    for path in v2_data_layer_files:
        file_passed, file_detail = _ensure_exists(path)
        results.append(_format_result(f"v2 数据层资产 {path.name}", file_passed, file_detail))
        all_passed &= file_passed

    removed_v1_data_files = [
        REPO_ROOT / relative_path
        for relative_path in (
            "js/utils/storage.js",
            "js/core/storageProviderRegistry.js",
            "js/data/dataSources/storageDataSource.js",
            "js/data/repositories/baseRepository.js",
            "js/data/repositories/dataRepositoryRegistry.js",
            "js/data/repositories/practiceRepository.js",
            "js/data/repositories/settingsRepository.js",
            "js/data/repositories/backupRepository.js",
            "js/data/repositories/metaRepository.js",
            "js/data/index.js",
            "js/core/practiceRecordAPI.js",
            "js/core/backupAPI.js",
            "js/core/practiceStore.js",
            "js/utils/stateSerializer.js",
            "js/utils/simpleStorageWrapper.js",
            "js/core/scoreStorage.js",
            "js/patches/runtime-fixes.js",
        )
    ]
    for path in removed_v1_data_files:
        file_passed = not path.exists()
        results.append(_format_result(
            f"v1 数据层已清退 {path.name}",
            file_passed,
            "文件不存在" if file_passed else f"旧架构文件仍存在: {path}",
        ))
        all_passed &= file_passed
    on_demand_ok, on_demand_detail = _check_main_entry_on_demand(main_entry)
    results.append(_format_result("main-entry 严格按需启动策略", on_demand_ok, on_demand_detail))
    all_passed &= on_demand_ok

    app_js_path = REPO_ROOT / "js" / "app.js"
    app_boot_ok, app_boot_detail = _check_app_js_non_blocking_boot(app_js_path)
    results.append(_format_result("app.js 不等待 browseReady", app_boot_ok, app_boot_detail))
    all_passed &= app_boot_ok

    lazy_loader_path = REPO_ROOT / "js" / "runtime" / "lazyLoader.js"
    dedupe_ok, dedupe_detail = _check_lazy_loader_dedupe(lazy_loader_path)
    results.append(_format_result("lazyLoader 静态脚本去重", dedupe_ok, dedupe_detail))
    all_passed &= dedupe_ok

    settings_split_ok, settings_split_detail = _check_settings_tools_split()
    results.append(_format_result("settings-tools 拆包守卫", settings_split_ok, settings_split_detail))
    all_passed &= settings_split_ok

    practice_recorder_path = REPO_ROOT / "js" / "core" / "practiceRecorder.js"
    synthetic_guard_ok, synthetic_guard_detail = _check_practice_recorder_synthetic_guard(practice_recorder_path)
    results.append(_format_result("PracticeRecorder 生产 synthetic 保护", synthetic_guard_ok, synthetic_guard_detail))
    all_passed &= synthetic_guard_ok

    main_js_path = REPO_ROOT / "js" / "main.js"
    resource_core_path = REPO_ROOT / "js" / "core" / "resourceCore.js"
    main_js_exists, main_js_detail = _ensure_exists(main_js_path)
    results.append(_format_result("main.js 存在性", main_js_exists, main_js_detail))
    all_passed &= main_js_exists

    resource_core_exists, resource_core_detail = _ensure_exists(resource_core_path)
    results.append(_format_result("resourceCore.js 存在性", resource_core_exists, resource_core_detail))
    all_passed &= resource_core_exists

    main_js_source: Optional[str] = None
    resource_core_source: Optional[str] = None
    if main_js_exists:
        try:
            main_js_source = main_js_path.read_text(encoding="utf-8")
        except Exception as exc:  # pragma: no cover - defensive guard
            read_detail = f"读取失败：{exc}"
            results.append(_format_result("main.js 读取", False, read_detail))
            all_passed = False
    if resource_core_exists:
        try:
            resource_core_source = resource_core_path.read_text(encoding="utf-8")
        except Exception as exc:  # pragma: no cover - defensive guard
            read_detail = f"读取失败：{exc}"
            results.append(_format_result("resourceCore.js 读取", False, read_detail))
            all_passed = False

    if main_js_source is not None:
        switch_passed, switch_detail = _check_js_body_forbidden(main_js_source, "switchLibraryConfig", "confirm(")
        results.append(_format_result("switchLibraryConfig 禁止 confirm", switch_passed, switch_detail))
        all_passed &= switch_passed

        delete_confirm_passed, delete_confirm_detail = _check_js_body_forbidden(main_js_source, "deleteLibraryConfig", "confirm(")
        results.append(_format_result("deleteLibraryConfig 禁止原生 confirm", delete_confirm_passed, delete_confirm_detail))
        all_passed &= delete_confirm_passed

        shim_passed, shim_detail = _check_window_load_library_shim(main_js_source)
        results.append(_format_result("loadLibrary 全局 shim 防递归", shim_passed, shim_detail))
        all_passed &= shim_passed

        internal_passed, internal_detail = _check_js_function_definition(main_js_source, "loadLibraryInternal")
        results.append(_format_result("loadLibraryInternal 定义存在性", internal_passed, internal_detail))
        all_passed &= internal_passed

    if resource_core_source is not None:
        for helper_name in ("buildOverridePathMap", "mergeRootWithFallback"):
            helper_passed, helper_detail = _check_js_function_definition(resource_core_source, helper_name)
            results.append(_format_result(f"ResourceCore {helper_name} 定义存在性", helper_passed, helper_detail))
            all_passed &= helper_passed

        resolve_passed, resolve_detail = _check_resolve_exam_base_path(resource_core_source)
        results.append(_format_result("ResourceCore resolveExamBasePath 路径组合逻辑", resolve_passed, resolve_detail))
        all_passed &= resolve_passed

    reading_manifest = REPO_ROOT / "assets" / "generated" / "reading-exams" / "manifest.js"
    reading_manifest_passed, reading_manifest_detail = _ensure_exists(reading_manifest)
    results.append(_format_result("reading-exams manifest.js 存在性", reading_manifest_passed, reading_manifest_detail))
    all_passed &= reading_manifest_passed

    path_map_path = REPO_ROOT / "assets" / "data" / "path-map.json"
    path_map_passed, path_map_detail = _check_json_path_map(path_map_path)
    results.append(_format_result("path-map.json 路径映射", path_map_passed, path_map_detail))
    all_passed &= path_map_passed

    listening_assets_passed, listening_assets_detail = _check_listening_generated_assets(
        REPO_ROOT / "assets" / "generated" / "listening-exams" / "listening-index.compat.js",
        REPO_ROOT / "assets" / "generated" / "listening-exams" / "manifest.js",
    )
    results.append(_format_result("Listening generated 索引结构", listening_assets_passed, listening_assets_detail))
    all_passed &= listening_assets_passed

    listening_bridge_passed, listening_bridge_detail = _check_listening_static_bridge_coverage()
    results.append(_format_result("Listening 静态 bridge 覆盖守卫", listening_bridge_passed, listening_bridge_detail))
    all_passed &= listening_bridge_passed

    lazy_loader_path = REPO_ROOT / "js" / "runtime" / "lazyLoader.js"
    if lazy_loader_path.exists():
        lazy_loader_source = lazy_loader_path.read_text(encoding="utf-8")
        legacy_listening_ref_absent = "assets/scripts/listening-exam-data.js" not in lazy_loader_source
        results.append(_format_result(
            "lazyLoader 已移除 listening-exam-data.js 依赖",
            legacy_listening_ref_absent,
            "未检测到旧 listening 数据脚本引用" if legacy_listening_ref_absent else "仍检测到旧 listening 数据脚本引用",
        ))
        all_passed &= legacy_listening_ref_absent

    explanation_alignment_passed, explanation_alignment_detail = _check_reading_explanation_alignment()
    results.append(_format_result("阅读题目-解析一致性校验", explanation_alignment_passed, explanation_alignment_detail))
    all_passed &= explanation_alignment_passed

    practice_fixture = REPO_ROOT / "templates" / "ci-practice-fixtures" / "analysis-of-fear.html"
    fixture_exists, fixture_detail = _ensure_exists(practice_fixture)
    results.append(_format_result("练习页面测试模板存在性", fixture_exists, fixture_detail))
    all_passed &= fixture_exists

    if fixture_exists:
        fixture_doctype, doctype_detail = _check_html_doctype(practice_fixture)
        results.append(_format_result("练习模板 Doctype", fixture_doctype, doctype_detail))
        all_passed &= fixture_doctype

        fixture_checks = {
            "包含 PRACTICE_COMPLETE 消息": "PRACTICE_COMPLETE",
            "包含 practicePageEnhancer 钩子": "practicePageEnhancer"
        }
        for label, snippet in fixture_checks.items():
            check_passed, check_detail = _check_contains(practice_fixture, snippet)
            results.append(_format_result(f"练习模板: {label}", check_passed, check_detail))
            all_passed &= check_passed

    e2e_suite = REPO_ROOT / "developer" / "tests" / "js" / "e2e" / "appE2ETest.js"
    bulk_test_passed, bulk_test_detail = _check_contains(e2e_suite, "练习历史批量删除")
    results.append(_format_result("E2E 批量删除测试覆盖", bulk_test_passed, bulk_test_detail))
    all_passed &= bulk_test_passed

    contract_path = REPO_ROOT / "developer" / "tests" / "fixtures" / "exam_app_method_contract.json"
    contract_exists, contract_detail = _ensure_exists(contract_path)
    results.append(_format_result("Mixin 方法契约文件", contract_exists, contract_detail))
    all_passed &= contract_exists

    if contract_exists:
        try:
            raw_contract = contract_path.read_text(encoding="utf-8")
            expected_methods = json.loads(raw_contract)
            if not isinstance(expected_methods, list):
                raise ValueError("契约数据不是列表")
            expected_set = set(expected_methods)
        except Exception as exc:  # pragma: no cover - defensive guard
            results.append(_format_result("Mixin 方法契约覆盖", False, f"无法解析契约：{exc}"))
            all_passed = False
        else:
            actual_methods = set(_collect_exam_app_methods(REPO_ROOT / "js" / "app"))
            missing = sorted(expected_set - actual_methods)
            extras = sorted(actual_methods - expected_set)
            coverage_passed = len(missing) == 0
            coverage_detail = {
                "expectedCount": len(expected_set),
                "actualCount": len(actual_methods),
                "missing": missing,
                "extras": extras,
            }
            results.append(_format_result("Mixin 方法契约覆盖", coverage_passed, coverage_detail))
            all_passed &= coverage_passed

    sanitizer_test = REPO_ROOT / "developer" / "tests" / "js" / "answerSanitizer.test.js"
    if sanitizer_test.exists():
        try:
            completed_sanitizer = subprocess.run(
                ["node", str(sanitizer_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            sanitizer_passed = False
            sanitizer_detail = f"执行失败: {((exc.stdout or '') + (exc.stderr or '') + str(exc)).strip()}"
        else:
            sanitizer_passed = True
            sanitizer_detail = (completed_sanitizer.stdout or "").strip() or "已执行"
        results.append(_format_result("AnswerSanitizer 单元测试", sanitizer_passed, sanitizer_detail))
        all_passed &= sanitizer_passed
    else:
        results.append(_format_result("AnswerSanitizer 单元测试", False, "测试脚本缺失"))
        all_passed = False

    suite_flow_test = REPO_ROOT / "developer" / "tests" / "js" / "suiteModeFlow.test.js"
    if suite_flow_test.exists():
        try:
            completed = subprocess.run(
                ["node", str(suite_flow_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            result_detail = f"执行失败: {output_text.strip()}"
            suite_passed = False
        else:
            raw_output = (completed.stdout or "").strip() or (completed.stderr or "").strip()
            try:
                payload = json.loads(raw_output or "{}")
            except json.JSONDecodeError as parse_error:
                suite_passed = False
                result_detail = f"输出解析失败: {parse_error}"
            else:
                suite_passed = payload.get("status") == "pass"
                result_detail = payload.get("detail", payload)
        results.append(_format_result("套题模式首篇衔接测试", suite_passed, result_detail))
        all_passed &= suite_passed
    else:
        results.append(_format_result("套题模式首篇衔接测试", False, "测试脚本缺失"))
        all_passed = False

    suite_regression_test = REPO_ROOT / "developer" / "tests" / "js" / "suiteModeRegression.test.js"
    if suite_regression_test.exists():
        suite_regression_ok, suite_regression_payload = _run_json_subprocess(
            ["node", str(suite_regression_test)],
            timeout=60,
            parse_mode="last-line",
        )
        if not suite_regression_ok:
            suite_regression_passed = False
            suite_regression_detail = suite_regression_payload
        else:
            suite_regression_passed = suite_regression_payload.get("status") == "pass"
            suite_regression_detail = suite_regression_payload.get("detail", suite_regression_payload)
        results.append(_format_result("套题模式状态机回归测试", suite_regression_passed, suite_regression_detail))
        all_passed &= suite_regression_passed
    else:
        results.append(_format_result("套题模式状态机回归测试", False, "测试脚本缺失"))
        all_passed = False

    suite_recovery_test = REPO_ROOT / "developer" / "tests" / "js" / "suiteSessionRecoveryV2.test.js"
    if suite_recovery_test.exists():
        suite_recovery_ok, suite_recovery_payload = _run_json_subprocess(
            ["node", str(suite_recovery_test)],
            timeout=60,
            parse_mode="last-line",
        )
        if not suite_recovery_ok:
            suite_recovery_passed = False
            suite_recovery_detail = suite_recovery_payload
        else:
            suite_recovery_passed = suite_recovery_payload.get("status") == "pass"
            suite_recovery_detail = suite_recovery_payload.get("detail", suite_recovery_payload)
        results.append(_format_result("Suite recovery regression", suite_recovery_passed, suite_recovery_detail))
        all_passed &= suite_recovery_passed
    else:
        results.append(_format_result("Suite recovery regression", False, "Test script missing"))
        all_passed = False

    simulation_nb_drag_test = REPO_ROOT / "developer" / "tests" / "e2e" / "simulation_nb_drag_regression.py"
    if simulation_nb_drag_test.exists():
        try:
            completed_sim_nb_drag = subprocess.run(
                [sys.executable, str(simulation_nb_drag_test)],
                check=True,
                capture_output=True,
                text=True,
                timeout=240,
                encoding="utf-8"
            )
        except subprocess.TimeoutExpired:
            sim_nb_drag_passed = False
            sim_nb_drag_detail = "执行超时（240秒）"
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            sim_nb_drag_passed = False
            sim_nb_drag_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_sim_nb_drag = (completed_sim_nb_drag.stdout or "").strip() or (completed_sim_nb_drag.stderr or "").strip()
            try:
                sim_nb_drag_payload = json.loads(raw_sim_nb_drag or "{}")
            except json.JSONDecodeError as parse_error:
                sim_nb_drag_passed = False
                sim_nb_drag_detail = f"输出解析失败: {parse_error}"
            else:
                sim_nb_drag_passed = sim_nb_drag_payload.get("status") == "pass"
                sim_nb_drag_detail = sim_nb_drag_payload.get("detail", sim_nb_drag_payload)
        results.append(_format_result("模拟模式 NB 拖拽回灌回归测试", sim_nb_drag_passed, sim_nb_drag_detail))
        all_passed &= sim_nb_drag_passed
    else:
        results.append(_format_result("模拟模式 NB 拖拽回灌回归测试", False, "测试脚本缺失"))
        all_passed = False

    simulation_roundtrip_restore_test = REPO_ROOT / "developer" / "tests" / "e2e" / "simulation_roundtrip_restore_regression.py"
    if simulation_roundtrip_restore_test.exists():
        try:
            completed_sim_roundtrip_restore = subprocess.run(
                [sys.executable, str(simulation_roundtrip_restore_test)],
                check=True,
                capture_output=True,
                text=True,
                timeout=360,
                encoding="utf-8"
            )
        except subprocess.TimeoutExpired:
            sim_roundtrip_restore_passed = False
            sim_roundtrip_restore_detail = "执行超时（360秒）"
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            sim_roundtrip_restore_passed = False
            sim_roundtrip_restore_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_sim_roundtrip_restore = (completed_sim_roundtrip_restore.stdout or "").strip() or (completed_sim_roundtrip_restore.stderr or "").strip()
            try:
                sim_roundtrip_restore_payload = json.loads(raw_sim_roundtrip_restore or "{}")
            except json.JSONDecodeError as parse_error:
                sim_roundtrip_restore_passed = False
                sim_roundtrip_restore_detail = f"输出解析失败: {parse_error}"
            else:
                sim_roundtrip_restore_passed = sim_roundtrip_restore_payload.get("status") == "pass"
                sim_roundtrip_restore_detail = sim_roundtrip_restore_payload.get("detail", sim_roundtrip_restore_payload)
        results.append(_format_result("模拟模式切题回灌回归测试", sim_roundtrip_restore_passed, sim_roundtrip_restore_detail))
        all_passed &= sim_roundtrip_restore_passed
    else:
        results.append(_format_result("模拟模式切题回灌回归测试", False, "测试脚本缺失"))
        all_passed = False

    unified_submit_readonly_test = REPO_ROOT / "developer" / "tests" / "e2e" / "unified_submit_readonly_regression.py"
    if unified_submit_readonly_test.exists():
        try:
            completed_unified_submit = subprocess.run(
                [sys.executable, str(unified_submit_readonly_test)],
                check=True,
                capture_output=True,
                text=True,
                timeout=240,
                encoding="utf-8"
            )
        except subprocess.TimeoutExpired:
            unified_submit_passed = False
            unified_submit_detail = "执行超时（240秒）"
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            unified_submit_passed = False
            unified_submit_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_unified_submit = (completed_unified_submit.stdout or "").strip() or (completed_unified_submit.stderr or "").strip()
            try:
                unified_submit_payload = json.loads(raw_unified_submit or "{}")
            except json.JSONDecodeError as parse_error:
                unified_submit_passed = False
                unified_submit_detail = f"输出解析失败: {parse_error}"
            else:
                unified_submit_passed = unified_submit_payload.get("status") == "pass"
                unified_submit_detail = unified_submit_payload.get("detail", unified_submit_payload)
        results.append(_format_result("统一阅读提交只读高亮回归测试", unified_submit_passed, unified_submit_detail))
        all_passed &= unified_submit_passed
    else:
        results.append(_format_result("统一阅读提交只读高亮回归测试", False, "测试脚本缺失"))
        all_passed = False

    unified_lock_regression_test = REPO_ROOT / "developer" / "tests" / "js" / "unifiedReadingLockRegression.test.js"
    if unified_lock_regression_test.exists():
        try:
            completed_unified_lock = subprocess.run(
                ["node", str(unified_lock_regression_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            unified_lock_passed = False
            unified_lock_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_unified_lock = (completed_unified_lock.stdout or "").strip() or (completed_unified_lock.stderr or "").strip()
            try:
                unified_lock_payload = json.loads(raw_unified_lock or "{}")
            except json.JSONDecodeError as parse_error:
                unified_lock_passed = False
                unified_lock_detail = f"输出解析失败: {parse_error}"
            else:
                unified_lock_passed = unified_lock_payload.get("status") == "pass"
                unified_lock_detail = unified_lock_payload.get("detail", unified_lock_payload)
        results.append(_format_result("统一阅读锁定与退出静态回归测试", unified_lock_passed, unified_lock_detail))
        all_passed &= unified_lock_passed
    else:
        results.append(_format_result("统一阅读锁定与退出静态回归测试", False, "测试脚本缺失"))
        all_passed = False

    inline_fallback_test = REPO_ROOT / "developer" / "tests" / "js" / "suiteInlineFallback.test.js"
    if inline_fallback_test.exists():
        try:
            completed_inline = subprocess.run(
                ["node", str(inline_fallback_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            inline_passed = False
            inline_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_inline_output = (completed_inline.stdout or "").strip() or (completed_inline.stderr or "").strip()
            try:
                inline_payload = json.loads(raw_inline_output or "{}")
            except json.JSONDecodeError as parse_error:
                inline_passed = False
                inline_detail = f"输出解析失败: {parse_error}"
            else:
                inline_passed = inline_payload.get("status") == "pass"
                inline_detail = inline_payload.get("detail", inline_payload)
        results.append(_format_result("套题模式内联注入测试", inline_passed, inline_detail))
        all_passed &= inline_passed
    else:
        results.append(_format_result("套题模式内联注入测试", False, "测试脚本缺失"))
        all_passed = False

    # Full library record matching test
    full_library_test = REPO_ROOT / "developer" / "tests" / "js" / "fullLibraryRecordMatching.test.js"
    if full_library_test.exists():
        try:
            completed_full_lib = subprocess.run(
                ["node", str(full_library_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            full_lib_passed = False
            full_lib_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_full_lib_output = (completed_full_lib.stdout or "").strip() or (completed_full_lib.stderr or "").strip()
            try:
                full_lib_payload = json.loads(raw_full_lib_output or "{}")
            except json.JSONDecodeError as parse_error:
                full_lib_passed = False
                full_lib_detail = f"输出解析失败: {parse_error}"
            else:
                full_lib_passed = full_lib_payload.get("status") == "pass"
                full_lib_detail = full_lib_payload.get("detail", full_lib_payload)
        results.append(_format_result("全量题库记录匹配测试", full_lib_passed, full_lib_detail))
        all_passed &= full_lib_passed
    else:
        results.append(_format_result("全量题库记录匹配测试", False, "测试脚本缺失"))
        all_passed = False

    v2_data_tests = [
        ("DataKernel v2 行为测试", REPO_ROOT / "developer" / "tests" / "js" / "dataKernelV2.test.js"),
        ("AppData v2 领域测试", REPO_ROOT / "developer" / "tests" / "js" / "appDataV2.test.js"),
        ("v2 本地磁盘备份测试", REPO_ROOT / "developer" / "tests" / "js" / "externalBackupServiceV2.test.js"),
        ("站点全量重置测试", REPO_ROOT / "developer" / "tests" / "js" / "siteDataReset.test.js"),
        ("v2 数据丢失底线测试", REPO_ROOT / "developer" / "tests" / "js" / "dataLossBaseline.test.js"),
        (
            "练习记录 light 投影与渲染过滤契约测试",
            REPO_ROOT / "developer" / "tests" / "js" / "practiceLightProjectionRenderContract.test.js",
        ),
    ]
    for test_name, test_path in v2_data_tests:
        if not test_path.exists():
            results.append(_format_result(test_name, False, "测试脚本缺失"))
            all_passed = False
            continue
        try:
            completed_v2 = subprocess.run(
                ["node", str(test_path)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8",
                timeout=180,
            )
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
            output_text = (getattr(exc, "stdout", "") or "") + (getattr(exc, "stderr", "") or "") + str(exc)
            v2_passed = False
            v2_detail = f"执行失败: {output_text.strip()}"
        else:
            v2_passed = True
            output_text = (completed_v2.stdout or "").strip() or (completed_v2.stderr or "").strip()
            v2_detail = output_text.splitlines()[-1] if output_text else "通过"
        results.append(_format_result(test_name, v2_passed, v2_detail))
        all_passed &= v2_passed

    security_regression_tests = [
        (
            "听力 bridge 纯数据解析安全测试",
            REPO_ROOT / "developer" / "tests" / "js" / "listeningRecordBridgeParser.test.js",
        ),
        (
            "听力 bridge INIT 前提交与 ACK 重试协议测试",
            REPO_ROOT / "developer" / "tests" / "js" / "listeningRecordBridgeProtocol.test.js",
        ),
        (
            "阅读高亮生词 requestId ACK/FAILED 测试",
            REPO_ROOT / "developer" / "tests" / "js" / "reviewHighlightDictionaryProtocol.test.js",
        ),
        (
            "自动化 UA 不得隐式开启 synthetic 测试环境",
            REPO_ROOT / "developer" / "tests" / "js" / "environmentDetector.test.js",
        ),
        (
            "宿主窗口消息 origin/source/token 负向测试",
            REPO_ROOT / "developer" / "tests" / "js" / "readingAnnotationHostProtocol.test.js",
        ),
        (
            "统一阅读子窗控制消息负向测试",
            REPO_ROOT / "developer" / "tests" / "js" / "unifiedReadingPageInlineSuiteRegression.test.js",
        ),
    ]
    for test_name, test_path in security_regression_tests:
        if not test_path.exists():
            results.append(_format_result(test_name, False, "测试脚本缺失"))
            all_passed = False
            continue
        test_passed, test_detail = _run_json_subprocess(
            ["node", str(test_path)],
            timeout=30,
            parse_mode="last-line",
        )
        results.append(_format_result(test_name, test_passed, test_detail))
        all_passed &= test_passed

    full_reset_browser_test = REPO_ROOT / "developer" / "tests" / "e2e" / "full_reset_flow.py"
    if full_reset_browser_test.exists():
        try:
            completed_full_reset = subprocess.run(
                [sys.executable, str(full_reset_browser_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8",
                timeout=120,
            )
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as exc:
            output_text = (getattr(exc, "stdout", "") or "") + (getattr(exc, "stderr", "") or "") + str(exc)
            full_reset_passed = False
            full_reset_detail = f"执行失败: {output_text.strip()}"
        else:
            full_reset_passed = True
            output_text = (completed_full_reset.stdout or "").strip() or (completed_full_reset.stderr or "").strip()
            full_reset_detail = output_text.splitlines()[-1] if output_text else "通过"
        results.append(_format_result("浏览器全量重置与 GPL 回归测试", full_reset_passed, full_reset_detail))
        all_passed &= full_reset_passed
    else:
        results.append(_format_result("浏览器全量重置与 GPL 回归测试", False, "测试脚本缺失"))
        all_passed = False

    practice_stress_test = REPO_ROOT / "developer" / "tests" / "js" / "practiceRecordStress.test.js"
    if practice_stress_test.exists():
        try:
            completed_practice_stress = subprocess.run(
                ["node", str(practice_stress_test), "--ci"],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            practice_stress_passed = False
            practice_stress_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_practice_stress_output = (completed_practice_stress.stdout or "").strip() or (completed_practice_stress.stderr or "").strip()
            try:
                practice_stress_payload = json.loads(raw_practice_stress_output or "{}")
            except json.JSONDecodeError as parse_error:
                practice_stress_passed = False
                practice_stress_detail = f"输出解析失败: {parse_error}"
            else:
                practice_stress_passed = practice_stress_payload.get("status") == "pass"
                practice_stress_detail = practice_stress_payload.get("detail", practice_stress_payload)
        results.append(_format_result("练习记录与批注压力测试", practice_stress_passed, practice_stress_detail))
        all_passed &= practice_stress_passed
    else:
        results.append(_format_result("练习记录与批注压力测试", False, "测试脚本缺失"))
        all_passed = False

    practice_recorder_test = REPO_ROOT / "developer" / "tests" / "js" / "practiceRecorder.test.js"
    if practice_recorder_test.exists():
        try:
            completed_practice_recorder = subprocess.run(
                ["node", str(practice_recorder_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            practice_recorder_passed = False
            practice_recorder_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_practice_recorder_output = (completed_practice_recorder.stdout or "").strip() or (completed_practice_recorder.stderr or "").strip()
            try:
                practice_recorder_payload = json.loads(raw_practice_recorder_output or "{}")
            except json.JSONDecodeError as parse_error:
                practice_recorder_passed = False
                practice_recorder_detail = f"输出解析失败: {parse_error}"
            else:
                practice_recorder_passed = practice_recorder_payload.get("status") == "pass"
                practice_recorder_detail = practice_recorder_payload.get("detail", practice_recorder_payload)
        results.append(_format_result("PracticeRecorder 单元测试", practice_recorder_passed, practice_recorder_detail))
        all_passed &= practice_recorder_passed
    else:
        results.append(_format_result("PracticeRecorder 单元测试", False, "测试脚本缺失"))
        all_passed = False

    practice_custom_card_test = REPO_ROOT / "developer" / "tests" / "js" / "practiceCustomCard.test.js"
    if practice_custom_card_test.exists():
        try:
            completed_practice_custom_card = subprocess.run(
                ["node", str(practice_custom_card_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            practice_custom_card_passed = False
            practice_custom_card_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_practice_custom_card_output = (completed_practice_custom_card.stdout or "").strip() or (completed_practice_custom_card.stderr or "").strip()
            try:
                practice_custom_card_payload = json.loads(raw_practice_custom_card_output or "{}")
            except json.JSONDecodeError as parse_error:
                practice_custom_card_passed = False
                practice_custom_card_detail = f"输出解析失败: {parse_error}"
            else:
                practice_custom_card_passed = practice_custom_card_payload.get("status") == "pass"
                practice_custom_card_detail = practice_custom_card_payload.get("detail", practice_custom_card_payload)
        results.append(_format_result("Practice 自定义卡片守卫", practice_custom_card_passed, practice_custom_card_detail))
        all_passed &= practice_custom_card_passed
    else:
        results.append(_format_result("Practice 自定义卡片守卫", False, "测试脚本缺失"))
        all_passed = False

    vocab_store_test = REPO_ROOT / "developer" / "tests" / "js" / "vocabStore.test.js"
    if vocab_store_test.exists():
        try:
            completed_vocab_store = subprocess.run(
                ["node", str(vocab_store_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            vocab_store_passed = False
            vocab_store_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_vocab_store_output = (completed_vocab_store.stdout or "").strip() or (completed_vocab_store.stderr or "").strip()
            try:
                vocab_store_payload = json.loads(raw_vocab_store_output or "{}")
            except json.JSONDecodeError as parse_error:
                vocab_store_passed = False
                vocab_store_detail = f"输出解析失败: {parse_error}"
            else:
                vocab_store_passed = vocab_store_payload.get("status") == "pass"
                vocab_store_detail = vocab_store_payload.get("detail", vocab_store_payload)
        results.append(_format_result("VocabStore 错词释义补全测试", vocab_store_passed, vocab_store_detail))
        all_passed &= vocab_store_passed
    else:
        results.append(_format_result("VocabStore 错词释义补全测试", False, "测试脚本缺失"))
        all_passed = False

    resource_core_test = REPO_ROOT / "developer" / "tests" / "js" / "resourceCore.test.js"
    if resource_core_test.exists():
        try:
            completed_resource_core = subprocess.run(
                ["node", str(resource_core_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            resource_core_passed = False
            resource_core_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_resource_core_output = (completed_resource_core.stdout or "").strip() or (completed_resource_core.stderr or "").strip()
            try:
                resource_core_payload = json.loads(raw_resource_core_output or "{}")
            except json.JSONDecodeError as parse_error:
                resource_core_passed = False
                resource_core_detail = f"输出解析失败: {parse_error}"
            else:
                resource_core_passed = resource_core_payload.get("status") == "pass"
                resource_core_detail = resource_core_payload.get("detail", resource_core_payload)
        results.append(_format_result("ResourceCore 单元测试", resource_core_passed, resource_core_detail))
        all_passed &= resource_core_passed
    else:
        results.append(_format_result("ResourceCore 单元测试", False, "测试脚本缺失"))
        all_passed = False

    library_discovery_test = REPO_ROOT / "developer" / "tests" / "js" / "libraryDiscovery.test.js"
    if library_discovery_test.exists():
        library_discovery_passed, library_discovery_detail = _run_json_subprocess(
            ["node", str(library_discovery_test)],
            timeout=30,
        )
        if library_discovery_passed:
            library_discovery_passed = library_discovery_detail.get("status") == "pass"
            library_discovery_detail = library_discovery_detail.get("detail", library_discovery_detail)
        results.append(_format_result("LibraryDiscovery 动态题库识别测试", library_discovery_passed, library_discovery_detail))
        all_passed &= library_discovery_passed
    else:
        results.append(_format_result("LibraryDiscovery 动态题库识别测试", False, "测试脚本缺失"))
        all_passed = False

    library_manager_import_test = REPO_ROOT / "developer" / "tests" / "js" / "libraryManagerImportConfig.test.js"
    if library_manager_import_test.exists():
        library_manager_import_passed, library_manager_import_detail = _run_json_subprocess(
            ["node", str(library_manager_import_test)],
            timeout=30,
        )
        if library_manager_import_passed:
            library_manager_import_passed = library_manager_import_detail.get("status") == "pass"
            library_manager_import_detail = library_manager_import_detail.get("detail", library_manager_import_detail)
        results.append(_format_result("LibraryManager 导入配置隔离测试", library_manager_import_passed, library_manager_import_detail))
        all_passed &= library_manager_import_passed
    else:
        results.append(_format_result("LibraryManager 导入配置隔离测试", False, "测试脚本缺失"))
        all_passed = False

    browse_controller_test = REPO_ROOT / "developer" / "tests" / "js" / "browseController.test.js"
    if browse_controller_test.exists():
        try:
            subprocess.run(
                ["node", str(browse_controller_test)],
                check=True,
                capture_output=True,
                text=True,
                timeout=30,
                encoding="utf-8",
            )
            browse_controller_passed = True
            browse_controller_detail = "BrowseController 测试通过"
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            browse_controller_passed = False
            browse_controller_detail = f"执行失败: {output_text.strip()}"
        results.append(_format_result("BrowseController 听力入口可用性测试", browse_controller_passed, browse_controller_detail))
        all_passed &= browse_controller_passed
    else:
        results.append(_format_result("BrowseController 听力入口可用性测试", False, "测试脚本缺失"))
        all_passed = False

    browse_preferences_records_test = REPO_ROOT / "developer" / "tests" / "js" / "browsePreferencesRecords.test.js"
    if browse_preferences_records_test.exists():
        browse_preferences_records_passed, browse_preferences_records_detail = _run_json_subprocess(
            ["node", str(browse_preferences_records_test)],
            timeout=30,
        )
        if browse_preferences_records_passed:
            browse_preferences_records_passed = browse_preferences_records_detail.get("status") == "pass"
            browse_preferences_records_detail = browse_preferences_records_detail.get("detail", browse_preferences_records_detail)
        results.append(_format_result("BrowsePreferences 历史记录锚点测试", browse_preferences_records_passed, browse_preferences_records_detail))
        all_passed &= browse_preferences_records_passed
    else:
        results.append(_format_result("BrowsePreferences 历史记录锚点测试", False, "测试脚本缺失"))
        all_passed = False

    overview_stats_test = REPO_ROOT / "developer" / "tests" / "js" / "overviewStats.test.js"
    if overview_stats_test.exists():
        overview_stats_passed, overview_stats_detail = _run_json_subprocess(
            ["node", str(overview_stats_test)],
            timeout=30,
        )
        if overview_stats_passed:
            overview_stats_passed = overview_stats_detail.get("status") == "pass"
            overview_stats_detail = overview_stats_detail.get("detail", overview_stats_detail)
        results.append(_format_result("OverviewStats 自定义听力入口测试", overview_stats_passed, overview_stats_detail))
        all_passed &= overview_stats_passed
    else:
        results.append(_format_result("OverviewStats 自定义听力入口测试", False, "测试脚本缺失"))
        all_passed = False

    on_demand_entry_test = REPO_ROOT / "developer" / "tests" / "js" / "onDemandEntrypoints.test.js"
    if on_demand_entry_test.exists():
        try:
            completed_on_demand = subprocess.run(
                ["node", str(on_demand_entry_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            on_demand_passed = False
            on_demand_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_on_demand_output = (completed_on_demand.stdout or "").strip() or (completed_on_demand.stderr or "").strip()
            try:
                on_demand_payload = json.loads(raw_on_demand_output or "{}")
            except json.JSONDecodeError as parse_error:
                on_demand_passed = False
                on_demand_detail = f"输出解析失败: {parse_error}"
            else:
                on_demand_passed = on_demand_payload.get("status") == "pass"
                on_demand_detail = on_demand_payload.get("detail", on_demand_payload)
        results.append(_format_result("按需入口回归测试", on_demand_passed, on_demand_detail))
        all_passed &= on_demand_passed
    else:
        results.append(_format_result("按需入口回归测试", False, "测试脚本缺失"))
        all_passed = False

    exam_filter_service_test = REPO_ROOT / "developer" / "tests" / "js" / "examFilterService.test.js"
    if exam_filter_service_test.exists():
        try:
            completed_exam_filter_service = subprocess.run(
                ["node", str(exam_filter_service_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            exam_filter_service_passed = False
            exam_filter_service_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_exam_filter_service_output = (completed_exam_filter_service.stdout or "").strip() or (completed_exam_filter_service.stderr or "").strip()
            try:
                exam_filter_service_payload = json.loads(raw_exam_filter_service_output or "{}")
            except json.JSONDecodeError as parse_error:
                exam_filter_service_passed = False
                exam_filter_service_detail = f"输出解析失败: {parse_error}"
            else:
                exam_filter_service_passed = exam_filter_service_payload.get("status") == "pass"
                exam_filter_service_detail = exam_filter_service_payload.get("detail", exam_filter_service_payload)
        results.append(_format_result("ExamFilterService 回归测试", exam_filter_service_passed, exam_filter_service_detail))
        all_passed &= exam_filter_service_passed
    else:
        results.append(_format_result("ExamFilterService 回归测试", False, "测试脚本缺失"))
        all_passed = False

    practice_core_guard_test = REPO_ROOT / "developer" / "tests" / "js" / "practiceCore.guard.test.js"
    if practice_core_guard_test.exists():
        try:
            completed_practice_core_guard = subprocess.run(
                ["node", str(practice_core_guard_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            practice_core_guard_passed = False
            practice_core_guard_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_guard_output = (completed_practice_core_guard.stdout or "").strip() or (completed_practice_core_guard.stderr or "").strip()
            try:
                practice_core_guard_payload = json.loads(raw_guard_output or "{}")
            except json.JSONDecodeError as parse_error:
                practice_core_guard_passed = False
                practice_core_guard_detail = f"输出解析失败: {parse_error}"
            else:
                practice_core_guard_passed = practice_core_guard_payload.get("status") == "pass"
                practice_core_guard_detail = practice_core_guard_payload.get("detail", practice_core_guard_payload)
        results.append(_format_result("PracticeCore 静态守卫", practice_core_guard_passed, practice_core_guard_detail))
        all_passed &= practice_core_guard_passed
    else:
        results.append(_format_result("PracticeCore 静态守卫", False, "测试脚本缺失"))
        all_passed = False

    practice_record_persistence_test = REPO_ROOT / "developer" / "tests" / "js" / "practiceRecordPersistence.test.js"
    if practice_record_persistence_test.exists():
        try:
            completed_practice_record_persistence = subprocess.run(
                ["node", str(practice_record_persistence_test)],
                check=True,
                capture_output=True,
                text=True,
                encoding="utf-8"
            )
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            practice_record_persistence_passed = False
            practice_record_persistence_detail = f"执行失败: {output_text.strip()}"
        else:
            raw_persistence_output = (completed_practice_record_persistence.stdout or "").strip() or (completed_practice_record_persistence.stderr or "").strip()
            try:
                practice_record_persistence_payload = json.loads(raw_persistence_output or "{}")
            except json.JSONDecodeError as parse_error:
                practice_record_persistence_passed = False
                practice_record_persistence_detail = f"输出解析失败: {parse_error}"
            else:
                practice_record_persistence_passed = practice_record_persistence_payload.get("status") == "pass"
                practice_record_persistence_detail = practice_record_persistence_payload.get("detail", practice_record_persistence_payload)
        results.append(_format_result("练习记录持久化删除链路测试", practice_record_persistence_passed, practice_record_persistence_detail))
        all_passed &= practice_record_persistence_passed
    else:
        results.append(_format_result("练习记录持久化删除链路测试", False, "测试脚本缺失"))
        all_passed = False

    dictionary_service_test = REPO_ROOT / "developer" / "tests" / "js" / "dictionaryService.test.js"
    if dictionary_service_test.exists():
        dictionary_test_passed, dictionary_test_payload = _run_json_subprocess(
            ["node", str(dictionary_service_test)],
            timeout=30,
        )
        if dictionary_test_passed and isinstance(dictionary_test_payload, dict):
            test_passed = dictionary_test_payload.get("status") == "pass"
            test_detail = dictionary_test_payload.get("detail", dictionary_test_payload)
        else:
            test_passed = False
            test_detail = dictionary_test_payload
        results.append(_format_result("阅读高亮本地词典测试", test_passed, test_detail))
        all_passed &= test_passed
    else:
        results.append(_format_result("阅读高亮本地词典测试", False, "测试脚本缺失"))
        all_passed = False

    # Integration tests
    deprecated_reading_source_dir = REPO_ROOT / "developer" / "reading-exams"
    integration_tests = [
        ("Reading migration snapshot integration test", REPO_ROOT / "developer" / "tests" / "js" / "integration" / "readingMigrationSnapshot.test.js"),
        ("拼写错误收集流程集成测试", REPO_ROOT / "developer" / "tests" / "js" / "integration" / "spellingErrorCollection.test.js"),
        ("词表切换流程集成测试", REPO_ROOT / "developer" / "tests" / "js" / "integration" / "vocabListSwitching.test.js"),
        ("Vocab session view flow integration test", REPO_ROOT / "developer" / "tests" / "js" / "integration" / "vocabSessionView.test.js"),
    ]

    for test_name, test_path in integration_tests:
        if test_name == "Reading migration snapshot integration test" and not deprecated_reading_source_dir.exists():
            results.append(
                _format_result(
                    test_name,
                    True,
                    "显式跳过：developer/reading-exams 目录已废弃，迁移快照用例不再执行",
                )
            )
            continue

        if test_path.exists():
            try:
                completed_integration = subprocess.run(
                    ["node", str(test_path)],
                    check=True,
                    capture_output=True,
                    text=True,
                    timeout=30,
                    encoding="utf-8"
                )
            except subprocess.TimeoutExpired:
                integration_passed = False
                integration_detail = "执行超时（30秒）"
            except subprocess.CalledProcessError as exc:
                output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
                integration_passed = False
                integration_detail = f"执行失败: {output_text.strip()}"
            else:
                raw_integration_output = (completed_integration.stdout or "").strip() or (completed_integration.stderr or "").strip()
                try:
                    integration_payload = json.loads(raw_integration_output or "{}")
                except json.JSONDecodeError as parse_error:
                    integration_passed = False
                    integration_detail = f"输出解析失败: {parse_error}"
                else:
                    integration_passed = integration_payload.get("status") == "pass"
                    passed_count = integration_payload.get("passed", 0)
                    total_count = integration_payload.get("total", 0)
                    integration_detail = {
                        "passed": passed_count,
                        "total": total_count,
                        "detail": integration_payload.get("detail", "")
                    }
            results.append(_format_result(test_name, integration_passed, integration_detail))
            all_passed &= integration_passed
        else:
            results.append(_format_result(test_name, False, "测试脚本缺失"))
            all_passed = False

    reading_question_audit_script = REPO_ROOT / "developer" / "tests" / "e2e" / "reading_question_audit.py"
    if reading_question_audit_script.exists():
        try:
            completed_reading_audit = subprocess.run(
                [sys.executable, str(reading_question_audit_script), "--mode", "quick"],
                check=True,
                capture_output=True,
                text=True,
                timeout=480,
                encoding="utf-8"
            )
        except subprocess.TimeoutExpired:
            reading_audit_passed = False
            reading_audit_detail = "执行超时（480秒）"
        except subprocess.CalledProcessError as exc:
            output_text = (exc.stdout or "") + (exc.stderr or "") + str(exc)
            reading_audit_passed = False
            reading_audit_detail = f"执行失败: {output_text.strip()}"
        else:
            output_text = (completed_reading_audit.stdout or "").strip() or (completed_reading_audit.stderr or "").strip()
            reading_report_path = REPO_ROOT / "developer" / "tests" / "e2e" / "reports" / "reading-question-audit-quick.json"
            if reading_report_path.exists():
                try:
                    payload = json.loads(reading_report_path.read_text(encoding="utf-8"))
                except json.JSONDecodeError as parse_error:
                    reading_audit_passed = False
                    reading_audit_detail = f"报告解析失败: {parse_error}"
                else:
                    summary = payload.get("summary", {}) if isinstance(payload, dict) else {}
                    reading_audit_passed = summary.get("exitCode") == 0
                    reading_audit_detail = {
                        "staticAudited": summary.get("staticAudited", 0),
                        "staticFailed": summary.get("staticFailed", 0),
                        "uiAudited": summary.get("uiAudited", 0),
                        "uiFailed": summary.get("uiFailed", 0),
                        "report": "developer/tests/e2e/reports/reading-question-audit-quick.json",
                    }
            else:
                reading_audit_passed = False
                reading_audit_detail = f"缺少报告文件，输出: {output_text}"

        results.append(_format_result("Reading 逐题自动排查（quick）", reading_audit_passed, reading_audit_detail))
        all_passed &= reading_audit_passed
    else:
        results.append(_format_result("Reading 逐题自动排查（quick）", False, "测试脚本缺失"))
        all_passed = False

    pdf_audit_script = REPO_ROOT / "developer" / "tests" / "ci" / "audit_pdf_checklist_and_mona.py"
    if pdf_audit_script.exists():
        pdf_audit_passed, pdf_audit_detail = _run_json_subprocess(
            [sys.executable, str(pdf_audit_script)],
            timeout=120,
        )

        results.append(_format_result("PDF 对账与回归审计", pdf_audit_passed, pdf_audit_detail))
        all_passed &= pdf_audit_passed
    else:
        results.append(_format_result("PDF 对账与回归审计", False, "测试脚本缺失"))
        all_passed = False

    reading_integrity_script = REPO_ROOT / "developer" / "tests" / "ci" / "check_reading_data_integrity.py"
    if reading_integrity_script.exists():
        reading_integrity_passed, reading_integrity_detail = _run_json_subprocess(
            [sys.executable, str(reading_integrity_script)],
            timeout=30,
            parse_mode="last-line",
        )

        results.append(_format_result("Reading 数据完整性校验", reading_integrity_passed, reading_integrity_detail))
        all_passed &= reading_integrity_passed
    else:
        results.append(_format_result("Reading 数据完整性校验", False, "测试脚本缺失"))
        all_passed = False

    checklist_consistency_script = REPO_ROOT / "developer" / "tests" / "ci" / "check_checklist_consistency.py"
    if checklist_consistency_script.exists():
        checklist_env = os.environ.copy()
        checklist_env["CHECKLIST_IGNORE_RUN_STATIC_CLAIM"] = "1"
        checklist_consistency_ok, checklist_payload_or_error = _run_json_subprocess(
            [sys.executable, str(checklist_consistency_script)],
            timeout=30,
            env=checklist_env,
        )
        if not checklist_consistency_ok:
            checklist_consistency_passed = False
            checklist_consistency_detail = checklist_payload_or_error
        else:
            checklist_payload = checklist_payload_or_error if isinstance(checklist_payload_or_error, dict) else {}
            checklist_consistency_passed = (
                not checklist_payload.get("summaryMismatches")
                and not checklist_payload.get("claimMismatches")
                and not checklist_payload.get("freshnessMismatches")
            )
            checklist_consistency_detail = checklist_payload

        results.append(_format_result("Checklist 对账一致性校验", checklist_consistency_passed, checklist_consistency_detail))
        all_passed &= checklist_consistency_passed
    else:
        results.append(_format_result("Checklist 对账一致性校验", False, "测试脚本缺失"))
        all_passed = False

    return results, all_passed


def main() -> int:
    if sys.platform.startswith('win'):
        import io
        sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding='utf-8', errors='replace')

    results, all_passed = run_checks()

    report = {
        "generatedAt": datetime.now(timezone.utc).isoformat(),
        "status": "pass" if all_passed else "fail",
        "results": results,
    }

    report_dir = REPO_ROOT / "developer" / "tests" / "e2e" / "reports"
    report_dir.mkdir(parents=True, exist_ok=True)
    report_path = report_dir / "static-ci-report.json"
    report_text = json.dumps(report, ensure_ascii=False, indent=2)
    report_path.write_text(report_text + "\n", encoding="utf-8")

    print(report_text)
    return 0 if all_passed else 1


if __name__ == "__main__":
    sys.exit(main())
