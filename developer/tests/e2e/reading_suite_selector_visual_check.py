import json
import os
from pathlib import Path

from playwright.sync_api import sync_playwright
from visual_test_support import _computed_color_alpha, assert_document_unlocked


BASE_URL = os.environ.get("READING_SUITE_SELECTOR_VISUAL_BASE_URL", "http://127.0.0.1:4175")
REPORT_DIR = Path(__file__).parent / "reports"
CASES = (
    ("desktop", 1440, 900),
    ("tablet", 1024, 768),
    ("mobile", 390, 844),
    ("small", 360, 800),
)

# Real AssetIndexEntry rows (see reading_library_surface_visual_check.py).
ASSETS = [
    {
        "id": "selector-p1",
        "title": "A study of coastal wetlands",
        "category": "P1",
        "difficulty": None,
        "frequency": "high",
        "fingerprint": "fp-selector-p1",
        "schemaVersion": 2,
        "contentRef": None,
        "payloadRef": None,
        "activity": "reading",
        "pdfOnly": False,
    },
    {
        "id": "selector-p2",
        "title": "The history of public libraries",
        "category": "P2",
        "difficulty": None,
        "frequency": "medium",
        "fingerprint": "fp-selector-p2",
        "schemaVersion": 2,
        "contentRef": None,
        "payloadRef": None,
        "activity": "reading",
        "pdfOnly": False,
    },
    {
        "id": "selector-p3",
        "title": "Language and the changing workplace",
        "category": "P3",
        "difficulty": None,
        "frequency": "low",
        "fingerprint": "fp-selector-p3",
        "schemaVersion": 2,
        "contentRef": None,
        "payloadRef": None,
        "activity": "reading",
        "pdfOnly": False,
    },
]


def install_tauri_mock(page, assets=ASSETS):
    assets_json = json.dumps(assets, ensure_ascii=False)
    script = r"""
    (() => {
      const assets = __ASSETS__;
      window.__suiteLaunchCommands = [];
      window.__TAURI__ = window.__TAURI__ || {};
      window.__TAURI_INTERNALS__ = window.__TAURI_INTERNALS__ || {};
      window.__TAURI__.core = {
        invoke: async (command, args) => {
          if (command === 'suite_list_active' || command === 'endless_list_active' || command === 'online_suite_list') {
            return { ok: true, data: [] };
          }
          if (command === 'suite_prepare' || command === 'suite_start') {
            window.__suiteLaunchCommands.push({ command, ...args.cmd });
          }
          if (command === 'suite_prepare') return { ok: true, data: {
            sequence: assets.map(asset => ({ assetId: asset.id })),
            passages: assets.map(asset => ({ assetId: asset.id, category: asset.category, title: asset.title, fingerprint: asset.fingerprint, questionCount: asset.questionCount || 13 })),
            repeatedCategories: []
          } };
          if (command === 'suite_start') return { ok: true, data: { sessionId: 'selector-suite', sequence: args.cmd.sequence } };
          if (command === 'reading_list_assets') return { ok: true, data: assets };
          if (command === 'list_history') return { ok: true, data: { items: [], total: 0, limit: 20, offset: 0, nextCursor: null } };
          if (command === 'history_writing_statistics') {
            return { ok: true, data: { count: 0 } };
          }
          if (command === 'list_settings') return { ok: true, data: [] };
          if (command === 'history_get_retention_policy') return { ok: true, data: { maxTerminalAttempts: 100 } };
          if (command === 'ai_list_configs') return { ok: true, data: [] };
          if (command === 'writing_prompt_list') return { ok: true, data: [] };
          if (command === 'writing_topic_statistics') return { ok: true, data: { total: 0, byTaskType: [] } };
          if (command === 'get_app_info') return { name: 'ielts-practice', version: '0.1.0', tauriVersion: '2', productName: 'IELTS Practice', host: 'tauri' };
          if (command === 'get_app_data_paths') return { appData: 'C:/atlas/data', logs: 'C:/atlas/logs', backups: 'C:/atlas/backups', imports: 'C:/atlas/imports', exports: 'C:/atlas/exports', diagnostics: 'C:/atlas/diagnostics', dbDir: 'C:/atlas/data/db' };
          if (command === 'list_backups') return { ok: true, data: [] };
          if (command === 'check_for_updates') return { configured: false, updateAvailable: false, installed: false, requiresRestart: false, currentVersion: '0.1.0', latestVersion: null, body: null, stage: 'unconfigured', message: '此构建未配置签名更新通道。' };
          return { ok: true, data: null };
        }
      };
    })();
    """.replace("__ASSETS__", assets_json)
    page.add_init_script(script)


