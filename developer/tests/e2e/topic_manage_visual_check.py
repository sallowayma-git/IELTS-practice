import json
import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


BASE_URL = os.environ.get("TOPIC_VISUAL_BASE_URL", "http://127.0.0.1:4175")
REPORT_DIR = Path(__file__).parent / "reports"
CASES = (("desktop", 1440, 900), ("tablet", 980, 720), ("mobile", 390, 844), ("small", 360, 640))


TOPICS = [
    {
        "id": f"topic-{index}",
        "taskType": "task1" if index % 2 else "task2",
        "category": "line_graph" if index % 2 else "education",
        "difficulty": (index % 5) + 1,
        "titleJson": '{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Describe the changes shown in the chart and summarise the main trends."}]}]}',
        "imagePath": None,
        "isOfficial": index == 1,
        "usageCount": index * 2,
        "createdAt": "2026-01-01T00:00:00Z",
        "updatedAt": "2026-01-01T00:00:00Z",
    }
    for index in range(1, 7)
]


def install_tauri_mock(page):
    topics_json = json.dumps(TOPICS, ensure_ascii=False)
    script = """
    (() => {
      const topics = __TOPICS__;
      topics[1].titleJson = 'Question A <em>on transport</em>';
      topics[2].titleJson = 'Question B on housing';
      window.deletedTopics = [];
      window.__TAURI__ = window.__TAURI__ || {};
      window.__TAURI_INTERNALS__ = window.__TAURI_INTERNALS__ || {};
      window.__TAURI__.core = {
        invoke: async (command, args) => {
          if (command === 'writing_topic_delete') {
            window.deletedTopics.push(args.id);
            await new Promise(resolve => { window.releaseDeletion = resolve });
            const index = topics.findIndex(item => item.id === args.id);
            if (index >= 0) topics.splice(index, 1);
            return { ok: true, data: index >= 0 };
          }
          if (command === 'writing_topic_list') {
            return { ok: true, data: { items: topics, total: topics.length, limit: 12, offset: 0 } };
          }
          if (command === 'writing_topic_statistics') {
            return { ok: true, data: { total: topics.length, byTaskType: [] } };
          }
          return { ok: true, data: null };
        }
      };
    })();
    """.replace("__TOPICS__", topics_json)
    page.add_init_script(script)


def check_delete_target(page):
    buttons = page.locator(".topic-card .delete")
    expect(buttons.first).to_be_disabled()
    opener = buttons.nth(1)
    other = buttons.nth(2)
    dialog = page.locator('dialog[open][aria-labelledby="topic-delete-title"]')
    cancel = dialog.locator(".btn-secondary")
    confirm = dialog.locator(".btn-danger")
    opener.focus()
    page.keyboard.press("Enter")
    expect(cancel).to_be_focused()
    assert dialog.evaluate("el => el.matches(':modal')")
    for key in ("Tab", "Shift+Tab"):
        page.keyboard.press(key)
        expect(confirm).to_be_focused()
        page.keyboard.press(key)
        expect(cancel).to_be_focused()
    other.evaluate("el => { el.focus(); el.click() }")
    expect(cancel).to_be_focused()
    expect(dialog).to_contain_text("Question A <em>on transport</em>")
    expect(dialog).not_to_contain_text("Question B")
    page.keyboard.press("Escape")
    expect(opener).to_be_focused()
    assert not page.evaluate("window.deletedTopics")

    page.keyboard.press("Enter")
    expect(cancel).to_be_focused()
    page.keyboard.press("Tab")
    page.keyboard.press("Enter")
    expect(confirm).to_be_disabled()
    page.keyboard.press("Escape")
    expect(dialog).to_be_visible()
    confirm.dispatch_event("click")
    page.wait_for_function("typeof window.releaseDeletion === 'function'")
    page.evaluate("window.releaseDeletion()")
    expect(dialog).to_have_count(0)
    expect(page.locator("#topic-search")).to_be_focused()
    expect(page.locator(".inline-message-success")).to_contain_text("Question A")
    expect(page.locator(".topic-card").filter(has_text="Question B")).to_have_count(1)
    expect(buttons.first).to_be_disabled()
    assert page.evaluate("window.deletedTopics") == ["topic-2"]


