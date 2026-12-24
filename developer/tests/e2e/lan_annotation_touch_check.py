#!/usr/bin/env python3
"""Tablet marking in the reading exam: real touch events against the built app.

LAN mode is switched on the way the LAN shim does it (window.__LAN_MODE__).
The same words marked with a mouse outside LAN mode must store the same record.
Set LAN_ANNOTATION_BASE_URL (run_visual_regressions.py does) to reuse a server.
"""
from __future__ import annotations

import json
import os
import time

from playwright.sync_api import sync_playwright

from exam_freeze_visual_check import ASSET_ID, EXAM, MOCK, serve

BASE_URL_ENV = "LAN_ANNOTATION_BASE_URL"
VIEWPORT = {"width": 1180, "height": 820}
KEYBOARD_VIEWPORT = {"width": 1180, "height": 340}

# The freeze mock answers reads; this records the annotation writes on top of it.
RECORD = r"""
(() => {
  const invoke = window.__TAURI__.core.invoke;
  window.__saved = [];
  window.__TAURI__.core.invoke = async (command, args) => {
    if (command !== 'annotation_upsert') return invoke(command, args);
    window.__saved.push(args.cmd);
    return { ok: true, data: args.cmd };
  };
})();
"""

# Centres of the first words in the longest text run of one passage paragraph.
WORDS = """index => {
  const paragraph = document.querySelectorAll('#left p')[index];
  paragraph.scrollIntoView({ block: 'center' });
  const walker = document.createTreeWalker(paragraph, NodeFilter.SHOW_TEXT);
  let node, next;
  while ((next = walker.nextNode())) if (!node || next.length > node.length) node = next;
  return [...node.data.matchAll(/[A-Za-z]+/g)].slice(0, 6).map(match => {
    const range = document.createRange();
    range.setStart(node, match.index);
    range.setEnd(node, match.index + match[0].length);
    const box = range.getBoundingClientRect();
    return { start: match.index, end: match.index + match[0].length, x: box.x + box.width / 2, y: box.y + box.height / 2 };
  });
}"""

# The centre of the first line of the saved mark. Marking splits the paragraph's
# text nodes, so WORDS no longer points at the marked words.
MARK = """() => {
  const mark = document.querySelector('#left .hl');
  mark.scrollIntoView({ block: 'center' });
  const box = mark.getClientRects()[0];
  return [box.x + box.width / 2, box.y + box.height / 2];
}"""


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def touch(session, kind, *points):
    session.send("Input.dispatchTouchEvent", {"type": kind, "touchPoints": [{"x": x, "y": y} for x, y in points]})


def swipe(session, start, end, steps=5, rest=0):
    touch(session, "touchStart", start)
    for step in range(1, steps + 1):
        touch(session, "touchMove", tuple(a + (b - a) * step / steps for a, b in zip(start, end)))
    if rest:
        # A finger that stops before lifting starts no fling; a fling would eat the next tap.
        time.sleep(rest)
        touch(session, "touchMove", end)
    touch(session, "touchEnd")


def tap(session, point):
    touch(session, "touchStart", point)
    touch(session, "touchEnd")


def open_exam(browser, base, lan):
    context = browser.new_context(viewport=VIEWPORT, has_touch=lan, reduced_motion="reduce")
    mock = (MOCK.replace("__EXAM__", json.dumps(EXAM.read_text(encoding="utf-8")))
            .replace("__ASSET__", ASSET_ID).replace("__SUITE__", "suite-touch").replace("__REVIEW__", "attempt-touch"))
    context.add_init_script(mock)
    context.add_init_script(RECORD)
    if lan:
        context.add_init_script("window.__LAN_MODE__ = true")
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto(f"{base}/#/reading/{ASSET_ID}", wait_until="networkidle")
    page.wait_for_selector("#left p")
    return context, page, errors


def saved_anchor(page):
    page.wait_for_function("window.__saved.some(row => row.kind === 'highlight')")
    row = page.evaluate("window.__saved.find(row => row.kind === 'highlight')")
    return {"scope": row["scope"], "kind": row["kind"], **row["anchor"]}


