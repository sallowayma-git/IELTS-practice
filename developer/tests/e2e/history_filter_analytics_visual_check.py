"""History filters, chart data, and configurable widgets across viewports."""
import json
import os
from pathlib import Path

from playwright.sync_api import sync_playwright

from history_mock_support import (
    WRITING_STATISTICS,
    history_calls,
    install_history_mock,
    reading_item,
    writing_item,
)


BASE_URL = os.environ.get("HISTORY_VISUAL_BASE_URL", "http://127.0.0.1:4175")
REPORT_DIR = Path(__file__).parent / "reports"
CASES = (
    ("desktop", 1440, 900),
    ("tablet", 1024, 768),
    ("mobile", 390, 844),
    ("small", 360, 800),
)

# 3 writing first, then 22 reading: more than one page (20) of records, so a
# chart fed by the current page alone could not know about the last two.
WRITING = [
    writing_item(0, "Universities should focus on practical skills", 7.5, "task2"),
    writing_item(1, "The chart shows household spending", 6.5, "task1"),
    writing_item(2, "A short diagnostic writing attempt", 3.0, "task2"),
]
READING = [
    reading_item(index, f"Cambridge Reading {index:02d}", 0.5 + (index % 5) / 10, assetId=f"asset-{index}")
    for index in range(22)
]
for index, item in enumerate(READING):
    item["id"] = f"reading-{index:02d}"
    item["submittedAt"] = f"2026-07-{index + 1:02d}T09:30:00.000Z"

MODES = {
    "mixed": {
        "url": "/#/history",
        "items": WRITING + READING,
        "count": len(WRITING) + len(READING),
        "series": ["reading", "writing"],
    },
    "writing": {
        "url": "/#/history?activity=writing",
        "items": WRITING + READING,
        "count": len(WRITING),
        "series": ["reading", "writing"],
    },
    "reading": {
        "url": "/#/history?activity=reading",
        "items": WRITING + READING,
        "count": len(READING),
        "series": ["reading", "writing"],
    },
    "single": {"url": "/#/history", "items": [WRITING[0]], "count": 1, "series": ["writing"]},
}


def read_geometry(page):
    return page.evaluate(
        """
        () => {
          const rect = (node) => node ? node.getBoundingClientRect() : null;
          const top = (selector) => rect(document.querySelector(selector))?.top ?? null;
          const controls = [...document.querySelectorAll(
            '#history-search, .history-toolbar__link, #history-start-date, #history-end-date, #history-min-score, #history-max-score'
          )];
          const series = [...document.querySelectorAll('[data-trend-scale]')].filter(node => node.querySelector('svg')).map((node) => ({
            key: node.dataset.trendScale,
            title: node.querySelector('h4')?.textContent.trim() || '',
            caption: node.querySelector('header small')?.textContent.trim() || '',
            left: rect(node).left,
            top: rect(node).top,
            right: rect(node).right,
            axisLabels: [...node.querySelectorAll('.y-axis-label')].map((label) => label.textContent.trim()),
            pointTitles: [...node.querySelectorAll('.data-point title')].map((title) => title.textContent.trim()),
            areaPath: node.querySelector('.chart-area')?.getAttribute('d') || ''
          }));
          const table = document.querySelector('[data-widget="writing-criteria"] table');
          const toolbar = document.querySelector('.history-toolbar');
          const summaryGroup = document.querySelector('[data-history-summary]');
          return {
            viewport: [innerWidth, innerHeight],
            documentWidth: document.documentElement.scrollWidth,
            bodyWidth: document.body.scrollWidth,
            listTop: top('.history-list'),
            trendsTop: top('.history-trends'),
            filterPanelOpen: Boolean(document.querySelector('#history-filter-panel')),
            toolbarHeight: toolbar ? rect(toolbar).height : 0,
            controls: controls.map((node) => ({ id: node.id || node.textContent.trim(), height: rect(node).height, right: rect(node).right })),
            series,
            hasRadar: Boolean(document.querySelector('.history-radar svg')),
            criteria: table ? {
              head: [...table.querySelectorAll('thead th')].map((node) => node.textContent.trim()),
              rows: [...table.querySelectorAll('tbody tr')].map((row) => [...row.children].map((cell) => cell.textContent.trim())),
              scoped: table.querySelector('thead th')?.getAttribute('scope') || ''
            } : null,
            summary: summaryGroup?.getAttribute('aria-label') || '',
            summaryChips: summaryGroup
              ? [...summaryGroup.querySelectorAll('[data-history-stat]')].map((node) => node.textContent.trim().replace(/\\s+/g, ' '))
              : [],
            tabs: [...document.querySelectorAll('[data-history-tab]')].map((node) => node.textContent.trim()),
            rows: document.querySelectorAll('.history-row').length
          };
        }
        """
    )


