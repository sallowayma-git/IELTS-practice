#!/usr/bin/env python3
"""Check and capture nine Writing V5 result states on the real Vite dev mock."""

import argparse
from contextlib import contextmanager, nullcontext
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import tempfile
import time
import urllib.request

from playwright.sync_api import expect, sync_playwright


ROOT = Path(__file__).resolve().parents[3]
REPORTS = ROOT / "developer/tests/e2e/reports"
VUE = ROOT / "apps/writing-vue"
VIEWPORTS = ((1440, 960), (1024, 850), (390, 844))
SCENARIOS = (
    ("task2", "writing-review-task2", False, False),
    ("task1-facts", "writing-review-task1-facts", True, True),
    ("task1-no-facts", "writing-review-task1-no-facts", True, False),
)
TABS = (
    ("annotations", "批改", ".feedback-card"),
    ("synonyms", "近义词", ".synonym-card"),
    ("upgrades", "高分词", ".upgrade-card"),
    ("topics", "话题词伙", ".topic-card"),
)
SCORE = "[data-writing-score], .result-score-panel, .right-panel"
FACTS_PANEL = "[data-writing-chart-facts], .chart-facts, details:has(> summary:text('图表数据'))"
FIGURE = "[data-writing-chart] img, .topic-block img, .writing-chart-image"
NO_FACTS = re.compile(r"本题没有图表数据[，。,\s]*数据准确性未核对")

TRACE_MOCK = """
(() => {
  const traced = new Set([
    'get_history_detail', 'writing_get_evaluation', 'writing_start_evaluation',
    'writing_generate_lexical', 'vocab_upsert', 'vocab_list'
  ]);
  const damage = new URLSearchParams(location.search).get('invalidWritingMark') === '1';
  let installed;
  window.__writingVisualTrace = [];
  Object.defineProperty(window, '__TAURI_INTERNALS__', {
    configurable: true,
    get: () => installed,
    set(internals) {
      installed = internals;
      const invoke = internals.invoke.bind(internals);
      internals.invoke = async (command, args) => {
        const response = await invoke(command, args);
        if (traced.has(command)) {
          window.__writingVisualTrace.push({ command, args, response: structuredClone(response) });
        }
        const scoreCase = window.__writingVisualScore;
        if ((!damage && !scoreCase) || !response?.ok || command !== 'get_history_detail') return response;
        const copy = structuredClone(response);
        const evaluation = copy.data?.evaluation;
        if (!evaluation) return response;
        if (scoreCase) Object.assign(evaluation, scoreCase);
        if (damage) evaluation.feedback.annotations.push({
          id: 999, quote: 'invalid visual fixture mark', start: 100000, end: 100020,
          kind: 'word_choice', polarity: 'issue', severity: 'error',
          note: 'Deliberately outside the essay', fix: 'unused'
        });
        return copy;
      };
    }
  });
})();
"""


@contextmanager
def mock_vite():
    node = shutil.which("node")
    vite = VUE / "node_modules/vite/bin/vite.js"
    if not node or not vite.is_file():
        raise RuntimeError("Install the Writing Vue dependencies before running this visual check.")
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]

    url = f"http://127.0.0.1:{port}"
    env = {**os.environ, "VITE_TAURI_MOCK": "1", "VITE_DEV_BACKEND": "0"}
    with tempfile.TemporaryFile(mode="w+b") as startup:
        process = subprocess.Popen(
            [node, str(vite), "--host", "127.0.0.1", "--port", str(port), "--strictPort"],
            cwd=VUE,
            env=env,
            stdout=startup,
            stderr=subprocess.STDOUT,
        )
        try:
            deadline = time.monotonic() + 20
            while process.poll() is None and time.monotonic() < deadline:
                try:
                    with urllib.request.urlopen(url, timeout=1) as response:
                        if response.status == 200:
                            break
                except OSError:
                    time.sleep(0.2)
            else:
                startup.seek(0)
                error = startup.read().decode("utf-8", errors="replace")
                raise RuntimeError(f"Vite mock did not start\n{error}")
            yield url
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=5)


