"""Verify localized learning screens and retained data in Chromium."""
from __future__ import annotations

import argparse
import re
import subprocess
import tempfile
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

from design_system_preview import free_tcp_port, start_dev_server, stop_process, wait_for_server
from expression_study_flow import check_expressions
from notebook_preview import MOCK as NOTEBOOK_MOCK, WEEKLY_MOCK
from writing_simulation_flow import MOCK as WRITING_MOCK


OVERVIEW_MOCK = r"""
(() => {
  const ok = data => ({ ok: true, data });
  window.overviewReads = 0;
  const invoke = async (command, args = {}) => {
    const today = new Date(Date.now() + 8 * 3600000).toISOString().slice(0, 10);
    if (command === 'history_activity_days') {
      window.overviewReads++;
      return ok([
        { day: '2026-10-12', activity: 'reading', count: 3 },
        { day: '2026-10-18', activity: 'listening', count: 1 }
      ]);
    }
    if (command === 'list_history') {
      const items = args.query.activity === 'listening' ? [{
        id: 'sunday', activity: 'listening', status: 'completed', title: 'Field trip',
        submittedAt: '2026-10-18T15:57:00Z', scoreValue: 0.75, scoreScale: 'ratio'
      }] : [];
      return ok({ items, total: items.length, offset: 0, limit: 40 });
    }
    if (command === 'day_moods') return ok({ today, moods: {} });
    if (command === 'checklist') return ok({ today, tasks: [], lists: [] });
    if (command === 'jiufen_restore' || command === 'jiufen_is_connected') return false;
    if (command === 'jiufen_draft_assets' || command === 'jiufen_library') return [];
    if (command.startsWith('plugin:event|')) return 1;
    return ok([]);
  };
  window.__TAURI_INTERNALS__ = { invoke, transformCallback: () => 1, unregisterCallback() {} };
})();
"""


VOCABULARY_MOCK = r"""
(() => {
  const ok = data => ({ ok: true, data });
  const values = new Map([
    ['vocabulary-active-list', 'all'],
    ['vocabulary-study-plan', { defaultMode: 'dictation' }],
    ['vocabulary-dictation-session', {
      version: 2, sessionId: 'old-local-round', poolLabel: '已听写错词',
      pool: { kind: 'dictationMistakes', listIds: [] }, queue: [{ itemId: 'word-one', copy: 0 }], index: 0
    }],
  ]);
  const word = { id: 'word-one', term: 'cedar', normalizedTerm: 'cedar', tags: [], definition: '雪松' };
  const invoke = async (command, args = {}) => {
    if (command === 'list_settings') {
      return ok(args.namespace === 'frontend-preferences' ? [...values].map(([key, value]) => ({ key, value })) : []);
    }
    if (command === 'vocab_list') return ok(args.offset ? [] : [word]);
    if (command === 'jiufen_restore' || command === 'jiufen_is_connected') return false;
    if (command === 'jiufen_draft_assets' || command === 'vocab_books') return [];
    if (command === 'idictation_article_books') return [{ id: 'one', title: '原版书目', available: true }];
    if (command.startsWith('plugin:event|')) return 1;
    return ok([]);
  };
  window.__TAURI_INTERNALS__ = { invoke, transformCallback: () => 1, unregisterCallback() {} };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
})();
"""


def switch_language(page, locale):
    page.evaluate("locale => import('/src/i18n/index.js').then(module => module.applyUiLocale(locale))", locale)
    expect(page.locator("html")).to_have_attribute("lang", locale)