def open_route(page):
    page.goto(f"{BASE_URL}/#/?view=overview", wait_until="networkidle")
    page.wait_for_selector("[data-practice-reading-home]")
    page.wait_for_selector("[data-action='start-suite-mode']")


def read_geometry(page):
    return page.evaluate(
        """
        () => {
          const modal = document.querySelector('#suite-mode-selector-modal');
          const rect = (node) => node ? node.getBoundingClientRect() : null;
          const style = (node) => node ? getComputedStyle(node) : null;
          const content = modal?.querySelector('[role="dialog"]');
          const body = content?.querySelector('.dialog-body');
          const probe = document.createElement('span');
          probe.style.backgroundColor = 'var(--lg-bg-scrim)';
          (modal || document.body).append(probe);
          const themeScrim = style(probe).backgroundColor;
          probe.remove();
          return {
            viewport: [innerWidth, innerHeight],
            modalDisplay: style(modal)?.display || 'none',
            modalBackgroundColor: style(modal)?.backgroundColor || '',
            modalBackgroundImage: style(modal)?.backgroundImage || '',
            contentBackgroundColor: style(content)?.backgroundColor || '',
            themeScrim,
            contentRect: rect(content),
            headerRect: rect(modal?.querySelector('.dialog-header')),
            bodyRect: rect(body),
            closeRect: rect(modal?.querySelector('[aria-label="关闭组卷"]')),
            options: [...document.querySelectorAll('[data-suite-flow-mode]')].map((node) => {
              const description = node.querySelector('small');
              return {
                active: node.getAttribute('aria-pressed') === 'true',
                display: style(node)?.display || '',
                whiteSpace: style(node)?.whiteSpace || '',
                rect: rect(node),
                descriptionRect: rect(description),
                descriptionText: description?.textContent || '',
              };
            }),
            frequencyRect: rect(modal?.querySelector('#suite-frequency-scope')),
            actionRect: rect(modal?.querySelector('.suite-mode-selector-actions')),
            pageScrollWidth: document.documentElement.scrollWidth,
            bodyScrollWidth: document.body.scrollWidth,
            appMainZ: style(document.querySelector('.app-main'))?.zIndex || '',
            navZ: style(document.querySelector('.nav-shell'))?.zIndex || '',
            modalAboveNav: Boolean(modal?.contains(document.elementFromPoint(innerWidth / 2, 8))),
            documentLocked: [document.documentElement, document.body].every(node => getComputedStyle(node).overflowY === 'hidden'),
          };
        }
        """
    )


def assert_bounded(name, geometry):
    width, height = geometry["viewport"]
    if geometry["pageScrollWidth"] > width + 1 or geometry["bodyScrollWidth"] > width + 1:
        raise AssertionError(f"{name}: selector created page-level horizontal overflow")
    content = geometry["contentRect"]
    if not content or content["left"] < -1 or content["right"] > width + 1 or content["top"] < -1 or content["bottom"] > height + 1:
        raise AssertionError(f"{name}: modal surface escapes viewport bounds")
    body = geometry["bodyRect"]
    if not body:
        raise AssertionError(f"{name}: modal body is not bounded")
    if int(geometry["appMainZ"]) <= int(geometry["navZ"]) or not geometry['modalAboveNav']:
        raise AssertionError(f"{name}: suite selector is obscured by navigation")
    if not geometry['documentLocked']:
        raise AssertionError(f"{name}: suite selector leaves the background scrollable")