def route(page, url, attempt, invalid_mark=False, schema=5):
    query = "?invalidWritingMark=1" if invalid_mark else ""
    page.goto(f"{url.rstrip('/')}/{query}#/result/{attempt}", wait_until="domcontentloaded")
    expect(page.get_by_role("heading", name="评测结果")).to_be_visible()
    expect(page.locator(".annotated-essay")).to_be_visible()
    page.wait_for_function(
        """schema => window.__writingVisualTrace.some(item =>
            item.command === 'get_history_detail' && item.response.data?.evaluation?.schemaVersion === schema)""",
        arg=schema,
    )
    detail = page.evaluate(
        """schema => window.__writingVisualTrace.find(item =>
            item.command === 'get_history_detail' && item.response.data?.evaluation?.schemaVersion === schema).response.data""",
        schema,
    )
    assert detail["attempt"]["id"] == attempt
    return detail


def check_layout(page, viewport_width):
    essay = page.locator(".annotated-essay")
    feedback = page.get_by_role("tablist", name="写作反馈")
    score = page.locator(SCORE).first
    expect(score).to_be_visible()
    essay_box, tab_box, score_box = [item.bounding_box() for item in (essay, feedback, score)]
    if viewport_width >= 1280:
        assert essay_box["x"] < tab_box["x"] < score_box["x"], (essay_box, tab_box, score_box)
    elif viewport_width >= 768:
        assert score_box["y"] < min(essay_box["y"], tab_box["y"]), (essay_box, tab_box, score_box)
        assert essay_box["x"] < tab_box["x"], (essay_box, tab_box)
    else:
        assert score_box["y"] < essay_box["y"] < tab_box["y"], (score_box, essay_box, tab_box)
    assert page.evaluate(
        "() => document.documentElement.scrollWidth <= window.innerWidth + 1"
    ), "whole-document horizontal overflow"
    expect(page.get_by_role("button", name="逐句批注", exact=True)).to_have_count(0)
    return score


def check_score_breakdown(panel, detail):
    evaluation = detail["evaluation"]
    feedback = evaluation["feedback"]
    rationale = (evaluation.get("diagnosis") or {}).get("rationale", {})
    rows = panel.locator(".criteria-grid details")
    specs = (
        ("task", "taskResponse", "task_achievement"),
        ("coherence", "coherence", "coherence_cohesion"),
        ("lexical", "lexical", "lexical_resource"),
        ("grammar", "grammar", "grammatical_range"),
    )
    expect(rows).to_have_count(len(specs))
    for index, (criterion, score_key, rationale_key) in enumerate(specs):
        row = rows.nth(index)
        assert float(row.locator("summary strong").inner_text()) == evaluation["score"][score_key]
        summary = row.locator("summary")
        summary.click()
        expect(row.get_by_role("heading", name="怎么提升", exact=True)).to_be_visible()
        expect(row.locator(".criterion-body li")).to_have_text(feedback["criteria"][criterion])
        rationale_text = rationale.get(rationale_key)
        if rationale_text:
            expect(row.get_by_role("heading", name="评分依据", exact=True)).to_be_visible()
            expect(row.get_by_text(rationale_text, exact=True)).to_be_visible()
        else:
            expect(row.get_by_role("heading", name="评分依据", exact=True)).to_have_count(0)
        summary.click()

    summaries = panel.locator(".summary-grid section")
    expect(summaries).to_have_count(4)
    for index, (label, field) in enumerate((
        ("优点", "strengths"), ("改进重点", "priority"),
        ("提分计划", "plan"), ("10 分钟练习", "practice"),
    )):
        summary = summaries.nth(index)
        expect(summary.get_by_role("heading", name=label, exact=True)).to_be_visible()
        if field == "plan":
            expect(summary.locator("li")).to_have_text(feedback[field])
        else:
            expect(summary.locator("p")).to_have_text(feedback[field])


