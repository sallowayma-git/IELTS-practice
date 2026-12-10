#!/usr/bin/env python3
"""Screenshot the writing Compose page (/writing) and the Evaluating wait page.

    python developer/tests/e2e/compose_preview.py

Starts the Vite dev server on port 4183 (same helpers as design_system_preview.py),
mocks the writing Tauri commands in the page with an init script (DEV only, test
side, never shipped), and captures into reports/:

    compose-dev.png            empty compose, 1440x900
    compose-typed-dev.png      compose with a ~280 word essay, 1440x900
    compose-dev-1024.png       compose with the essay, 1024x768
    evaluating-dev.png         evaluating wait page, 1440x900
    evaluating-dev-t0/t1/t2.png  preparation, waiting for a model, and receiving output

The evaluation fixture releases one event at a time and verifies the status
and committed progress independently, including after a reload.
"""
from __future__ import annotations

import json
import sys

from playwright.sync_api import expect, sync_playwright

from design_system_preview import REPORTS, start_dev_server, stop_process, wait_for_server

PORT = 4183
BASE_URL = f"http://127.0.0.1:{PORT}"

ESSAY_SENTENCES = [
    "Some people believe that the best way to reduce traffic congestion in large cities is to build more roads, while others argue that public transport deserves most of the investment.",
    "In my view, expanding road capacity offers only a temporary remedy, because new lanes quickly attract additional drivers and the original congestion returns within a few years.",
    "The first reason is that a reliable metro network allows commuters to travel quickly regardless of the weather or the time of day.",
    "Furthermore, buses and trams can carry far more passengers per hour than private cars, so they use limited urban space far more efficiently.",
    "Cities that have invested heavily in rail systems, such as Tokyo and Singapore, show that residents will readily leave their cars at home when alternatives are fast and affordable.",
    "Critics often point out that such projects are expensive and take many years to complete, which is a fair concern for governments with limited budgets.",
    "However, the long-term economic benefits, including shorter journey times, lower pollution and higher property values near stations, usually outweigh the initial cost.",
    "Road building also tends to encourage urban sprawl, pushing homes and workplaces further apart and making every trip longer for everyone.",
    "A balanced strategy would therefore prioritise public transport while managing private vehicle use through congestion charges and dedicated bus lanes.",
    "Such measures would give people genuine choice, and over time they would reshape travel habits in ways that road expansion alone never could.",
    "In conclusion, although new roads may bring short-term relief, sustained investment in public transport is the more effective answer to urban congestion.",
    "For these reasons, I believe public transport should receive the greater share of funding.",
]
TOPIC_TEXT = (
    "Some people think that the best way to solve traffic congestion in big cities is to build more roads. "
    "Others believe that public transport should be the main priority. Discuss both views and give your opinion."
)
ESSAY = " ".join(ESSAY_SENTENCES)
EVAL_DRAFT = {
    "taskType": "task2",
    "mode": "freeform",
    "assetId": None,
    "promptSnapshot": TOPIC_TEXT,
    "contentText": ESSAY,
    "wordCount": len(ESSAY.split()),
}
EVAL_EVENTS = [
    {"sequence": 1, "eventType": "stage", "stage": "preparing"},
]

MOCK_SCRIPT = """
(() => {
  const draft = __DRAFT__;
  const events = draft && sessionStorage.getItem('writing-preview-events')
    ? JSON.parse(sessionStorage.getItem('writing-preview-events'))
    : __EVENTS__;
  const evaluationId = 'eval-preview-1';
  window.appendEvaluationEvents = incoming => {
    events.push(...incoming);
    sessionStorage.setItem('writing-preview-events', JSON.stringify(events));
  };
  window.__TAURI__ = window.__TAURI__ || {};
  window.__TAURI_INTERNALS__ = window.__TAURI_INTERNALS__ || {};
  window.__TAURI__.core = {
    invoke: async (command, args) => {
      if (command === 'writing_get_draft') return { ok: true, data: draft };
      if (command === 'writing_get_evaluation') {
        const terminal = events.findLast(e => (!e.evaluationId || e.evaluationId === evaluationId) &&
          ['completed', 'interrupted'].includes(e.eventType));
        return { ok: true, data: { id: evaluationId, status: terminal?.eventType || 'running', taskType: 'task2' } };
      }
      if (command === 'writing_list_evaluation_events') {
        const after = Number(args?.afterSequence || 0);
        return { ok: true, data: events.filter((e) => e.sequence > after) };
      }
      if (command === 'writing_cancel_evaluation') return { ok: true, data: false };
      if (command === 'writing_clone_draft') {
        return new Promise(resolve => {
          window.releaseDraftClone = success => resolve(success
            ? { ok: true, data: { attemptId: 'preview-editable-copy' } }
            : { ok: false, error: { code: 'clone_failed', message: 'Fixture clone failed.' } });
        });
      }
      if (command === 'list_settings') return { ok: true, data: [] };
      if (command === 'ai_list_configs') return { ok: true, data: [] };
      if (command === 'get_app_info') return { name: 'ielts-practice', version: '0.1.0', tauriVersion: '2', productName: 'IELTS Practice', host: 'tauri' };
      return { ok: true, data: null };
    }
  };
})();
"""

