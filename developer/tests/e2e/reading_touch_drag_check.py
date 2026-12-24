"""Tablet (LAN mode) drag questions, driven by real touch events over CDP."""
import json
import os
import re
from contextlib import contextmanager
from pathlib import Path

from playwright.sync_api import expect, sync_playwright
from exam_freeze_visual_check import serve

FIXTURE = Path(__file__).resolve().parents[1] / 'dev-mock/fixtures/reading/p1-high-01.json'
PAYLOAD = json.loads(FIXTURE.read_text(encoding='utf-8'))

MOCK = r"""
(() => {
  const payload = __PAYLOAD__;
  const asset = {schemaVersion: 1, id: 'p1-high-01', fingerprint: 'fixture', title: payload.meta.title,
    category: payload.meta.category, activity: 'reading', pdfOnly: false};
  const data = {list_settings: [], reading_list_assets: [asset], reading_get_asset_payload: {asset, payload},
    timer_read: {elapsedSeconds: 0, shouldAutoSubmit: false}, endless_list_active: [], suite_list_active: []};
  window.__TAURI__ = {core: {invoke: async command => ({ok: true, data: data[command] ?? null})}};
  window.__TAURI_INTERNALS__ = {};
})();
"""


@contextmanager
def tablet(browser, base, lan):
    context = browser.new_context(viewport={'width': 1180, 'height': 820}, has_touch=True, is_mobile=True)
    try:
        page = context.new_page()
        errors = []
        page.on('pageerror', lambda error: errors.append(str(error)))
        page.add_init_script(MOCK.replace('__PAYLOAD__', json.dumps(PAYLOAD)))
        if lan:
            page.add_init_script('window.__LAN_MODE__ = true')
        page.goto(f'{base}/#/reading/p1-high-01')
        expect(page.locator('.headings-pool .drag-item').first).to_be_visible()
        cdp = context.new_cdp_session(page)

        def touch(kind, *points):
            cdp.send('Input.dispatchTouchEvent', {'type': kind, 'touchPoints': [
                {'x': x, 'y': y, 'id': index} for index, (x, y) in enumerate(points)]})

        yield page, touch
        assert not errors, errors
    finally:
        context.close()


def middle(locator):
    box = locator.bounding_box()
    return box['x'] + box['width'] / 2, box['y'] + box['height'] / 2


def move(page, touch, start, end, steps=10):
    for step in range(1, steps + 1):
        touch('touchMove', tuple(a + (b - a) * step / steps for a, b in zip(start, end)))
        page.wait_for_timeout(16)


def drag(page, touch, start, end, hold=0):
    touch('touchStart', start)
    page.wait_for_timeout(hold)
    move(page, touch, start, end)
    touch('touchEnd')
    page.wait_for_timeout(100)


def check_touch_drag(browser, base):
    with tablet(browser, base, lan=True) as (page, touch):
        options = page.locator('.headings-pool .drag-item')
        zones = page.locator('#left .paragraph-dropzone, #left .match-dropzone')
        chips = page.locator('.dragdrop-chip')
        ghost = page.locator('.reading-drag-ghost')

        options.nth(1).tap()
        expect(options.nth(1)).to_have_class(re.compile('drag-option-selected'))
        options.nth(1).tap()
        expect(page.locator('.drag-option-selected')).to_have_count(0)

        # Sideways picks up at once; the copy exists only while dragging.
        start, target = middle(options.nth(1)), middle(zones.nth(0))
        touch('touchStart', start)
        move(page, touch, start, target)
        expect(ghost).to_have_count(1)
        expect(page.locator('.drag-over')).to_have_count(1)
        touch('touchEnd')
        expect(zones.nth(0)).to_have_attribute('data-answer-value', 'ii')
        expect(ghost).to_have_count(0)
        expect(page.locator('.drag-option-selected')).to_have_count(0)

        # Between two gaps the finger travels vertically, so the answer is held first.
        drag(page, touch, middle(chips.first), middle(zones.nth(1)), hold=250)
        expect(zones.nth(1)).to_have_attribute('data-answer-value', 'ii')
        expect(zones.nth(0)).to_have_attribute('data-answer-value', '')

        drag(page, touch, middle(chips.first), middle(options.nth(0)))
        expect(chips).to_have_count(0)

        drag(page, touch, middle(options.nth(2)), target, hold=250)
        expect(zones.nth(0)).to_have_attribute('data-answer-value', 'iii')

        # A second finger abandons the drag.
        start = middle(options.nth(3))
        touch('touchStart', start)
        move(page, touch, start, middle(zones.nth(1)))
        touch('touchStart', middle(zones.nth(1)), (60, 300))
        expect(ghost).to_have_count(0)
        touch('touchEnd')
        expect(zones.nth(1)).to_have_attribute('data-answer-value', '')

        # A quick vertical swipe on an option scrolls the pane instead.
        start = middle(options.nth(2))
        drag(page, touch, start, (start[0], start[1] - 200))
        page.wait_for_function("document.querySelector('#right').scrollTop > 0")
        expect(chips).to_have_count(1)


def check_nothing_outside_lan(browser, base):
    with tablet(browser, base, lan=False) as (page, touch):
        option = page.locator('.headings-pool .drag-item').nth(1)
        expect(page.locator('.touch-drag')).to_have_count(0)
        assert option.evaluate('node => getComputedStyle(node).touchAction') == 'auto'
        start = middle(option)
        touch('touchStart', start)
        move(page, touch, start, (start[0] - 80, start[1]))
        expect(page.locator('.reading-drag-ghost')).to_have_count(0)
        expect(option).to_have_attribute('draggable', 'true')
        touch('touchCancel')


def main():
    process = None
    base = os.environ.get('READING_UNIFIED_VISUAL_BASE_URL')
    if not base:
        process, base = serve()
    try:
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch()
            try:
                check_touch_drag(browser, base)
                check_nothing_outside_lan(browser, base)
            finally:
                browser.close()
    finally:
        if process:
            process.terminate()
    print('reading touch drag: ok')


if __name__ == '__main__':
    main()