def check_source(page, score, task1, facts, detail):
    criterion = "任务完成" if task1 else "任务回应"
    code = "TA" if task1 else "TR"
    expect(score.get_by_text(re.compile(criterion)).first).to_be_visible()
    expect(score.get_by_text(code, exact=True)).to_be_visible()
    panel = page.locator(FACTS_PANEL).first
    image = page.locator(FIGURE).first
    warning = score.get_by_text(NO_FACTS)
    if task1:
        expect(image).to_be_visible()
        image.evaluate("(img) => img.decode()")
        assert image.evaluate("(img) => img.naturalWidth > 0")
    else:
        expect(image).to_have_count(0)
    if facts:
        expect(warning).to_have_count(0)
        expect(panel).to_be_visible()
        # Leave the authored default intact after proving the source panel expands.
        if panel.evaluate("(el) => el.tagName === 'DETAILS'"):
            summary = panel.locator("summary").first
            was_closed = panel.get_attribute("open") is None
            if was_closed:
                summary.click()
            expect(panel.get_by_text(re.compile(r"Car.+52.+44"))).to_be_visible()
            if was_closed:
                summary.click()
        else:
            expander = panel.get_by_role("button", name=re.compile("图表数据"))
            if expander.count():
                was_closed = expander.get_attribute("aria-expanded") == "false"
                if was_closed:
                    expander.click()
                expect(panel).to_contain_text(re.compile(r"Car.+52.+44"))
                if was_closed:
                    expander.click()
            else:
                expect(panel).to_contain_text(re.compile(r"Car.+52.+44"))
    else:
        expect(panel).to_have_count(0)
        if task1:
            expect(warning).to_be_visible()
        else:
            expect(warning).to_have_count(0)
    accuracy = [row for row in detail["evaluation"]["feedback"]["annotations"] if row["kind"] == "data_accuracy"]
    if facts:
        assert any(row["polarity"] == "good" for row in accuracy)
        assert sum(row["polarity"] == "issue" for row in accuracy) == 3
    else:
        assert not accuracy


def check_mark_text(page, key, detail):
    mark_selector = ".annotated-essay button.essay-mark"
    page.wait_for_selector(mark_selector)
    result = page.evaluate(
        """({ key, detail, markSelector }) => {
          const text = detail.attempt.contentText;
          const evaluation = detail.evaluation;
          const lexical = evaluation.lexical;
          const rows = key === 'topics'
            ? lexical.topics.flatMap(group => group.chunks.filter(chunk => chunk.used)
                .map(chunk => ({ start: chunk.used[0], end: chunk.used[1] })))
            : key === 'annotations' ? evaluation.feedback.annotations : lexical[key];
          const expected = [];
          let end = 0;
          for (const row of [...rows].sort((a, b) => a.start - b.start)) {
            if (row.start < end) continue;
            if (!Number.isInteger(row.start) || row.start >= row.end || row.end > text.length) {
              throw new Error('Invalid fixture range: ' + JSON.stringify(row));
            }
            const quote = text.slice(row.start, row.end);
            const source = row.quote ?? row.term ?? row.source;
            if (source != null && source !== quote) throw new Error('Fixture source mismatch');
            expected.push(quote);
            end = row.end;
          }
          const marks = [...document.querySelectorAll(markSelector)];
          return {
            expected, actual: marks.map(item => item.textContent),
            sourceComplete: document.querySelector('.annotated-essay').textContent === text,
            targetIds: marks.map(item => item.getAttribute('aria-controls')),
            targetsExist: marks.every(item => document.getElementById(item.getAttribute('aria-controls'))),
            tones: marks.map(item => item.getAttribute('data-tone'))
          };
        }""",
        {"key": key, "detail": detail, "markSelector": mark_selector},
    )
    assert result["expected"] == result["actual"], (key, result)
    assert result["sourceComplete"] and result["targetsExist"], (key, result)
    assert all(result["targetIds"]), (key, result)
    if key == "annotations":
        assert "good" in result["tones"]
    else:
        assert set(result["tones"]) == {{"synonyms": "synonym", "upgrades": "upgrade", "topics": "topic"}[key]}


