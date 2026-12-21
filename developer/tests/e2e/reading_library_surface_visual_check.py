import json
import os
import re
from pathlib import Path

from playwright.sync_api import sync_playwright
from visual_test_support import assert_flat_surfaces, capture_state


BASE_URL = os.environ.get("READING_LIBRARY_VISUAL_BASE_URL", "http://127.0.0.1:4175")
REPORT_DIR = Path(__file__).parent / "reports"
CASES = (
    ("desktop", 1440, 900),
    ("tablet", 1024, 768),
    ("mobile", 390, 844),
    ("small", 360, 800),
)

# Real AssetIndexEntry rows: category is stored raw (uppercase P1/P2/P3),
# difficulty is null for every shipped reading asset, and question counts are
# not part of the index (they come from the asset payload).
ASSETS = [
    {
        "id": "pdf-visual-1",
        "title": "A study of coastal wetlands",
        "category": "P1",
        "difficulty": None,
        "frequency": "medium",
        "fingerprint": "fp-pdf-visual-1",
        "schemaVersion": 2,
        "contentRef": None,
        "payloadRef": None,
        "activity": "reading",
        "pdfOnly": True,
    }
]


# Real shape of `reading_list_assets`: CommandResponse<Vec<AssetIndexEntry>>.
REAL_LIST_RESPONSE = "{ ok: true, data: assets }"


def install_tauri_mock(page, list_response=REAL_LIST_RESPONSE):
    assets_json = json.dumps(ASSETS, ensure_ascii=False)
    script = r"""
    (() => {
      const assets = __ASSETS__;
      window.__TAURI__ = window.__TAURI__ || {};
      window.__TAURI_INTERNALS__ = window.__TAURI_INTERNALS__ || {};
      window.__TAURI__.core = {
        invoke: async (command) => {
          if (command === 'suite_list_active' || command === 'endless_list_active') return { ok: true, data: [] };
          if (command === 'reading_list_assets') return __LIST_RESPONSE__;
          if (command === 'reading_get_pdf_data_url') {
            return { ok: true, data: 'data:application/pdf;base64,JVBERi0xLjQK' };
          }
          if (command === 'list_history') {
            return { ok: true, data: { items: [], total: 0, limit: 20, offset: 0, nextCursor: null } };
          }
          if (command === 'history_writing_statistics') {
            return { ok: true, data: { count: 0 } };
          }
          if (command === 'list_settings') return { ok: true, data: [] };
          if (command === 'ai_list_configs') return { ok: true, data: [] };
          if (command === 'writing_topic_statistics') {
            return { ok: true, data: { total: 0, byTaskType: [] } };
          }
          if (command === 'get_app_info') return { name: 'ielts-evo-tauri', version: '0.1.0', tauriVersion: '2', productName: 'IELTS EVO', host: 'tauri' };
          if (command === 'list_backups') return { ok: true, data: [] };
          return { ok: true, data: null };
        }
      };
    })();
    """.replace("__ASSETS__", assets_json).replace("__LIST_RESPONSE__", list_response)
    page.add_init_script(script)


# Overview truth: real counts for the real bare-array response; any other shape
# (envelope, malformed, backend failure) shows '—' plus one human error line,
# never exception text.
OVERVIEW_VARIANTS = (
    # (name, mock response, expected P1/P2/P3 meta text, error expected)
    ("array", REAL_LIST_RESPONSE, ("1 篇题目", "0 篇题目", "0 篇题目"), False),
    ("envelope", "{ ok: true, data: { items: assets, total: 1, limit: 20, offset: 0 } }", ("—", "—", "—"), True),
    ("empty", "{ ok: true, data: [] }", ("0 篇题目", "0 篇题目", "0 篇题目"), False),
    ("null", "{ ok: true, data: null }", ("0 篇题目", "0 篇题目", "0 篇题目"), False),
    ("malformed", "{ ok: true, data: { total: 1 } }", ("—", "—", "—"), True),
    ("backend-failure", "{ ok: false, error: { code: 'db.locked', message: 'database is locked' } }", ("—", "—", "—"), True),
)
RAW_ERROR_PATTERN = re.compile(r"slice|is not a function|TypeError|unexpected response|database is locked|reading_list_assets", re.I)


