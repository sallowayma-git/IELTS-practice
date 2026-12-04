import json
import os
from pathlib import Path

from playwright.sync_api import sync_playwright
from visual_test_support import assert_flat_surfaces

from reading_suite_selector_visual_check import CASES, install_tauri_mock


BASE_URL = os.environ.get("READING_CUSTOM_SUITE_VISUAL_BASE_URL", "http://127.0.0.1:4175")
REPORT_DIR = Path(__file__).parent / "reports"
LONG_TITLE = "A deliberately long coastal wetlands research title used to prove that selected suite chips stay inside narrow mobile workspaces"
ASSETS = [
    {
        "id": "custom-p1",
        "title": LONG_TITLE,
        "activity": "reading",
        "category": "P1",
        "difficulty": "medium",
        "questionCount": 13,
        "payloadRef": "bundled:custom-p1",
    },
    {
        "id": "custom-p2",
        "title": "The history of public libraries",
        "activity": "reading",
        "category": "P2",
        "difficulty": "hard",
        "questionCount": 13,
        "payloadRef": "bundled:custom-p2",
    },
    {
        "id": "custom-p3",
        "title": "Language and the changing workplace",
        "activity": "reading",
        "category": "P3",
        "difficulty": "easy",
        "questionCount": 13,
        "payloadRef": "bundled:custom-p3",
    },
]


def open_custom_flow(page):
    page.goto(f"{BASE_URL}/#/?view=overview", wait_until="networkidle")
    page.wait_for_selector("[data-practice-reading-home][data-library-ready]")
    page.locator("[data-action='start-suite-mode']").click()
    page.locator('#suite-frequency-scope').select_option("custom")
    page.locator('[data-suite-flow-mode="classic"]').click()
    page.wait_for_selector("#custom-suite-selection-bar")


def read_geometry(page):
    return page.evaluate(
        """
        () => {
          const bar = document.querySelector('#custom-suite-selection-bar');
          const rect = (node) => node ? node.getBoundingClientRect() : null;
          const style = (node) => node ? getComputedStyle(node) : null;
          const confirm = bar?.querySelector('[data-custom-suite-confirm]');
          const cancel = bar?.querySelector('[data-custom-suite-cancel]');
          return {
            viewport: [innerWidth, innerHeight],
            pageScrollWidth: document.documentElement.scrollWidth,
            bodyScrollWidth: document.body.scrollWidth,
            barRect: rect(bar),
            barBackground: style(bar)?.backgroundColor || '',
            barShadow: style(bar)?.boxShadow || '',
            currentText: bar?.querySelector('.custom-suite-selection-main strong')?.textContent || '',
            chips: [...(bar?.querySelectorAll('.custom-suite-picked-chip') || [])].map((node) => ({
              filled: node.classList.contains('filled'),
              text: node.textContent?.trim() || '',
              rect: rect(node),
              clientWidth: node.clientWidth,
              scrollWidth: node.scrollWidth,
              whiteSpace: style(node)?.whiteSpace || '',
            })),
            confirmDisabled: Boolean(confirm?.disabled),
            confirmOpacity: style(confirm)?.opacity,
            confirmBackground: style(confirm)?.backgroundColor,
            confirmRect: rect(confirm),
            cancelRect: rect(cancel),
          };
        }
        """
    )


def assert_geometry(name, geometry, filled_count, ready=False):
    width = geometry["viewport"][0]
    if geometry["pageScrollWidth"] > width + 1 or geometry["bodyScrollWidth"] > width + 1:
        raise AssertionError(f"{name}: custom suite bar creates page-level horizontal overflow")
    bar = geometry["barRect"]
    if not bar or bar["left"] < -1 or bar["right"] > width + 1:
        raise AssertionError(f"{name}: custom suite bar escapes viewport width")
    chips = geometry["chips"]
    if len(chips) != 3 or sum(chip["filled"] for chip in chips) != filled_count:
        raise AssertionError(f"{name}: P1/P2/P3 progress state is incorrect")
    for chip in chips:
        chip_rect = chip["rect"]
        if not chip_rect or chip_rect["left"] < bar["left"] - 1 or chip_rect["right"] > bar["right"] + 1:
            raise AssertionError(f"{name}: selected-title chip escapes the workflow surface")
    if width <= 640:
        if any(chip["whiteSpace"] != "normal" for chip in chips):
            raise AssertionError(f"{name}: mobile chips do not wrap long titles")
        if any(chip["rect"]["width"] < min(220, bar["width"] - 40) for chip in chips):
            raise AssertionError(f"{name}: mobile chip column collapsed")
    if ready == geometry["confirmDisabled"]:
        raise AssertionError(f"{name}: confirm disabled state does not match suite readiness")
    for key in ("confirmRect", "cancelRect"):
        control = geometry[key]
        if not control or control["height"] < 42 or control["right"] > bar["right"] + 1:
            raise AssertionError(f"{name}: custom suite action is clipped or too small")
        if width <= 640 and control["width"] < 100:
            raise AssertionError(f"{name}: mobile custom suite action column collapsed")


def choose(page, asset_id, filled_count):
    page.get_by_role('button', name='收起', exact=True).click()
    button = page.locator(f"[data-reading-asset-id='{asset_id}'] [data-action='start']")
    button.wait_for(state="visible")
    button.evaluate("node => { node.scrollIntoView({block:'start'}); node.closest('.scroll-region')?.scrollBy(0, -96); }")
    button.click()
    page.get_by_role('button', name='展开已选题', exact=True).click()
    page.wait_for_function(
        "count => document.querySelectorAll('#custom-suite-selection-bar .custom-suite-picked-chip.filled').length === count",
        arg=filled_count,
    )


def main():
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    report = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            for name, width, height in CASES:
                page = browser.new_page(viewport={"width": width, "height": height})
                install_tauri_mock(page, ASSETS)
                open_custom_flow(page)

                selecting = read_geometry(page)
                assert_geometry(f"{name}: selecting", selecting, 0)
                assert_flat_surfaces(page, '.custom-suite-selection-bar', f'{name}: selection')
                if "0/3" not in selecting["currentText"]:
                    raise AssertionError(f"{name}: custom flow did not begin with three empty slots")

                choose(page, "custom-p1", 1)
                long_title = read_geometry(page)
                assert_geometry(f"{name}: long-title", long_title, 1)
                if LONG_TITLE not in long_title["chips"][0]["text"]:
                    raise AssertionError(f"{name}: selected long title was not retained")
                page.screenshot(path=str(REPORT_DIR / f"reading-custom-suite-selecting-{name}-current.png"))

                choose(page, "custom-p2", 2)
                choose(page, "custom-p3", 3)
                # The enabled primary eases its fill (120ms); read after the transition settles.
                page.wait_for_timeout(400)
                ready = read_geometry(page)
                assert_geometry(f"{name}: ready", ready, 3, ready=True)
                # Readiness is expressed by the completion text and the enabled action's fill.
                # A disabled primary keeps full opacity and a sunken fill (button.css), so the
                # fill, not opacity, is the signal.
                if ready['currentText'] == selecting['currentText'] or ready['confirmBackground'] == selecting['confirmBackground']:
                    raise AssertionError(f"{name}: ready workflow lacks a visible completion/action state")
                page.screenshot(path=str(REPORT_DIR / f"reading-custom-suite-ready-{name}-current.png"))

                page.locator("[data-custom-suite-cancel]").click()
                page.wait_for_selector("#custom-suite-selection-bar", state="detached")
                report.append({"name": name, "selecting": selecting, "longTitle": long_title, "ready": ready})
                page.close()
        finally:
            browser.close()
    print(json.dumps(report, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