def check_tabs(page, detail):
    tablist = page.get_by_role("tablist", name="写作反馈")
    expect(tablist.get_by_role("tab")).to_have_count(4)
    row_count = detail["evaluation"]["feedback"]
    lexical = detail["evaluation"]["lexical"]
    tabs = [
        (key, tablist.get_by_role("tab", name=re.compile(label + r"\s+\d+")), card)
        for key, label, card in TABS
    ]
    tabs[0][1].focus()
    for index, (key, tab, card_selector) in enumerate(tabs):
        if index:
            page.keyboard.press("ArrowRight")
        count = len(row_count[key] if key == "annotations" else lexical[key])
        expect(tab.locator(".t-num")).to_have_text(str(count))
        expect(tab).to_be_focused()
        expect(tab).to_have_attribute("aria-selected", "true")
        expect(tab).to_have_attribute("tabindex", "0")
        expect(tablist.get_by_role("tab", selected=True)).to_have_count(1)
        panel = page.get_by_role("tabpanel")
        expect(panel).to_have_count(1)
        expect(panel).to_have_attribute("id", tab.get_attribute("aria-controls"))
        expect(panel).to_have_attribute("aria-labelledby", tab.get_attribute("id"))
        expect(panel.locator(card_selector)).to_have_count(count)
        check_mark_text(page, key, detail)
        if key == "topics":
            expect(panel.get_by_text("原文已用", exact=True).first).to_be_visible()
    page.keyboard.press("ArrowRight")
    expect(tabs[0][1]).to_be_focused()
    page.keyboard.press("ArrowLeft")
    expect(tabs[-1][1]).to_be_focused()
    page.keyboard.press("Home")
    expect(tabs[0][1]).to_be_focused()
    page.keyboard.press("End")
    expect(tabs[-1][1]).to_be_focused()
    page.keyboard.press("Home")
    page.keyboard.press("Tab")
    expect(page.get_by_role("tabpanel")).to_be_focused()


def check_annotation_link(page):
    mark = page.locator(".annotated-essay button.essay-mark").first
    controlled = mark.get_attribute("aria-controls")
    card = page.locator(f"[id={json.dumps(controlled)}]")
    mark.focus()
    page.keyboard.press("Enter")
    expect(card).to_be_focused()
    expect(card).to_have_class(re.compile(r"\bis-active\b"))
    expect(mark).to_have_class(re.compile(r"\bis-active\b"))
    link = card.get_by_role("button", name=mark.inner_text(), exact=True)
    expect(link).to_be_visible()
    link.click()
    expect(mark).to_be_focused()
    expect(card).to_have_class(re.compile(r"\bis-active\b"))
    mark.click()
    expect(card).to_be_focused()


def vocabulary_commands(page):
    return page.evaluate(
        "() => window.__writingVisualTrace.filter(item => item.command === 'vocab_upsert')"
    )


def check_vocabulary(page, attempt, detail):
    lexical = detail["evaluation"]["lexical"]
    for key, label, selector in TABS[1:]:
        tab = page.get_by_role("tab", name=re.compile(label))
        tab.click()
        card = page.get_by_role("tabpanel").locator(selector).first
        before = len(vocabulary_commands(page))
        record = lexical[key][0]
        if key == "topics":
            tag = f"topic:{record['key']}"
            terms = {chunk["text"]: chunk["example"] for chunk in record["chunks"]}
            button_label = "整组加入生词本"
        elif key == "upgrades":
            tag = "upgrade"
            terms = {record["target"]: record["example"]}
            button_label = "加入生词本"
        else:
            tag = "synonym"
            terms = None
            button_label = "加入生词本"
        card.get_by_role("button", name=button_label, exact=True).click()
        saved = card.get_by_role("button", name="已加入", exact=True)
        expect(saved).to_be_disabled()
        calls = vocabulary_commands(page)[before:]
        assert calls and all(item["response"]["ok"] for item in calls), (key, calls)
        if terms is not None:
            assert {item["args"]["cmd"]["term"] for item in calls} == set(terms), (key, calls)
        for call in calls:
            cmd = call["args"]["cmd"]
            assert {"writing", tag} <= set(cmd["tags"]), (key, cmd)
            assert cmd["sourceAttemptId"] == attempt, (key, cmd)
            if terms is not None:
                assert cmd["example"] == terms[cmd["term"]], (key, cmd)
        page.get_by_role("tab", name=re.compile("批改")).click()
        tab.click()
        expect(page.get_by_role("tabpanel").locator(selector).first.get_by_role(
            "button", name="已加入", exact=True,
        )).to_be_disabled()
        assert len(vocabulary_commands(page)) == before + len(calls), "view switch repeated a save"


def check_invalid_mark(browser, url):
    page = browser.new_page(viewport={"width": 1440, "height": 900}, reduced_motion="reduce")
    try:
        page.add_init_script(TRACE_MOCK)
        detail = route(page, url, "writing-review-task2", invalid_mark=True)
        check_mark_text(page, "annotations", detail)
        expect(page.locator(".annotated-essay button.essay-mark").filter(
            has_text="invalid visual fixture mark",
        )).to_have_count(0)
    finally:
        page.close()