def main():
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    report = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            for name, width, height in CASES:
                page = browser.new_page(viewport={"width": width, "height": height})
                install_tauri_mock(page)
                page.goto(f"{BASE_URL}/#/topics", wait_until="networkidle")
                page.wait_for_selector(".topic-manage-page .topic-card")

                geometry = page.evaluate(
                    """
                    () => {
                      const root = document.querySelector('.topic-manage-page');
                      const grid = root?.querySelector('.topic-grid');
                      const overlay = root?.querySelector('.dialog-overlay');
                      const uploader = root?.querySelector('.image-uploader');
                      return {
                        viewport: [innerWidth, innerHeight],
                        documentScrollWidth: document.documentElement.scrollWidth,
                        bodyScrollWidth: document.body.scrollWidth,
                        rootWidth: root?.getBoundingClientRect().width,
                        gridWidth: grid?.getBoundingClientRect().width,
                        columns: grid ? getComputedStyle(grid).gridTemplateColumns : '',
                        cardCount: root?.querySelectorAll('.topic-card').length,
                        overlayDisplay: overlay ? getComputedStyle(overlay).display : 'none',
                        uploaderRole: uploader?.getAttribute('role'),
                        uploaderTabIndex: uploader?.getAttribute('tabindex')
                      };
                    }
                    """
                )
                if geometry["documentScrollWidth"] > width + 1 or geometry["bodyScrollWidth"] > width + 1:
                    raise AssertionError(
                        f"{name}: page horizontal overflow "
                        f"{geometry['documentScrollWidth']}/{geometry['bodyScrollWidth']} > {width}"
                    )
                if geometry["cardCount"] != len(TOPICS):
                    raise AssertionError(f"{name}: expected {len(TOPICS)} topic cards")

                # Compact layouts keep the page actions behind the ⋯ button.
                more = page.locator("[data-library-more-toggle]")
                compact = width <= 1100 or geometry["viewport"][1] <= 800
                if more.count() != int(compact):
                    raise AssertionError(f"{name}: page actions menu does not follow the compact layout")
                if compact:
                    more.click()
                page.locator(".header-actions .btn-brand").click()
                page.wait_for_selector(".dialog-overlay > .editor-dialog")
                modal = page.locator(".dialog-overlay > .editor-dialog")
                modal_geometry = page.evaluate(
                    """
                    () => {
                      const overlay = document.querySelector('.topic-manage-page .dialog-overlay');
                      const dialog = overlay?.querySelector('.dialog');
                      const uploader = overlay?.querySelector('.image-uploader');
                      uploader?.focus();
                      return {
                        overlayPosition: overlay ? getComputedStyle(overlay).position : '',
                        dialogMaxHeight: dialog ? getComputedStyle(dialog).maxHeight : '',
                        appOverflow: document.querySelector('.atlas-source-ui') ? getComputedStyle(document.querySelector('.atlas-source-ui')).overflow : '',
                        uploaderOutline: uploader ? getComputedStyle(uploader).outlineStyle : '',
                        uploaderTabIndex: uploader?.getAttribute('tabindex')
                      };
                    }
                    """
                )
                geometry["modal"] = modal_geometry
                if modal_geometry["overlayPosition"] != "fixed":
                    raise AssertionError(f"{name}: editor overlay is not fixed")
                if modal_geometry["uploaderTabIndex"] != "0":
                    raise AssertionError(f"{name}: uploader is not keyboard reachable")
                with page.expect_file_chooser(timeout=2000):
                    page.locator(".image-uploader").press("Enter")
                page.locator(".dialog-actions .btn-warm-sand").first.click()
                page.wait_for_selector(".topic-manage-page .dialog-overlay", state="detached")

                page.screenshot(path=str(REPORT_DIR / f"topic-{name}-current.png"), full_page=True)
                check_delete_target(page)
                report.append({"name": name, "geometry": geometry})
                page.close()
        finally:
            browser.close()
    print(json.dumps(report, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