EVALUATION_SAMPLE = """
() => {
  const track = document.querySelector('.evaluating-page [role=progressbar]');
  return {
    stage: document.querySelector('.progress-header').dataset.evaluationStage,
    activity: document.querySelector('.progress-status').dataset.evaluationActivity,
    progress: track.getAttribute('aria-valuenow'),
  };
}
"""

COMPOSE_METRICS = """
() => ({
  submitDisabled: document.querySelector('.submit-btn')?.disabled ?? null,
  submitBg: getComputedStyle(document.querySelector('.submit-btn')).backgroundColor,
  submitColor: getComputedStyle(document.querySelector('.submit-btn')).color,
  submitOpacity: getComputedStyle(document.querySelector('.submit-btn')).opacity,
  wordCount: document.querySelector('.word-status strong')?.textContent || null,
  warning: document.querySelector('.word-status strong')?.classList.contains('is-warning') ?? null,
  essayFont: getComputedStyle(document.querySelector('.essay-input')).fontFamily.slice(0, 40),
  essayBox: Math.round(document.querySelector('.essay-input').getBoundingClientRect().height),
  pageScrollWidth: document.documentElement.scrollWidth,
  viewportWidth: window.innerWidth,
})
"""


def open_page(browser, width: int, height: int, route: str):
    page = browser.new_page(viewport={"width": width, "height": height})
    page.add_init_script(MOCK_SCRIPT.replace("__DRAFT__", json.dumps(None))
                         .replace("__EVENTS__", "[]"))
    return page


def open_evaluating_page(browser):
    page = browser.new_page(viewport={"width": 1440, "height": 900})
    page.add_init_script(MOCK_SCRIPT.replace("__DRAFT__", json.dumps(EVAL_DRAFT, ensure_ascii=False))
                         .replace("__EVENTS__", json.dumps(EVAL_EVENTS, ensure_ascii=False)))
    return page


def progress_event(sequence, stage, completed, activity, **details):
    return {
        "sequence": sequence,
        "eventType": "progress",
        "stage": stage,
        "payload": {"completed": completed, "total": 5, "activity": activity, **details},
    }