def reset_screenshot_scroll(page):
    page.evaluate(
        """async () => {
            await document.fonts.ready;
            const active = document.activeElement;
            if (active instanceof HTMLElement) active.blur();
            const roots = document.querySelectorAll('.app-shell, .app-main, .result-page, .result-grid');
            for (const element of roots) element.scrollTo({ top: 0, left: 0, behavior: 'instant' });
            window.scrollTo({ top: 0, left: 0, behavior: 'instant' });
            await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        }"""
    )
    nav = page.get_by_role("navigation", name="主导航")
    expect(nav).to_be_visible()
    assert abs(nav.bounding_box()["y"]) <= 2, "main navigation was captured below the viewport origin"
    assert page.evaluate("() => window.scrollY === 0 && document.querySelector('.app-main').scrollTop === 0")


def check_nested_mark(browser, url):
    page = browser.new_page(viewport={"width": 1440, "height": 960}, reduced_motion="reduce")
    try:
        page.add_init_script(TRACE_MOCK)
        detail = route(page, url, "writing-review-overlap")
        essay = page.locator(".annotated-essay")
        quote = detail["evaluation"]["feedback"]["annotations"][-1]["quote"]
        card = page.locator(".feedback-card").last
        link = card.get_by_role("button", name=quote, exact=True)
        assert essay.text_content() == detail["attempt"]["contentText"]
        link.focus()
        page.keyboard.press("Enter")
        mark = essay.get_by_role("button", name=quote, exact=True)
        expect(mark).to_be_focused()
        expect(mark).to_have_attribute("aria-controls", card.get_attribute("id"))
        page.keyboard.press("Enter")
        expect(card).to_be_focused()
        assert essay.text_content() == detail["attempt"]["contentText"]
        print("PASS nested annotation remains keyboard reachable")
    finally:
        page.close()


def check_saved_vocabulary_after_reopen(page, attempt):
    saved_calls = len(vocabulary_commands(page))
    page.evaluate("() => { location.hash = '/result/writing-review-task1-no-facts'; }")
    expect(page.locator(SCORE).first.get_by_text("TA", exact=True)).to_be_visible()
    page.evaluate("attempt => { location.hash = '/result/' + attempt; }", attempt)
    expect(page.locator(SCORE).first.get_by_text("TR", exact=True)).to_be_visible()
    for _, label, selector in TABS[1:]:
        page.get_by_role("tab", name=re.compile(label)).click()
        expect(page.get_by_role("tabpanel").locator(selector).first.get_by_role(
            "button", name="已加入", exact=True,
        )).to_be_disabled()
    assert len(vocabulary_commands(page)) == saved_calls, "reopening the result rewrote saved vocabulary"
    print("PASS saved vocabulary persists after reopening")



def check_vocabulary_library(page, attempt):
    saved = {
        call["args"]["cmd"]["term"]: call["args"]["cmd"]["tags"]
        for call in vocabulary_commands(page)
    }
    assert saved
    trace_count = page.evaluate("() => window.__writingVisualTrace.length")
    page.evaluate("() => { location.hash = '/vocabulary'; }")
    expect(page.get_by_role("heading", name="生词本", exact=True)).to_be_visible()
    page.wait_for_function(
        """({ offset, terms }) => window.__writingVisualTrace.slice(offset).some(({ command, response }) =>
            command === 'vocab_list' && response.ok && terms.every(term => response.data.some(item => item.term === term)))""",
        arg={"offset": trace_count, "terms": list(saved)},
    )
    rows = page.evaluate(
        """offset => window.__writingVisualTrace.slice(offset)
            .filter(({ command, response }) => command === 'vocab_list' && response.ok)
            .flatMap(({ response }) => response.data)""",
        trace_count,
    )
    for term, tags in saved.items():
        record = next(item for item in rows if item["term"] == term)
        assert set(tags) <= set(record["tags"]) and "writing" in record["tags"], record
        assert record["sourceAttemptId"] == attempt, record

    page.get_by_role("button", name="设置", exact=True).click()
    page.get_by_role("button", name="查看词表", exact=True).click()
    page.get_by_role("combobox", name="选择词书").select_option("all")
    search = page.get_by_role("searchbox", name="搜索单词或释义")
    for term in saved:
        search.fill(term)
        word = page.locator("[data-vocab-row]").get_by_text(term, exact=True)
        expect(word).to_be_visible()
    page.evaluate("attempt => { location.hash = '/result/' + attempt; }", attempt)
    expect(page.locator(SCORE).first.get_by_text("TR", exact=True)).to_be_visible()
    print(f"PASS vocabulary library displays {len(saved)} saved Writing entries")