def read_overview(page):
    return page.evaluate(
        """
        () => ({
          meta: ['P1', 'P2', 'P3'].map((category) => (
            document.querySelector(`[data-reading-category-card="${category}"] .category-meta`)?.textContent.trim() || ''
          )),
          error: document.querySelector('#overview-view [data-reading-library-error] h3')?.textContent.trim() || '',
        })
        """
    )


def check_overview_truth(browser):
    results = []
    for name, response, expected_meta, expect_error in OVERVIEW_VARIANTS:
        page = browser.new_page(viewport={"width": 1440, "height": 900})
        page_errors = []
        page.on("pageerror", lambda error: page_errors.append(str(error)))
        install_tauri_mock(page, response)
        open_route(page, "/")
        page.wait_for_selector("[data-reading-category-card='P1']")
        # The index read is async: wait for its settled outcome, never a fixed timeout.
        if expect_error:
            page.wait_for_selector("#overview-view [data-reading-library-error]")
        else:
            page.wait_for_function(
                "() => document.querySelector('[data-reading-category-card=\"P1\"] .category-meta')?.textContent.trim() !== '—'"
            )
        overview = read_overview(page)
        if page_errors:
            raise AssertionError(f"overview {name}: uncaught page error {page_errors}")
        if tuple(overview["meta"]) != expected_meta:
            raise AssertionError(f"overview {name}: category counts {overview['meta']} != {list(expected_meta)}")
        if expect_error:
            if not overview["error"].startswith("阅读题库读取失败"):
                raise AssertionError(f"overview {name}: missing human load error, got {overview['error']!r}")
            if RAW_ERROR_PATTERN.search(overview["error"]):
                raise AssertionError(f"overview {name}: raw exception text leaked: {overview['error']!r}")
        elif overview["error"]:
            raise AssertionError(f"overview {name}: unexpected error line {overview['error']!r}")
        if name in ("array", "malformed"):
            capture_state(page, f"reading-library-overview-{name}-desktop")
        results.append({"name": name, **overview})
        page.close()
    return results


def open_route(page, route):
    page.goto(f"{BASE_URL}/#{route}", wait_until="networkidle")
    page.wait_for_selector("[data-practice-reading-home]")


def read_geometry(page):
    return page.evaluate(
        """
        () => {
          const activeView = document.querySelector('.practice-library .view.active');
          const root = document.querySelector('[data-practice-reading-home]');
          const rect = (node) => node ? node.getBoundingClientRect() : null;
          const style = (node) => node ? getComputedStyle(node) : null;
          return {
            viewport: [innerWidth, innerHeight],
            activeId: activeView?.id || '',
            documentScrollWidth: document.documentElement.scrollWidth,
            bodyScrollWidth: document.body.scrollWidth,
            activeShadow: style(activeView)?.boxShadow || '',
            activeRect: rect(activeView),
            toolCards: [...document.querySelectorAll('#more-view .tool-card')].map((node) => ({
              action: node.dataset.action || '',
              href: node.getAttribute('href'),
              shadow: style(node)?.boxShadow || '',
              background: style(node)?.backgroundColor + style(node)?.backgroundImage,
              rect: rect(node),
            })),
            settings: (() => {
              const page = document.querySelector('.settings-page');
              const row = document.querySelector('#settings-reading');
              const modal = document.querySelector('.library-data-modal[role="dialog"][aria-modal="true"]');
              const dialog = modal?.querySelector('.library-data-dialog');
              return {
                pageVisible: Boolean(page),
                rowRect: rect(row),
                dialogVisible: Boolean(dialog),
                dialogRect: rect(dialog),
                dialogPanels: [...(dialog?.querySelectorAll(':scope > .settings-panel') || [])].map((node) => node.getAttribute('aria-labelledby')),
                reload: Boolean(dialog?.querySelector("[data-action='reload-reading-library']")),
                exportAction: Boolean(dialog?.querySelector("[data-action='export-reading-archive']")),
                importAction: Boolean(dialog?.querySelector("[data-action='import-reading-archive']")),
              };
            })(),
            clock: (() => {
              const node = document.querySelector('#fullscreen-clock-overlay[open]');
              return node ? {
                position: style(node).position,
                dialogRect: rect(node),
                background: style(node).backgroundColor,
              } : null;
            })(),
            pdf: (() => {
              const node = document.querySelector('.pdf-viewer-overlay');
              const dialog = node?.querySelector('.pdf-viewer-dialog');
              return node ? {
                position: style(node)?.position || '',
                dialogRect: rect(dialog),
                dialogOutline: parseFloat(style(dialog)?.borderTopWidth || '0'),
              } : null;
            })(),
            root: rect(root),
          };
        }
        """
    )