def check_evaluation(page, base_url):
    page.goto(f"{base_url}/#/evaluating/attempt-preview-1", wait_until="networkidle", timeout=60_000)
    track = page.locator(".evaluating-page [role=progressbar]")
    activity = page.locator(".progress-status")
    log = page.locator(".rail-log .log-message")
    expect(page.locator(".essay-content")).to_have_text(ESSAY)
    assert track.get_attribute("aria-valuenow") is None
    expect(log).to_have_text(["准备中"])
    frames = [page.evaluate(EVALUATION_SAMPLE)]
    page.screenshot(path=str(REPORTS / "evaluating-dev-t0.png"))

    page.evaluate("window.appendEvaluationEvents", [progress_event(2, "scoring", 1, "waiting")])
    expect(activity).to_have_attribute("data-evaluation-activity", "waiting")
    expect(track).to_have_attribute("aria-valuenow", "20")
    expect(log).to_have_text(["准备中", "评分中"])
    frames.append(page.evaluate(EVALUATION_SAMPLE))
    page.screenshot(path=str(REPORTS / "evaluating-dev-t1.png"))

    page.evaluate("window.appendEvaluationEvents", [
        {"sequence": 3, "eventType": "stage", "stage": "scoring"},
        progress_event(4, "scoring", 1, "receiving", received=1),
    ])
    expect(activity).to_have_attribute("data-evaluation-activity", "receiving")
    expect(activity).to_contain_text("已收到模型输出，正在处理")
    expect(track).to_have_attribute("aria-valuenow", "20")
    expect(log).to_have_text(["准备中", "评分中"])
    frames.append(page.evaluate(EVALUATION_SAMPLE))
    page.screenshot(path=str(REPORTS / "evaluating-dev-t2.png"))
    assert page.locator(".progress-bar-activity").evaluate(
        "(node) => getComputedStyle(node, '::after').animationName"
    ) != "none"
    page.emulate_media(reduced_motion="reduce")
    assert page.locator(".progress-bar-activity").evaluate(
        "(node) => getComputedStyle(node, '::after').animationName"
    ) == "none"
    expect(activity).to_have_attribute("data-evaluation-activity", "receiving")
    page.emulate_media(reduced_motion="no-preference")

    page.evaluate("window.appendEvaluationEvents", [
        progress_event(5, "reviewing", 3, "receiving", received=4, reviewCompleted=1, reviewTotal=2),
        {"sequence": 99, "eventType": "completed", "evaluationId": "older-evaluation-id"},
    ])
    expect(activity).to_contain_text("1/2")
    expect(track).to_have_attribute("aria-valuenow", "60")
    expect(log).to_have_text(["准备中", "评分中", "详解生成中"])
    page.reload(wait_until="networkidle")
    expect(track).to_have_attribute("aria-valuenow", "60")
    expect(page.locator(".progress-header")).to_have_attribute("data-evaluation-stage", "reviewing")
    expect(activity).to_contain_text("1/2")
    expect(log).to_have_text(["准备中", "评分中", "详解生成中"])
    page.screenshot(path=str(REPORTS / "evaluating-dev.png"))

    page.evaluate("""() => {
        const router = document.querySelector('#app').__vue_app__.config.globalProperties.$router;
        router.beforeEach(to => {
            if (to.name === 'Result') return new Promise(resolve => { window.releaseResult = resolve });
        });
    }""")
    page.evaluate("window.appendEvaluationEvents", [progress_event(6, "finalizing", 4, "working")])
    expect(track).to_have_attribute("aria-valuenow", "80")
    expect(page.locator(".progress-header")).to_have_attribute("data-evaluation-stage", "finalizing")
    expect(log).to_have_text(["评分中", "详解生成中", "保存评测结果中"])
    page.evaluate("window.appendEvaluationEvents", [{"sequence": 7, "eventType": "completed"}])
    expect(track).to_have_attribute("aria-valuenow", "100")
    expect(page.locator(".progress-bar-activity")).to_have_count(0)
    page.wait_for_function("window.releaseResult !== undefined")
    page.evaluate("window.releaseResult()")
    page.wait_for_url("**/#/result/attempt-preview-1")
    return frames


def check_interrupted_evaluation(page, base_url):
    page.goto(f"{base_url}/#/evaluating/attempt-preview-1", wait_until="networkidle", timeout=60_000)
    page.evaluate("window.appendEvaluationEvents", [
        progress_event(2, "scoring", 1, "waiting"),
        {"sequence": 3, "eventType": "interrupted"},
    ])
    expect(page.locator(".progress-header")).to_have_attribute("data-evaluation-stage", "interrupted")
    expect(page.locator(".evaluating-page [role=progressbar]")).to_have_attribute("aria-valuenow", "20")
    expect(page.locator(".progress-bar-activity")).to_have_count(0)
    expect(page.get_by_role("button", name="重试评分")).to_be_enabled()
    page.reload(wait_until="networkidle")
    expect(page.locator(".progress-header")).to_have_attribute("data-evaluation-stage", "interrupted")