def run_matrix(browser, url, reports, report):
    for scenario, attempt, task1, facts in SCENARIOS:
        for width, height in VIEWPORTS:
            page = browser.new_page(viewport={"width": width, "height": height}, reduced_motion="reduce")
            errors = []
            page.on("pageerror", lambda error: errors.append(str(error)))
            try:
                page.add_init_script(TRACE_MOCK)
                detail = route(page, url, attempt)
                score = check_layout(page, width)
                check_source(page, score, task1, facts, detail)
                check_score_breakdown(score, detail)
                check_tabs(page, detail)
                if width == 1440 and not task1:
                    check_vocabulary(page, attempt, detail)
                    check_saved_vocabulary_after_reopen(page, attempt)
                    check_vocabulary_library(page, attempt)
                    page.get_by_role("tab", name=re.compile("批改")).click()
                check_annotation_link(page)
                reset_screenshot_scroll(page)
                path = reports / f"writing-result-v5-{scenario}-{width}.png"
                page.screenshot(path=str(path), full_page=True, animations="disabled")
                report["cases"].append({"scenario": scenario, "width": width, "height": height, "screenshot": path.name})
                assert not errors, errors
                print(f"PASS {scenario} {width}px {path}")
            except Exception as exc:
                raise AssertionError(f"{scenario} at {width}px: {exc}") from exc
            finally:
                page.close()
    check_invalid_mark(browser, url)
    check_nested_mark(browser, url)
    print("PASS out-of-bounds highlight suppressed")
    report["lexicalStates"] = check_lexical_fallbacks(browser, url)
    report["scoringEvidence"] = check_scoring_evidence(browser, url)


def check_lexical_fallbacks(browser, url):
    states = []
    for state, expected_button, schema in (
        ("lexical-failed", "重新生成", 5),
        ("legacy", "生成词汇分析", 4),
        ("bank-only", None, 5),
    ):
        page = browser.new_page(viewport={"width": 1440, "height": 960})
        try:
            page.add_init_script(TRACE_MOCK)
            attempt = f"writing-review-{state}"
            detail = route(page, url, attempt, schema=schema)
            score = page.locator(SCORE).first
            expect(score.locator(".t-display")).to_have_text(str(detail["evaluation"]["score"]["overall"]))
            if state == "lexical-failed":
                expect(page.locator(".feedback-card").first).to_be_visible()
            page.get_by_role("tab", name=re.compile("近义词")).click()
            if state == "bank-only":
                expect(score.get_by_text("离线估分，仅供参考。")).to_be_visible()
                expect(page.locator(".synonym-card").first).to_be_visible()
                page.get_by_role("tab", name=re.compile("高分词")).click()
                expect(page.get_by_text("需要连接 AI 才能生成高分词。")).to_be_visible()
                page.get_by_role("tab", name=re.compile("话题词伙")).click()
                expect(page.locator(".topic-card").first).to_be_visible()
                assert not any(item["kind"] == "data_accuracy" for item in detail["evaluation"]["feedback"]["annotations"])
            else:
                if state == "lexical-failed":
                    expect(page.get_by_text("词汇分析没有生成")).to_be_visible()
                else:
                    expect(page.get_by_text("词汇分析没有生成")).to_have_count(0)
                generated = "() => window.__writingVisualTrace.filter(item => item.command === 'writing_generate_lexical')"
                assert not page.evaluate(generated), "lexical analysis ran without a click"
                page.get_by_role("button", name=expected_button, exact=True).click()
                expect(page.locator(".synonym-card").first).to_be_visible()
                calls = page.evaluate(generated)
                assert len(calls) == 1 and calls[0]["args"]["attemptId"] == attempt, calls
                assert not page.evaluate("() => window.__writingVisualTrace.some(item => item.command === 'writing_start_evaluation')"), "lexical action restarted scoring"
                expect(score.locator(".t-display")).to_have_text(str(detail["evaluation"]["score"]["overall"]))
                page.get_by_role("tab", name=re.compile("批改")).click()
                expect(page.locator(".feedback-card").first).to_be_visible()
            states.append(state)
            print(f"PASS lexical state {state}")
        finally:
            page.close()
    return states