def assert_page_geometry(name, geometry):
    width = geometry["viewport"][0]
    if geometry["documentScrollWidth"] > width + 1 or geometry["bodyScrollWidth"] > width + 1:
        raise AssertionError(f"{name}: Reading Library causes page-level horizontal overflow")
    active = geometry["activeRect"]
    if not active or active["width"] <= 0:
        raise AssertionError(f"{name}: active Reading Library view is not bounded")
    # Paper theme: the active view sits directly on the canvas, never raised.
    if geometry["activeShadow"] not in ("", "none"):
        raise AssertionError(f"{name}: active Reading Library workspace is raised off the paper")


def assert_tool_surface(name, geometry):
    assert_page_geometry(name, geometry)
    cards = geometry["toolCards"]
    # The paraphrase card is a router link into the vocabulary page, without a data-action.
    targets = [card["action"] or card["href"] for card in cards]
    expected = [
        "#/vocabulary?mode=paraphrase&from=more", "open-clock", "open-countdown",
        "open-reading-memorize", "open-idictation-speaking",
    ]
    if targets != expected:
        raise AssertionError(f"{name}: More Tools entries changed: {targets} != {expected}")


def assert_settings_surface(name, geometry, width):
    settings = geometry["settings"]
    if not settings["pageVisible"]:
        raise AssertionError(f"{name}: reading settings did not redirect to Settings")
    row = settings["rowRect"]
    if not row or row["left"] < -1 or row["right"] > width + 1:
        raise AssertionError(f"{name}: reading data row escapes the viewport: {row}")
    if settings["dialogVisible"]:
        raise AssertionError(f"{name}: reading data dialog is open before the row is used")


def assert_data_dialog(name, geometry, width):
    settings = geometry["settings"]
    dialog = settings["dialogRect"]
    if not dialog or dialog["left"] < -1 or dialog["right"] > width + 1:
        raise AssertionError(f"{name}: reading data dialog escapes the viewport: {dialog}")
    if settings["dialogPanels"] != ["library-reading-title", "library-writing-title", "library-danger-title"]:
        raise AssertionError(f"{name}: reading, writing and history management panels changed: {settings['dialogPanels']}")
    if not settings["reload"] or settings["exportAction"] or settings["importAction"]:
        raise AssertionError(f"{name}: reading reload must remain and archive actions belong in Transfer: {settings}")


def assert_overlay(name, geometry, key):
    overlay = geometry[key]
    if not overlay:
        raise AssertionError(f"{name}: {key} overlay did not open")
    if overlay["position"] != "fixed":
        raise AssertionError(f"{name}: {key} overlay is not viewport-bound")
    rect = overlay["dialogRect"]
    if not rect or rect["left"] < -1 or rect["right"] > geometry["viewport"][0] + 1:
        raise AssertionError(f"{name}: {key} surface escapes viewport width")
    if key == "clock":
        if [rect["width"], rect["height"]] != geometry["viewport"] or overlay["background"] != "rgb(0, 0, 0)":
            raise AssertionError(f"{name}: clock must cover the viewport in black")
    elif overlay["dialogOutline"] < 1:
        raise AssertionError(f"{name}: {key} surface lost its outlined layer")