def assert_options(name, geometry):
    options = geometry["options"]
    if len(options) != 3:
        raise AssertionError(f"{name}: expected three suite flow options")
    if sum(option["active"] for option in options) != 1:
        raise AssertionError(f"{name}: selected suite flow state is ambiguous")
    if any(option["display"] != "flex" or option["whiteSpace"] != "normal" for option in options):
        raise AssertionError(f"{name}: suite options did not switch to wrapped column layout")
    width = geometry["viewport"][0]
    for option in options:
        description = option["descriptionRect"]
        if not description or description["right"] > width + 1:
            raise AssertionError(f"{name}: option description escapes the viewport")
        if option["descriptionText"] and description["width"] <= 0:
            raise AssertionError(f"{name}: option description is not rendered")


def assert_painted_surfaces(name, geometry):
    scrim = geometry['modalBackgroundColor']
    if (
        geometry['modalBackgroundImage'] != 'none'
        or scrim != geometry['themeScrim']
        or not 0 < _computed_color_alpha(scrim) < 1
    ):
        raise AssertionError(f"{name}: selector overlay must paint the translucent theme scrim: {scrim}")


def main():
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    report = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            for name, width, height in CASES:
                page = browser.new_page(viewport={"width": width, "height": height})
                install_tauri_mock(page)
                open_route(page)

                closed = read_geometry(page)
                if closed["modalDisplay"] != "none":
                    raise AssertionError(f"{name}: selector modal is not closed on initial route")
                assert_document_unlocked(page, name)

                page.locator("[data-action='start-suite-mode']").click()
                page.wait_for_selector('#suite-mode-selector-modal')
                geometry = read_geometry(page)
                assert_bounded(name, geometry)
                assert_painted_surfaces(name, geometry)
                frequency = page.locator('#suite-frequency-scope')
                frequency.select_option("high")
                if frequency.input_value() != "high":
                    raise AssertionError(f"{name}: frequency selection did not remain interactive")
                geometry = read_geometry(page)
                assert_bounded(name, geometry)
                assert_options(name, geometry)
                assert_painted_surfaces(name, geometry)
                page.locator('#suite-mode-selector-modal').evaluate(
                    "async modal => { await Promise.all(modal.getAnimations({ subtree: true }).map(animation => animation.finished)); }"
                )
                page.screenshot(path=str(REPORT_DIR / f"reading-suite-selector-{name}-current.png"), animations="disabled")

                close = page.get_by_role('button', name='关闭组卷', exact=True)
                close.focus()
                page.keyboard.press("Tab")
                page.keyboard.press("Shift+Tab")
                focus_state = close.evaluate("node => ({ visible: node.matches(':focus-visible'), outline: getComputedStyle(node).outlineStyle })")
                if not focus_state["visible"] and focus_state["outline"] in ("none", ""):
                    raise AssertionError(f"{name}: close control has no visible focus treatment")

                close.click()
                page.wait_for_selector('#suite-mode-selector-modal', state='detached')
                assert_document_unlocked(page, name)

                page.locator("[data-action='start-suite-mode']").click()
                page.wait_for_selector('#suite-mode-selector-modal')
                page.mouse.click(2, 2)
                page.wait_for_selector('#suite-mode-selector-modal', state='detached')
                assert_document_unlocked(page, name)

                page.locator("[data-action='start-suite-mode']").click()
                page.locator('#suite-frequency-scope').select_option('high')
                page.locator('#suite-source-scope').select_option('builtin')
                page.locator('[data-suite-flow-mode="simulation"]').click()
                page.wait_for_url("**/#/reading/selector-p1?suiteSessionId=selector-suite*")
                launch = page.evaluate("window.__suiteLaunchCommands")
                if [call["command"] for call in launch] != ["suite_prepare", "suite_start"]:
                    raise AssertionError(f"{name}: a mode click must prepare and start exactly once")
                if launch[1]["flowMode"] != "simulation" or any(
                    call["frequencyScope"] != "high" or call["sourceScope"] != "builtin" for call in launch
                ):
                    raise AssertionError(f"{name}: suite launch dropped the chosen mode or filters")

                report.append({"name": name, "geometry": geometry})
                page.close()
        finally:
            browser.close()
    print(json.dumps(report, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