def check_overview(page, url):
    page.clock.install(time="2026-10-18T15:59:30Z")
    page.add_init_script(OVERVIEW_MOCK)
    page.goto(f"{url}/#/?view=overview")
    week = page.locator('[data-kpi="week"]')
    date = page.locator('.library-workspace-header .page-header-kicker')
    latest = page.locator('[data-record-id="sunday"] .dash-record__time')
    expect(week.locator(".stat-label")).to_have_text("最近七天练习")
    expect(week.locator(".stat-value span").first).to_have_text("4")
    expect(date).to_contain_text("10月18日")
    switch_language(page, "en-US")
    expect(week.locator(".stat-label")).to_have_text("Last 7 days")
    expect(date).to_have_text("Oct 18 · Sun")
    expect(latest).to_have_text("2 minutes ago")
    expect(page.locator("[data-dashboard-kpis]")).not_to_contain_text(re.compile(r"[\u4e00-\u9fff]"))
    expect(page.locator('[data-reading-category-card="P1"] .category-title')).to_have_text("First passage")
    page.get_by_role("button", name="Customize overview").click()
    dialog = page.locator("[data-overview-layout-dialog]")
    expect(dialog).not_to_contain_text(re.compile(r"[\u4e00-\u9fff]"))
    dialog.get_by_role("button", name="Done").click()

    reads = page.evaluate("window.overviewReads")
    page.clock.fast_forward(61_000)
    expect(date).to_have_text("Oct 19 · Mon")
    expect(week.locator(".stat-value span").first).to_have_text("1")
    expect(week.locator(".kpi-unit")).to_have_text("session")
    expect(week.locator(".kpi-sub")).to_have_text("Listening 1")
    expect(latest).to_have_text("Yesterday")
    assert page.evaluate("window.overviewReads") > reads
    bounds = page.evaluate("""async () => {
        const { requestFor } = await import('/src/modules/history/widgetData.js')
        return requestFor({ id: 'score-trends', days: 7 }, {})[1]
    }""")
    assert bounds == {"startDate": "2026-10-13", "endDate": "2026-10-19"}, bounds

    reads = page.evaluate("window.overviewReads")
    page.clock.set_system_time("2026-10-19T16:05:00Z")
    page.evaluate("document.dispatchEvent(new Event('visibilitychange'))")
    expect(date).to_have_text("Oct 20 · Tue")
    expect(latest).to_have_text("2 days ago")
    assert page.evaluate("window.overviewReads") > reads
    switch_language(page, "zh-CN")
    expect(week.locator(".kpi-sub")).to_have_text("听力 1")
    expect(date).to_contain_text("10月20日")


def check_writing(page, url):
    page.add_init_script(WRITING_MOCK)
    page.goto(f"{url}/#/writing/simulation")
    expect(page.get_by_role("heading", name="写作全套模拟")).to_be_visible()
    page.get_by_role("link", name="组卷").click()
    setup = page.get_by_role("dialog", name="写作组卷")
    expect(setup).to_contain_text("Task 1 + Task 2，共 60 分钟")
    setup.get_by_role("button", name="自己选").click()
    setup.get_by_role("button", name="去选题").click()
    expect(page.locator(".topic-card").filter(has_text="A chart compares rail journeys")).to_be_visible()
    switch_language(page, "en-US")
    expect(page.get_by_role("textbox", name="Search questions", exact=True)).to_be_visible()
    # This window is compact: the category filter is behind the filter button.
    page.locator("[data-library-filter-toggle]").click()
    expect(page.get_by_role("combobox", name="Question category")).to_be_visible()
    page.locator("[data-library-filter-done]").click()
    for title in ("A chart compares rail journeys", "Should schools teach practical skills?"):
        page.locator(".topic-card").filter(has_text=title).locator("[data-writing-suite-pick]").click()
    page.locator("[data-custom-suite-confirm]").click()
    editor = page.get_by_role("textbox", name="Task 1 draft")
    editor.fill("Exercise text keeps its original language.")
    switch_language(page, "zh-CN")
    expect(page.get_by_role("textbox", name="Task 1 草稿")).to_have_value("Exercise text keeps its original language.")


