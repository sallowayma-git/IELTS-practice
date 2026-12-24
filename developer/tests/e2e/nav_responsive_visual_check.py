import json
import os
from pathlib import Path

from playwright.sync_api import sync_playwright
from visual_test_support import capture_state, wait_for_route_layout


BASE_URL = os.environ.get("NAV_VISUAL_BASE_URL", "http://127.0.0.1:4175")
REPORT_DIR = Path(__file__).parent / "reports"
CASES = (
    ("desktop", 1440, 900),
    ("tablet", 768, 1024),
    ("wide-mobile", 488, 1055),
    ("mobile", 390, 844),
    ("small", 360, 800),
    ("narrow", 320, 844),
)
ROUTES = (
    ("reading", "/?view=browse", "题库"),
    ("coach", "/coach", "Nina"),
    ("notebook", "/notebook", "札记"),
    ("history", "/history", "历史"),
    ("settings", "/settings", "设置"),
)
ROUTE_VIEWS = {
    'reading': '.practice-library',
    'coach': '[data-companion-page]',
    'notebook': '[data-notebook]',
    'history': '.history-page',
    'settings': '.settings-page',
}
# The library owns the three practice subjects in its secondary row.
NAV_LABELS = ["总览", "清单", "Nina", "题库", "生词", "札记", "历史", "更多", "设置"]
SUB_LABELS = {"reading": ["阅读", "写作", "听力"]}


def expected_href_for(label):
    return {
        "总览": "#/",
        "清单": "#/checklist",
        "Nina": "#/coach",
        "题库": "#/?view=browse",
        "生词": "#/vocabulary",
        "札记": "#/notebook",
        "历史": "#/history",
        "更多": "#/?view=more",
        "设置": "#/settings",
    }[label]


def install_tauri_mock(page):
    script = r"""
    (() => {
      window.__TAURI__ = window.__TAURI__ || {};
      window.__TAURI_INTERNALS__ = window.__TAURI_INTERNALS__ || {};
      window.__TAURI__.core = {
        invoke: async (command) => {
          if (command === 'suite_list_active' || command === 'endless_list_active') return { ok: true, data: [] };
          if (command === 'companion_profile_get') {
            return { ok: true, data: { name: 'Nina', greeting: '', suggestions: [], aiConfigured: false } };
          }
          if (command === 'companion_threads_list') return { ok: true, data: { items: [] } };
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
          if (command === 'get_app_info') {
            return { name: 'ielts-evo-tauri', version: '0.1.0', tauriVersion: '2', productName: 'IELTS EVO', host: 'tauri' };
          }
          if (command === 'list_backups') return { ok: true, data: [] };
          return { ok: true, data: null };
        }
      };
    })();
    """
    page.add_init_script(script)


def read_geometry(page):
    return page.evaluate(
        """
        () => {
          const nav = document.querySelector('.nav-shell');
          const links = document.querySelector('.nav-links');
          const items = [...document.querySelectorAll('.nav-item')];
          const linksRect = links?.getBoundingClientRect();
          const itemGeometry = items.map((item) => {
            const rect = item.getBoundingClientRect();
            const label = item.querySelector('.nav-label');
            return {
              label: label?.textContent.trim(),
              left: rect.left,
              right: rect.right,
              top: rect.top,
              bottom: rect.bottom,
              width: rect.width,
              height: rect.height,
              scrollWidth: item.scrollWidth,
              clientWidth: item.clientWidth,
                    ariaCurrent: item.getAttribute('aria-current'),
                    href: item.getAttribute('href')
            };
          });
          const visibleRows = [...new Set(itemGeometry.map((item) => Math.round(item.top)))];
          const columns = links ? getComputedStyle(links).gridTemplateColumns : '';
          return {
            viewport: [innerWidth, innerHeight],
            navLabel: nav?.getAttribute('aria-label'),
            navDisplay: links ? getComputedStyle(links).display : '',
            navOverflowX: links ? getComputedStyle(links).overflowX : '',
            linksScroll: links ? {
              overflowing: links.scrollWidth > links.clientWidth + 1,
              hinted: links.classList.contains('has-more-start') || links.classList.contains('has-more-end')
            } : null,
            columns,
            visibleRows,
            itemGeometry,
            subLabel: document.querySelector('.nav-sub')?.getAttribute('aria-label') || '',
            subItems: [...document.querySelectorAll('.nav-sub-item')].map((item) => ({
              label: item.textContent.trim(),
              href: item.getAttribute('href'),
              ariaCurrent: item.getAttribute('aria-current')
            })),
            linksBounds: linksRect ? {
              left: linksRect.left,
              right: linksRect.right,
              top: linksRect.top,
              bottom: linksRect.bottom
            } : null,
            documentScrollWidth: document.documentElement.scrollWidth,
            bodyScrollWidth: document.body.scrollWidth,
            overflowingElements: [...document.querySelectorAll('.app-main *')].flatMap(node => {
              const rect = node.getBoundingClientRect();
              return rect.width && (rect.right > innerWidth + 1 || rect.left < -1)
                ? [{ tag: node.tagName, class: node.className, left: rect.left, right: rect.right, width: rect.width }] : [];
            }).slice(0, 12)
          };
        }
        """
    )