def assert_page_shape(name, mode, data):
    width = data["viewport"][0]
    label = f"{name}/{mode}"
    if data["documentWidth"] > width + 1 or data["bodyWidth"] > width + 1:
        raise AssertionError(f"{label}: History page overflows viewport: {json.dumps(data, ensure_ascii=False)}")
    if any(item["right"] > width + 1 for item in data["controls"]):
        raise AssertionError(f"{label}: a control escapes the viewport")
    # Phone widths: 44px touch target (input.css, button.css). Desktop/tablet keep the 36px sizes.
    if width <= 640 and any(item["height"] < 44 for item in data["controls"]):
        raise AssertionError(f"{label}: narrow controls are below 44px: {data['controls']}")


def assert_trends(name, mode, data):
    label = f"{name}/{mode}"
    expected = MODES[mode]["series"]
    keys = [item["key"] for item in data["series"]]
    if keys != expected:
        raise AssertionError(f"{label}: trend series {keys}, expected {expected}")
    if data["trendsTop"] >= data["listTop"]:
        raise AssertionError(f"{label}: trends must sit above the record list")
    width = data["viewport"][0]
    by_key = {item["key"]: item for item in data["series"]}
    if "reading" in by_key:
        reading = by_key["reading"]
        if reading["title"] != "阅读正确率" or reading["caption"] != "最近 15 次":
            raise AssertionError(f"{label}: reading chart should span all 22 filtered records: {reading['title']} {reading['caption']}")
        if reading["axisLabels"] != ["0", "20", "40", "60", "80", "100"]:
            raise AssertionError(f"{label}: reading axis is not the 0-100 accuracy domain")
        if not all(point.endswith("%") for point in reading["pointTitles"]):
            raise AssertionError(f"{label}: reading tooltips lost their % unit: {reading['pointTitles']}")
    if "writing" in by_key:
        writing = by_key["writing"]
        if writing["title"] != "写作 Band" or writing["caption"] != ("共 1 次" if mode == "single" else "共 3 次"):
            raise AssertionError(f"{label}: writing chart header: {writing['title']} {writing['caption']}")
        if writing["axisLabels"] != ["0.0", "1.5", "3.0", "4.5", "6.0", "7.5", "9.0"]:
            raise AssertionError(f"{label}: writing axis is not the full 0-9 Band domain")
        if mode != "single" and not any("Band 3.0" in point for point in writing["pointTitles"]):
            raise AssertionError(f"{label}: the low Band point is missing or clamped")
        if any("%" in point for point in writing["pointTitles"]):
            raise AssertionError(f"{label}: writing Band is forged as a percentage")
    if mode == "mixed":
        left, right = by_key["reading"], by_key["writing"]
        side_by_side = abs(left["top"] - right["top"]) < 2
        if (width > 740) != side_by_side:
            raise AssertionError(f"{label}: small multiples must sit side by side only on wide screens")
    if data["criteria"] or data["hasRadar"]:
        raise AssertionError(f"{label}: optional widgets should be absent in the default layout")


def assert_custom_widgets(page, name):
    page.get_by_role("button", name="设置小组件").click()
    panel = page.get_by_role("dialog", name="设置小组件")
    bounds = panel.bounding_box()
    if not bounds or bounds["y"] < 12 or bounds["y"] + bounds["height"] > page.viewport_size["height"] - 12:
        raise AssertionError(f"{name}: widget settings should fit inside the viewport: {bounds}")
    for heading in ("已显示", "可添加"):
        panel.get_by_role("heading", name=heading).wait_for()
    panel.get_by_role("button", name="移除正确率 / Band").click()
    chart_subjects = panel.get_by_role("group", name="正确率 / Band 科目")
    chart_subjects.get_by_role("checkbox", name="听力", exact=True).check()
    panel.get_by_role("button", name="添加正确率 / Band").click()
    panel.get_by_role("button", name="添加能力雷达").click()
    panel.get_by_role("button", name="添加写作四项评分表").click()
    panel.get_by_role("group", name="能力雷达宽度").get_by_role("button", name="整行").click()
    panel.get_by_role("button", name="上移能力雷达").click()
    panel.get_by_role("combobox", name="走势范围").select_option("30")
    panel.get_by_role("button", name="保存布局").click()
    page.locator(".history-radar svg").wait_for()
    widgets = page.locator(".history-trends [data-widget]")
    order = widgets.evaluate_all("(nodes) => nodes.map(node => node.dataset.widget)")
    expected = ["writing-radar", "score-trends", "writing-criteria"]
    if order != expected or "history-widget--wide" not in (widgets.first.get_attribute("class") or ""):
        raise AssertionError(f"{name}: widget order or width did not apply: {order}")
    page.locator('[data-widget="score-trends"]').scroll_into_view_if_needed()
    page.locator('[data-widget="score-trends"] [data-trend-scale="listening"]').wait_for()
    criteria = page.locator('[data-widget="writing-criteria"]')
    criteria.scroll_into_view_if_needed()
    criteria.locator("table").wait_for()
    data = read_geometry(page)
    assert_page_shape(name, "custom-widgets", data)
    if len(data["series"][0]["pointTitles"]) != 22 or not data["hasRadar"]:
        raise AssertionError(f"{name}: radar or 30-point trend missing")
    table = data["criteria"]
    if not table or table["head"] != ["评分项", "最新", "平均", "差值"] or len(table["rows"]) != 4:
        raise AssertionError(f"{name}: criteria table {table}")
    if table["rows"][0] != ["任务表现", "7.0", "6.5", "+0.5"]:
        raise AssertionError(f"{name}: criteria row: {table['rows'][0]}")