def check_notebook(page, url):
    mock = NOTEBOOK_MOCK.replace(
        "switch (command) {",
        "switch (command) {\n"
        "case 'coach_notebook_preference_queue': return { ok: true, data: { enabled: false, cards: [] } };",
        1,
    )
    page.add_init_script(WEEKLY_MOCK + mock)
    page.goto(f"{url}/#/notebook")
    expect(page.get_by_role("heading", level=1, name="札记")).to_be_visible()
    card = page.locator("[data-notebook-day]").first
    expect(card).to_be_visible()
    title = card.locator(".notebook-day-card__title")
    expect(title).to_contain_text(re.compile(r"[\u4e00-\u9fff]"))
    switch_language(page, "en-US")
    expect(page.get_by_role("heading", level=1, name="Notebook")).to_be_visible()
    expect(page.get_by_role("button", name="Previous month")).to_be_visible()
    expect(title).not_to_contain_text(re.compile(r"[\u4e00-\u9fff]"))
    expect(title).to_contain_text(re.compile(r"[A-Za-z]"))
    switch_language(page, "zh-CN")
    expect(title).to_contain_text(re.compile(r"[\u4e00-\u9fff]"))


def check_vocab_and_idictation(page, url):
    page.add_init_script(VOCABULARY_MOCK)
    page.goto(f"{url}/#/vocabulary")
    expect(page.get_by_role("heading", level=1, name="生词本")).to_be_visible()
    # An unfinished round comes back behind the resume prompt, with its stored title.
    page.get_by_role("button", name="继续", exact=True).click()
    stage = page.locator("[data-dictation-stage]")
    expect(stage.locator(".stage__title")).to_have_text("已听写错词")
    expect(stage.locator(".stage__count")).to_have_text("0 / 1")
    switch_language(page, "en-US")
    expect(page.get_by_role("heading", level=1, name="Vocabulary")).to_be_visible()
    expect(page.get_by_role("heading", name="Local dictation")).to_be_visible()
    expect(stage.locator(".stage__count")).to_have_text("0 / 1")
    stage.get_by_role("button", name="Back", exact=True).click()
    expect(page.get_by_label("Dictation word pool")).to_be_visible()
    # Above the compact query the source filter and its provider rows are inline.
    page.set_viewport_size({"width": 1440, "height": 900})
    page.evaluate("window.location.hash = '/listening'")
    page.locator("[data-library-source]").select_option("idictation")
    section = page.locator("[data-idictation-article]")
    section.get_by_role("button", name="Load IELTS intensive listening books").click()
    expect(section.get_by_text("原版书目", exact=True)).to_have_count(1)
    switch_language(page, "zh-CN")
    expect(section.get_by_role("button", name="加载雅思精听书目")).to_be_visible()


def run_cases(url):
    with sync_playwright() as playwright, playwright.chromium.launch() as browser:
        for check in (check_writing, check_notebook, check_vocab_and_idictation, check_expressions, check_overview):
            options = {"timezone_id": "Asia/Shanghai"} if check is check_overview else {}
            page = browser.new_page(reduced_motion="reduce", **options)
            page.set_default_timeout(8000)
            errors = []
            page.on("pageerror", lambda error: errors.append(str(error)))
            try:
                check(page, url)
                assert not errors, errors
            except Exception:
                print(check.__name__, page.url, errors, page.locator("body").inner_text()[:2200])
                raise
            finally:
                page.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--overlay", type=Path)
    parser.add_argument("domains", nargs="*")
    args = parser.parse_args()
    port = free_tcp_port()
    url = f"http://127.0.0.1:{port}"
    with tempfile.TemporaryFile() as log:
        if args.overlay:
            server = subprocess.Popen(
                ["node", str(args.overlay), str(port), *args.domains],
                stdout=log, stderr=subprocess.STDOUT,
            )
        else:
            server = start_dev_server(port)
        try:
            wait_for_server(server, url)
            run_cases(url)
        except Exception:
            log.seek(0)
            print(log.read().decode("utf-8", errors="replace"))
            raise
        finally:
            stop_process(server)
    print("Writing, Notebook, Vocabulary, iDictation, Expressions and Overview switch language without losing current data.")


if __name__ == "__main__":
    main()
