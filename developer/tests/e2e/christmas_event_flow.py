"""Seasonal control integration using test artwork on HTTP and file://."""
from __future__ import annotations

import json
import threading
from datetime import datetime, timezone
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[3]
FIXTURE = """
window.seasonalProbe = { mounts: 0, destroys: 0, motion: [] };
window.AtlasSeasonalVisuals = { christmas2026: {
    mount({ host, signal }) {
        seasonalProbe.mounts++;
        const scene = document.createElement('div');
        scene.dataset.testSeasonalScene = '1';
        host.appendChild(scene);
        return {
            destroy() { seasonalProbe.destroys++; host.replaceChildren(); },
            setMotionEnabled(value) { seasonalProbe.motion.push(value); }
        };
    }
} };
"""


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, _format: str, *_args: object) -> None:
        return


def verify(browser, url: str, report: list) -> None:
    context = browser.new_context(timezone_id="Europe/London")
    context.add_init_script(FIXTURE)
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.clock.install(time=datetime(2026, 12, 25, 12, tzinfo=timezone.utc))
    page.goto(url, wait_until="load")
    page.wait_for_function("window.AtlasSeasonalEvent?.getState().status === 'active'")
    page.wait_for_function("window.app?.isInitialized && window.LicenseModal")
    page.evaluate("""async () => {
        await AppData.ready;
        await LicenseModal.accept();
        await AppLazyLoader.ensureGroup('theme-tools');
        showThemeSwitcherModal();
    }""")
    assert page.locator("#atlas-seasonal-visual").count() == 1
    assert page.locator("#seasonal-theme-notice").count() == 1
    assert page.locator("#shui-three-bg").count() == 0
    assert page.locator("body").get_attribute("data-bg-theme") == "seasonal"
    original = page.evaluate("async () => await AppData.preferences.getThreeBackground()")
    assert original != "christmas-2026"
    toggle = page.locator("#seasonal-theme-toggle")
    toggle.click()
    assert page.evaluate("AtlasSeasonalEvent.getState().eligible && AtlasSeasonalEvent.getState().status === 'ordinary'")
    assert page.evaluate("AppData.preferences.getThreeBackground()") == original
    assert page.locator("#atlas-seasonal-visual").count() == 0
    toggle.click()
    page.wait_for_function("AtlasSeasonalEvent.getState().status === 'active'")
    page.locator('[data-index-action="switch-bg-theme"][data-action-value="newjeans"]').click()
    page.wait_for_function("async () => (await AppData.preferences.getThreeBackground()) === 'newjeans'")
    assert page.locator("body").get_attribute("data-bg-theme") == "newjeans"
    assert page.evaluate("AtlasSeasonalEvent.getState().status") == "ordinary"
    page.evaluate("window.dispatchEvent(new Event('focus'))")
    assert page.locator("#atlas-seasonal-visual").count() == 0
    toggle.click()
    page.wait_for_function("AtlasSeasonalEvent.getState().status === 'active'")
    page.evaluate("applyDefaultTheme()")
    assert page.evaluate("AtlasSeasonalEvent.getState().status") == "ordinary"
    page.wait_for_function("async () => await AppData.preferences.getTheme() === 'default'")
    assert page.evaluate("async () => await AppData.preferences.getTheme()") == "default"
    toggle.click()
    page.wait_for_function("AtlasSeasonalEvent.getState().status === 'active'")
    page.emulate_media(reduced_motion="reduce")
    page.wait_for_function("seasonalProbe.motion.at(-1) === false")
    # No system-clock changes; wake the same page outside the activity window.
    page.clock.set_fixed_time(datetime(2026, 12, 29, tzinfo=timezone.utc))
    page.evaluate("window.dispatchEvent(new Event('focus'))")
    page.wait_for_function("AtlasSeasonalEvent.getState().status === 'inactive'")
    assert page.locator("#atlas-seasonal-visual").count() == 0
    assert page.locator("#seasonal-theme-notice").count() == 0
    assert page.locator('link[href*="christmas-visual.css"]').count() == 0
    assert page.locator("body").get_attribute("data-bg-theme") == "newjeans"
    assert page.locator("html").get_attribute("data-theme") is None
    assert page.evaluate("seasonalProbe.mounts === 4 && seasonalProbe.destroys === 4")
    assert not errors, errors
    report.append({"protocol": url.split(":")[0], "activation": True, "restored": "newjeans", "pageErrors": errors})
    context.close()


def main() -> None:
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietHandler, directory=str(ROOT)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    report = []
    try:
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(headless=True)
            verify(browser, f"http://127.0.0.1:{server.server_address[1]}/index.html", report)
            verify(browser, (ROOT / "index.html").as_uri(), report)
            # A script loading successfully without registering a visual must fall back.
            context = browser.new_context()
            page = context.new_page()
            page.route("**/christmas-visual.bundle.js*", lambda route: route.fulfill(
                content_type="text/javascript", body="window.AtlasSeasonalVisuals = {};"))
            page.goto(f"http://127.0.0.1:{server.server_address[1]}/index.html?christmasPreview=1", wait_until="load")
            page.wait_for_function("AtlasSeasonalEvent.getState().status === 'fallback'")
            assert page.locator("body").get_attribute("data-seasonal-event") is None
            assert page.locator("#atlas-seasonal-visual").count() == 0
            context.close()
            for blocked in ["christmas-visual.bundle.js", "christmas-visual.css"]:
                context = browser.new_context()
                context.add_init_script(FIXTURE)
                page = context.new_page()
                page.route("**/" + blocked + "*", lambda route: route.abort())
                page.goto(f"http://127.0.0.1:{server.server_address[1]}/index.html?christmasPreview=1", wait_until="load")
                page.wait_for_function("AtlasSeasonalEvent.getState().status === 'fallback'")
                page.wait_for_function("window.app?.isInitialized === true")
                assert page.locator("body").get_attribute("data-seasonal-event") is None
                assert page.locator("#atlas-seasonal-visual").count() == 0
                context.close()
            browser.close()
        print(json.dumps({"status": "pass", "flows": report, "missingArtworkFallback": True,
                          "optionalScriptAndStyleFailuresKeepAppReady": True}))
    finally:
        server.shutdown()


if __name__ == "__main__":
    main()