def check_tablet(browser, base):
    context, page, errors = open_exam(browser, base, lan=True)
    session = context.new_cdp_session(page)
    words = page.evaluate(WORDS, 5)
    first, last = words[1], words[4]

    swipe(session, (first["x"], first["y"]), (last["x"], last["y"]))
    page.wait_for_selector("#selbar.is-open")
    require(page.evaluate("getSelection().isCollapsed"), "a swipe must not raise the system selection")
    bar = page.locator("#selbar").bounding_box()
    require(bar["y"] > last["y"] or bar["y"] + bar["height"] < first["y"], f"the bar covers the swipe: {bar}")
    page.locator("#btnHL").tap()
    page.wait_for_selector("#left .hl")
    anchor = saved_anchor(page)

    before = page.evaluate("document.querySelector('#left').scrollTop")
    swipe(session, (first["x"], 600), (first["x"] + 10, 250), rest=0.3)
    page.wait_for_function("top => document.querySelector('#left').scrollTop > top", arg=before)
    require(not page.locator("#selbar.is-open").count(), "a vertical swipe must only scroll")

    point = page.evaluate(MARK)
    page.wait_for_timeout(500)
    tap(session, point)
    page.wait_for_selector("#selbar.is-open[data-tapped=highlight]")
    require(page.locator("#btnHL").is_hidden(), "a tapped highlight offers Note and Remove only")

    page.locator("#btnNote").tap()
    page.wait_for_selector("#reading-note-editor textarea", state="visible")
    page.set_viewport_size(KEYBOARD_VIEWPORT)
    page.wait_for_function("height => document.querySelector('#reading-note-editor').getBoundingClientRect().bottom <= height",
                           arg=KEYBOARD_VIEWPORT["height"])
    editor = page.locator("#reading-note-editor").bounding_box()
    require(editor["y"] >= 0, f"the note editor left the reduced viewport: {editor}")
    require(page.locator("#reading-note-editor textarea").evaluate("el => parseFloat(getComputedStyle(el).fontSize)") >= 16,
            "iOS zooms a field under 16px")
    page.locator("#reading-note-editor .reading-note-close").tap()
    page.set_viewport_size(VIEWPORT)

    point = page.evaluate(MARK)
    page.wait_for_timeout(500)
    tap(session, point)
    page.locator("#selbar.is-open [data-role=remove-highlight]").tap()
    page.wait_for_selector("#left .hl", state="detached")
    require(not errors, f"page errors: {errors}")
    context.close()
    return anchor


def check_desktop(browser, base, words_index=5):
    context, page, errors = open_exam(browser, base, lan=False)
    words = page.evaluate(WORDS, words_index)
    page.mouse.move(10, 10)
    page.evaluate("""([index, start, end]) => {
      const walker = document.createTreeWalker(document.querySelectorAll('#left p')[index], NodeFilter.SHOW_TEXT);
      let node, next;
      while ((next = walker.nextNode())) if (!node || next.length > node.length) node = next;
      const range = document.createRange();
      range.setStart(node, start);
      range.setEnd(node, end);
      getSelection().removeAllRanges();
      getSelection().addRange(range);
    }""", [words_index, words[1]["start"], words[4]["end"]])
    page.locator("#btnHL").click()
    anchor = saved_anchor(page)
    require(not page.evaluate("document.documentElement.classList.contains('lan-annotate')"),
            "tablet annotation ran outside LAN mode")
    require(not errors, f"page errors: {errors}")
    context.close()
    return anchor


def main() -> int:
    attached = os.environ.get(BASE_URL_ENV)
    process, base = (None, attached.rstrip("/")) if attached else serve()
    try:
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(headless=True)
            try:
                tablet, desktop = check_tablet(browser, base), check_desktop(browser, base)
            finally:
                browser.close()
    finally:
        if process:
            process.kill()
    require(tablet == desktop, f"tablet and desktop stored different records: {tablet} != {desktop}")
    print(json.dumps({"status": "passed", "anchor": tablet}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