def assert_geometry(case_name, route_name, expected_active, geometry):
    width = geometry["viewport"][0]
    if geometry["navLabel"] != "主导航":
        raise AssertionError(f"{case_name}/{route_name}: nav has no accessible label")
    if [item["label"] for item in geometry["itemGeometry"]] != NAV_LABELS:
        raise AssertionError(f"{case_name}/{route_name}: nav entries changed: {geometry['itemGeometry']}")
    expected_href = expected_href_for(expected_active)
    current = [item for item in geometry["itemGeometry"] if item["ariaCurrent"] == "page"]
    if len(current) != 1 or current[0]["href"] != expected_href:
        raise AssertionError(f"{case_name}/{route_name}: incorrect aria-current state {current}")
    expected_sub = SUB_LABELS.get(route_name, [])
    if [item["label"] for item in geometry["subItems"]] != expected_sub:
        raise AssertionError(f"{case_name}/{route_name}: secondary entries changed: {geometry['subItems']}")
    if expected_sub:
        if geometry["subLabel"] != "题库分类":
            raise AssertionError(f"{case_name}/{route_name}: secondary row lost its landmark: {geometry['subLabel']!r}")
        current_sub = [item for item in geometry["subItems"] if item["ariaCurrent"] == "page"]
        if len(current_sub) != 1 or current_sub[0]["href"] != expected_href:
            raise AssertionError(f"{case_name}/{route_name}: incorrect secondary aria-current state {current_sub}")
    bounds = geometry["linksBounds"]
    compact = width <= 1100 or geometry["viewport"][1] <= 800
    # A compact bar scrolls sideways: every entry stays reachable, the current one is in view.
    in_view = current if compact else geometry["itemGeometry"]
    if len(geometry["visibleRows"]) != 1:
        raise AssertionError(f"{case_name}/{route_name}: nav wrapped onto more than one row")
    if compact and geometry["navOverflowX"] != "auto":
        raise AssertionError(f"{case_name}/{route_name}: compact nav cannot scroll to every entry")
    if compact and geometry["linksScroll"]["overflowing"] and not geometry["linksScroll"]["hinted"]:
        raise AssertionError(f"{case_name}/{route_name}: compact nav does not hint at hidden entries")
    for item in in_view:
        if item["left"] < bounds["left"] - 1 or item["right"] > bounds["right"] + 1:
            raise AssertionError(f"{case_name}/{route_name}: {item['label']} is hidden outside the nav")
    for item in geometry["itemGeometry"]:
        if item["scrollWidth"] > item["clientWidth"] + 1:
            raise AssertionError(f"{case_name}/{route_name}: {item['label']} text is clipped")
    if geometry["documentScrollWidth"] > width + 1 or geometry["bodyScrollWidth"] > width + 1:
        raise AssertionError(f"{case_name}/{route_name}: page overflows: {json.dumps(geometry, ensure_ascii=False)}")

    if width <= 640:
        # Each navigation entry stays tappable.
        if any(item["height"] < 43.5 for item in geometry["itemGeometry"]):
            raise AssertionError(f"{case_name}/{route_name}: compact nav touch target is below 44px")
    if geometry["navDisplay"] != "flex":
        raise AssertionError(f"{case_name}/{route_name}: desktop/tablet nav layout changed unexpectedly")


def assert_focus_visible(page, case_name, route_name):
    # Exercise keyboard modality and navigation, including a genuinely visible ring.
    page.locator('.nav-item').filter(has_text='更多').focus()
    page.keyboard.press('Tab')
    focus = page.evaluate(
        """
        () => {
          const active = document.activeElement;
          const links = document.querySelector('.nav-links');
          return {
            label: active?.textContent.trim(),
            outlineStyle: active ? getComputedStyle(active).outlineStyle : '',
            outlineWidth: active ? getComputedStyle(active).outlineWidth : '',
            focusVisible: active?.matches(':focus-visible'),
            inView: Boolean(active && links)
              && active.getBoundingClientRect().left >= links.getBoundingClientRect().left - 1
              && active.getBoundingClientRect().right <= links.getBoundingClientRect().right + 1
          };
        }
        """
    )
    if not focus["focusVisible"] or "设置" not in focus["label"] or focus["outlineStyle"] == "none" or focus["outlineWidth"] == "0px":
        raise AssertionError(f"{case_name}/{route_name}: keyboard focus is not visible")
    if not focus["inView"]:
        raise AssertionError(f"{case_name}/{route_name}: the focused entry stays scrolled out of the nav")


def main():
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    report = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            for case_name, width, height in CASES:
                page = browser.new_page(viewport={"width": width, "height": height})
                install_tauri_mock(page)
                route_results = []
                for route_name, route, expected_active in ROUTES:
                    page.goto(f"{BASE_URL}/#{route}", wait_until="networkidle")
                    page.wait_for_selector(".nav-links .nav-item")
                    expected_href = expected_href_for(expected_active)
                    page.wait_for_function(
                        "href => [...document.querySelectorAll('.nav-item[aria-current=page]')].some((item) => (item.getAttribute('href') || '') === href)",
                        arg=expected_href,
                    )
                    wait_for_route_layout(page, ROUTE_VIEWS[route_name])
                    geometry = read_geometry(page)
                    assert_geometry(case_name, route_name, expected_active, geometry)
                    assert_focus_visible(page, case_name, route_name)
                    route_results.append({"route": route_name, "geometry": geometry})

                page.goto(f"{BASE_URL}/#/?view=browse", wait_until="networkidle")
                page.wait_for_selector(".nav-links .nav-item")
                page.screenshot(path=str(REPORT_DIR / f"nav-{case_name}-current.png"), full_page=False)
                report.append({"name": case_name, "routes": route_results})
                page.close()
        except Exception:
            capture_state(page, f'nav-{case_name}-{route_name}-failure')
            raise
        finally:
            browser.close()
    print(json.dumps(report, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