def main():
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    report = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            overview_truth = check_overview_truth(browser)
            for name, width, height in CASES:
                page = browser.new_page(viewport={"width": width, "height": height})
                install_tauri_mock(page)

                open_route(page, "/?view=more")
                more_geometry = read_geometry(page)
                assert_tool_surface(f"{name}: more", more_geometry)
                assert_flat_surfaces(page, '#more-view .tool-card', f'{name}: tools')
                capture_state(page, f'reading-tools-{name}')
                page.locator("#more-view [data-action='open-clock']").click()
                clock_geometry = read_geometry(page)
                assert_overlay(f"{name}: clock", clock_geometry, "clock")
                capture_state(page, f'reading-clock-{name}')
                clock = page.locator("#fullscreen-clock-overlay")
                buttons = clock.locator(".faces button")
                assert buttons.count() == 4
                for index, face in enumerate(("analog", "flip", "digital", "dim")):
                    buttons.nth(index).click()
                    clock.locator(f'time[data-face="{face}"]').wait_for()
                    assert clock.evaluate("el => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight")
                if name == "desktop":
                    page.wait_for_function("getComputedStyle(document.querySelector('.focus-clock .faces')).opacity === '0'", timeout=4000)
                    page.mouse.move(60, 60)
                    page.wait_for_function("getComputedStyle(document.querySelector('.focus-clock .faces')).opacity === '1'", timeout=1000)
                    page.keyboard.press("ArrowRight")
                    clock.locator('time[data-face="analog"]').wait_for()
                page.keyboard.press("Escape")
                clock.wait_for(state="detached", timeout=2000)
                page.locator("#more-view [data-action='open-clock']").click()
                clock.locator(".clock-close-btn").click()
                clock.wait_for(state="detached", timeout=2000)

                page.goto(f"{BASE_URL}/#/?view=settings", wait_until="networkidle")
                page.wait_for_selector(".settings-page")
                page.wait_for_selector("#settings-reading")
                settings_geometry = read_geometry(page)
                assert_settings_surface(f"{name}: settings", settings_geometry, width)
                capture_state(page, f'reading-settings-{name}')
                page.locator("#settings-reading button").first.click()
                page.wait_for_selector(".library-data-dialog")
                page.locator(".library-data-dialog [data-section=reading]").click()
                page.wait_for_selector("[data-action=reload-reading-library]")
                dialog_geometry = read_geometry(page)
                assert_data_dialog(f"{name}: data dialog", dialog_geometry, width)
                assert_flat_surfaces(page, ".library-data-dialog", f'{name}: data dialog')
                capture_state(page, f'reading-data-dialog-{name}')
                page.locator(".library-data-dialog .settings-detail-close").click()
                page.wait_for_selector(".library-data-dialog", state="detached")

                open_route(page, "/?view=browse")
                page.wait_for_selector("[data-reading-asset-id='pdf-visual-1']")
                page.locator("[data-reading-asset-id='pdf-visual-1'] [data-action='pdf']").click()
                page.wait_for_selector(".pdf-viewer-overlay")
                pdf_geometry = read_geometry(page)
                assert_overlay(f"{name}: pdf", pdf_geometry, "pdf")
                capture_state(page, f'reading-pdf-{name}')
                page.locator(".pdf-viewer-overlay .pdf-viewer-header .btn-text").click()
                page.wait_for_selector(".pdf-viewer-overlay", state="detached")

                page.screenshot(path=str(REPORT_DIR / f"reading-library-surfaces-{name}-current.png"))
                report.append({"name": name, "more": more_geometry, "settings": settings_geometry, "dataDialog": dialog_geometry, "clock": clock_geometry, "pdf": pdf_geometry})
                page.close()
        finally:
            browser.close()
    print(json.dumps({"overviewTruth": overview_truth, "surfaces": report}, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