def check_scoring_evidence(browser, url):
    def bands(value):
        return {key: value for key in ("overall", "taskResponse", "coherence", "lexical", "grammar")}

    def score_page(attempt, overrides):
        page = browser.new_page(viewport={"width": 1024, "height": 850})
        try:
            page.add_init_script(f"window.__writingVisualScore = {json.dumps(overrides)};\n" + TRACE_MOCK)
            detail = route(page, url, attempt)
            detail['evaluation'].update(overrides)
            return page, detail
        except Exception:
            page.close()
            raise

    verdicts = []
    confidence_cases = (
        ("no-confidence", None, None, ()),
        ("single-survivor", (1, False, 6, 6), "只有 1 次评分成功", ("分歧", "中位数")),
        ("agreed", (2, True, 6, 6.5), "2 次独立评分基本一致", ("采样不足", "分歧")),
        ("disagreed", (3, False, 5, 7), "独立评分出现分歧", ("采样不足",)),
    )
    for name, confidence, expected, excluded in confidence_cases:
        diagnosis = {}
        if confidence:
            samples, agreed, low, high = confidence
            diagnosis["confidence"] = {"samples": samples, "agreed": agreed, "low": bands(low), "high": bands(high)}
        page, _ = score_page("writing-review-task2", {"score": bands(6), "diagnosis": diagnosis})
        try:
            note = page.locator("[data-confidence-agreed]")
            if expected is None:
                expect(note).to_have_count(0)
            else:
                expect(note).to_contain_text(expected)
                assert all(word not in note.inner_text() for word in excluded), note.inner_text()
            verdicts.append(name)
        finally:
            page.close()

    ceiling = "没有 overview，任务项封顶 5 分（6 分档要求有相关的 overview 尝试）"
    for name, task_band, ceilings, task_rationale in (
        ("outlier-ceiling-rejected", 4, [], "Task band 4"),
        ("supported-ceiling-retained", 5, [ceiling], f"本项原始评分为 7.0 分，{ceiling}，最终评分为 5.0 分。"),
    ):
        score = {**bands(7), "overall": 6.5, "taskResponse": task_band}
        diagnosis = {"rationale": {
            "task_achievement": task_rationale,
            "coherence_cohesion": "Coherence band 7",
            "lexical_resource": "Lexical band 7",
            "grammatical_range": "Grammar band 7",
        }, "ceilings": ceilings}
        page, detail = score_page("writing-review-task1-facts", {"score": score, "diagnosis": diagnosis})
        try:
            panel = page.locator(SCORE).first
            assert [float(value) for value in panel.locator(".criteria-grid summary strong").all_text_contents()] == [task_band, 7, 7, 7]
            assert panel.locator(".ceiling-note li").all_text_contents() == ceilings
            check_score_breakdown(panel, detail)
            verdicts.append(name)
        finally:
            page.close()
    print(f"PASS {len(verdicts)} scoring confidence and ceiling cases")
    return verdicts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-url", help="Reuse an already running Vite server with dev mock enabled.")
    parser.add_argument("--reports-dir", type=Path, default=REPORTS)
    args = parser.parse_args()
    args.reports_dir.mkdir(parents=True, exist_ok=True)
    report_path = args.reports_dir / "writing-result-visual-report.json"
    report_path.unlink(missing_ok=True)
    report = {"status": "failed", "baseUrl": args.base_url, "cases": [],
              "lexicalStates": [], "scoringEvidence": []}
    try:
        with (nullcontext(args.base_url) if args.base_url else mock_vite()) as url:
            report["baseUrl"] = url
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(headless=True)
                try:
                    run_matrix(browser, url, args.reports_dir, report)
                finally:
                    browser.close()
        report["status"] = "passed"
    except BaseException as error:
        report["error"] = str(error)
        raise
    finally:
        report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