def assert_scope_from_all_records(page, label):
    limits = [call["query"].get("limit") for call in history_calls(page, "list_history")]
    if 20 not in limits or 200 in limits:
        raise AssertionError(f"{label}: expected paginated records without a full history download: {limits}")
    widgets = [call["widget"] for call in history_calls(page, "history_question_statistics") if "widget" in call]
    summaries = [w for w in widgets if w["projection"] == "summary"]
    scores = [w["filters"]["activity"] for w in widgets if w["projection"] == "scores"]
    if len(summaries) != 1 or sorted(scores) != ["reading", "writing"]:
        raise AssertionError(f"{label}: expected one summary and one query per chart: {widgets}")


def open_page(browser, name, width, height, mode):
    page = browser.new_page(viewport={"width": width, "height": height})
    errors = []
    page.on("pageerror", lambda error: errors.append(getattr(error, "stack", str(error))))
    spec = MODES[mode]
    install_history_mock(page, spec["items"], statistics=WRITING_STATISTICS)
    page.goto(f"{BASE_URL}{spec['url']}", wait_until="networkidle")
    page.wait_for_selector(".history-page .history-row")
    # The records page starts with the charts folded into one line.
    assert page.locator(".history-trends.is-collapsed").count() == 1, f"{name}/{mode}: charts should start folded"
    page.get_by_role("button", name="展开图表").click()
    page.wait_for_selector(".history-trends [data-trend-scale] svg")
    page.wait_for_timeout(120)
    return page, errors


def run_mode(browser, name, width, height, mode, report):
    page, errors = open_page(browser, name, width, height, mode)
    geometry = read_geometry(page)
    assert_page_shape(name, mode, geometry)
    assert_trends(name, mode, geometry)
    if not geometry["summary"].startswith("全部记录："):
        raise AssertionError(f"{name}/{mode}: summary sentence is missing: {geometry['summary']}")
    # The chip group counts the activity scope, not the mock's full record set.
    expected_total = f"共 {MODES[mode]['count']} 条记录"
    if not geometry["summaryChips"] or geometry["summaryChips"][0] != expected_total:
        raise AssertionError(f"{name}/{mode}: summary chips are missing: {geometry['summaryChips']}")
    if mode != "single":
        assert_scope_from_all_records(page, f"{name}/{mode}")
    page.screenshot(path=str(REPORT_DIR / f"history-filter-analytics-{mode}-{name}-current.png"), full_page=True)

    if mode == "mixed":
        # Filters open: the disclosure keeps the toolbar a single quiet line.
        page.locator("[data-history-toggle='filters']").click()
        page.wait_for_selector("#history-filter-panel")
        opened = read_geometry(page)
        assert_page_shape(name, "mixed-filters", opened)
        if page.locator("#history-min-score").is_enabled():
            raise AssertionError(f"{name}: the mixed tab must disable the score filter")
        page.locator("#history-start-date").fill("2026-07-05")
        page.wait_for_function("() => location.hash.includes('from=2026-07-05')")
        if page.locator("[data-history-clear-filters]").count() != 1:
            raise AssertionError(f"{name}: 已筛选 · 清除 did not appear for an active filter")
        page.screenshot(path=str(REPORT_DIR / f"history-filter-open-{name}-current.png"), full_page=True)
        page.locator("[data-history-clear-filters]").click()
        page.wait_for_function("() => !location.hash.includes('from=')")
        if page.locator("#history-start-date").input_value() != "":
            raise AssertionError(f"{name}: clearing filters did not empty the date field")
    if mode == "mixed":
        assert_custom_widgets(page, name)
    if errors:
        raise AssertionError(f"{name}/{mode}: page errors: {errors}")
    report.append({"name": name, "mode": mode, "geometry": geometry})
    page.close()


def main():
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    report = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            for mode in MODES:
                viewports = CASES if mode == "mixed" else (("mobile", 390, 844), ("desktop", 1440, 900))
                for name, width, height in viewports:
                    run_mode(browser, name, width, height, mode, report)
        finally:
            browser.close()
    (REPORT_DIR / "history-filter-analytics-visual-report.json").write_text(
        json.dumps({"status": "passed", "cases": report}, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(json.dumps({"status": "passed", "cases": [f"{item['name']}/{item['mode']}" for item in report]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