def check_cancel_completion_race(page, base_url, clone_succeeds):
    page.goto(f"{base_url}/#/evaluating/attempt-preview-1", wait_until="networkidle", timeout=60_000)
    page.evaluate("window.appendEvaluationEvents", [progress_event(2, "scoring", 1, "waiting")])
    track = page.locator(".evaluating-page [role=progressbar]")
    expect(track).to_have_attribute("aria-valuenow", "20")
    page.evaluate("""blockResult => {
        const router = document.querySelector('#app').__vue_app__.config.globalProperties.$router;
        window.resultAttempts = 0;
        router.beforeEach(to => {
            if (to.name === 'Compose') return false;
            if (to.name === 'Result') {
                window.resultAttempts += 1;
                return !blockResult || window.resultAttempts > 1;
            }
        });
    }""", clone_succeeds)

    page.get_by_role("button", name="取消评分").click()
    page.wait_for_function("typeof window.releaseDraftClone === 'function'")
    page.evaluate("window.appendEvaluationEvents", [{"sequence": 3, "eventType": "completed"}])
    expect(track).to_have_attribute("aria-valuenow", "100")
    open_result = page.get_by_role("button", name="查看结果")
    expect(open_result).to_be_disabled()
    # Keep the pending clone beyond the completion animation's auto-open timer.
    page.wait_for_timeout(300)
    assert page.evaluate("window.resultAttempts") == 0
    page.evaluate("window.releaseDraftClone", clone_succeeds)

    if clone_succeeds:
        page.wait_for_function("window.resultAttempts === 1")
        expect(open_result).to_be_enabled()
        open_result.click()
    page.wait_for_url("**/#/result/attempt-preview-1")


def fill_compose(page) -> None:
    page.fill("#custom-topic-text", TOPIC_TEXT)
    page.fill("textarea.essay-input", ESSAY)
    page.wait_for_timeout(300)


def capture(base_url: str) -> tuple[list[str], dict]:
    errors: list[str] = []
    metrics: dict = {}
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            # Empty compose, 1440x900.
            page = open_page(browser, 1440, 900, "/writing")
            page.on("pageerror", lambda error: errors.append(f"pageerror: {error}"))
            page.goto(f"{base_url}/#/writing", wait_until="networkidle", timeout=60_000)
            page.wait_for_selector(".compose-page .essay-input")
            page.evaluate("document.fonts.ready.then(() => true)")
            page.wait_for_timeout(300)
            metrics["compose-empty"] = page.evaluate(COMPOSE_METRICS)
            page.screenshot(path=str(REPORTS / "compose-dev.png"))
            page.close()

            # Typed essay, 1440x900.
            page = open_page(browser, 1440, 900, "/writing")
            page.on("pageerror", lambda error: errors.append(f"pageerror: {error}"))
            page.goto(f"{base_url}/#/writing", wait_until="networkidle", timeout=60_000)
            page.wait_for_selector(".compose-page .essay-input")
            fill_compose(page)
            metrics["compose-typed-1440"] = page.evaluate(COMPOSE_METRICS)
            page.screenshot(path=str(REPORTS / "compose-typed-dev.png"))
            page.close()

            # Typed essay, 1024x768.
            page = open_page(browser, 1024, 768, "/writing")
            page.on("pageerror", lambda error: errors.append(f"pageerror: {error}"))
            page.goto(f"{base_url}/#/writing", wait_until="networkidle", timeout=60_000)
            page.wait_for_selector(".compose-page .essay-input")
            fill_compose(page)
            metrics["compose-typed-1024"] = page.evaluate(COMPOSE_METRICS)
            page.screenshot(path=str(REPORTS / "compose-dev-1024.png"), full_page=True)
            page.close()

            page = open_evaluating_page(browser)
            page.on("pageerror", lambda error: errors.append(f"pageerror: {error}"))
            metrics["evaluating-frames"] = check_evaluation(page, base_url)
            page.close()

            page = open_evaluating_page(browser)
            page.on("pageerror", lambda error: errors.append(f"pageerror: {error}"))
            check_interrupted_evaluation(page, base_url)
            page.close()

            for clone_succeeds in (False, True):
                page = open_evaluating_page(browser)
                page.on("pageerror", lambda error: errors.append(f"pageerror: {error}"))
                check_cancel_completion_race(page, base_url, clone_succeeds)
                page.close()
        finally:
            browser.close()
    return errors, metrics


def main() -> int:
    process = None
    try:
        process = start_dev_server(PORT)
        wait_for_server(process, BASE_URL)
        errors, metrics = capture(BASE_URL)
    except (RuntimeError, OSError) as error:
        print(f"compose preview failed: {error}", file=sys.stderr)
        return 1
    finally:
        stop_process(process)
    print(json.dumps(metrics, ensure_ascii=False, indent=1))
    for line in errors:
        print(line, file=sys.stderr)
    for name in ("compose-dev.png", "compose-typed-dev.png", "compose-dev-1024.png",
                 "evaluating-dev.png", "evaluating-dev-t0.png", "evaluating-dev-t1.png", "evaluating-dev-t2.png"):
        print(f"wrote {REPORTS / name}")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
