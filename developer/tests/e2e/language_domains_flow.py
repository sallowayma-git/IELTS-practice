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


VOCABULARY_MOCK = r"""
(() => {
  const ok = data => ({ ok: true, data });
  const values = new Map([
    ['vocabulary-active-list', 'all'],
    ['vocabulary-study-plan', { defaultMode: 'dictation' }],
    ['vocabulary-dictation-session', {
      version: 1, sessionId: 'old-local-round', title: '已听写错词',
      remaining: ['word-one'], missed: [], counts: { correct: 0, wrong: 0, skipped: 0 }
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
})();
"""


def switch_language(page, locale):
    page.evaluate("locale => import('/src/i18n/index.js').then(module => module.applyUiLocale(locale))", locale)
    expect(page.locator("html")).to_have_attribute("lang", locale)


def check_writing(page, url):
    page.add_init_script(WRITING_MOCK)
    page.goto(f"{url}/#/writing/simulation")
    expect(page.get_by_role("heading", name="写作全套模拟")).to_be_visible()
    page.get_by_role("button", name="选择 Task 1 题目").click()
    dialog = page.get_by_role("dialog", name="选择题目")
    expect(dialog.locator(".picker-card").filter(has_text="A chart compares rail journeys")).to_be_visible()
    switch_language(page, "en-US")
    dialog = page.get_by_role("dialog", name="Choose a question")
    expect(dialog.get_by_role("searchbox", name="Search questions", exact=True)).to_be_visible()
    expect(dialog.get_by_role("combobox", name="Question category")).to_be_visible()
    dialog.locator(".picker-card").filter(has_text="A chart compares rail journeys").click()
    expect(page.get_by_text("A chart compares rail journeys", exact=True)).to_be_visible()
    page.get_by_role("button", name="Choose Task 2 question").click()
    dialog = page.get_by_role("dialog", name="Choose a question")
    dialog.locator(".picker-card").filter(has_text="Should schools teach practical skills?").click()
    page.get_by_role("button", name="Start simulation").click()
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
    expect(page.get_by_text("已听写错词 · 0 / 1")).to_be_visible()
    switch_language(page, "en-US")
    expect(page.get_by_role("heading", level=1, name="Vocabulary")).to_be_visible()
    expect(page.get_by_role("heading", name="Local dictation")).to_be_visible()
    expect(page.get_by_text("Words missed in dictation · 0 / 1", exact=True)).to_be_visible()
    page.get_by_role("button", name="Change word pool").click()
    expect(page.get_by_label("Dictation word pool")).to_be_visible()
    page.evaluate("window.location.hash = '/listening'")
    page.locator(".library-filters select").select_option("idictation")
    section = page.locator("[data-idictation-article]")
    section.get_by_role("button", name="Load IELTS intensive listening books").click()
    expect(section.get_by_text("原版书目", exact=True)).to_have_count(1)
    switch_language(page, "zh-CN")
    expect(section.get_by_role("button", name="加载雅思精听书目")).to_be_visible()


def run_cases(url):
    with sync_playwright() as playwright, playwright.chromium.launch() as browser:
        for check in (check_writing, check_notebook, check_vocab_and_idictation, check_expressions):
            page = browser.new_page(reduced_motion="reduce")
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
    print("Writing, Notebook, Vocabulary, iDictation and Expressions switch language without losing current data.")


if __name__ == "__main__":
    main()
