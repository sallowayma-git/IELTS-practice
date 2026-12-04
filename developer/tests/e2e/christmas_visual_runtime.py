"""Compare normal and real Christmas rendering and verify practice persistence."""
import argparse
import json
import statistics
import threading
from functools import partial
from http.server import ThreadingHTTPServer
from urllib.parse import urlparse

from playwright.sync_api import sync_playwright

from christmas_event_flow import QuietHandler, ROOT

PREFIX = "/assets/christmas-2026/"
FRAMES = """() => new Promise(resolve => {
    const frames = [];
    let previous, start;
    function frame(now) {
        start ??= now;
        if (previous !== undefined) frames.push(now - previous);
        previous = now;
        if (now - start < 2000) requestAnimationFrame(frame);
        else {
            frames.sort((a, b) => a - b);
            resolve({p95FrameMs: frames[Math.floor(frames.length * .95)],
                framesOver33ms: frames.filter(d => d > 33.5).length});
        }
    }
    requestAnimationFrame(frame);
})"""


def open_ready(page, url):
    page.goto(url, wait_until="load")
    page.wait_for_function("window.app?.isInitialized && window.LicenseModal")
    page.evaluate("async () => { await AppData.ready; await LicenseModal.accept(); }")
    page.wait_for_function("!document.querySelector('#license-modal.show')")


def probe(browser, url, active, width, height, cpu_rate, dpr=1, measure=True):
    with browser.new_context(viewport={"width": width, "height": height}, device_scale_factor=dpr) as context:
        page = context.new_page()
        cdp = context.new_cdp_session(page)
        cdp.send("Emulation.setCPUThrottlingRate", {"rate": cpu_rate})
        cdp.send("Performance.enable")
        errors, failed, assets = [], [], {}
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.on("requestfailed", lambda request: failed.append(request.url) if PREFIX in request.url else None)
        def capture(response):
            path = urlparse(response.url).path
            if PREFIX in path:
                assets[path] = int(response.headers.get("content-length", "0"))
                if not response.ok:
                    failed.append(response.url)
        page.on("response", capture)

        open_ready(page, url)
        status = "active" if active else "inactive"
        page.wait_for_function("status => AtlasSeasonalEvent.getState().status === status", arg=status)
        canvas = page.locator(".xmas26-canvas")
        if active:
            assert canvas.count() == 1
            assert page.locator("#shui-three-bg").count() == 0
            page.wait_for_function("Array.from(document.querySelectorAll('.xmas26-art')).every(img => img.complete && img.naturalWidth > 0)")
            pixels = canvas.evaluate("(c) => c.width * c.height")
            assert 0 < pixels <= 1_500_000, pixels
        else:
            assert canvas.count() == 0
            pixels = 0

        result = {"mode": status, "viewport": [width, height, dpr], "cpuRate": cpu_rate, "canvasPixels": pixels}
        if measure:
            metric = lambda: next(v["value"] for v in cdp.send("Performance.getMetrics")["metrics"] if v["name"] == "TaskDuration")
            start = metric()
            result.update(page.evaluate(FRAMES))
            result["mainThreadTaskMsOver2s"] = round((metric() - start) * 1000, 1)
            durations = []
            for run in range(4):
                for name in ["browse", "practice", "more", "settings", "overview"]:
                    nav = page.locator(f".nav-btn[data-view='{name}']")
                    assert nav.count() == 1
                    started = page.evaluate("performance.now()")
                    nav.click()
                    page.wait_for_function("name => document.getElementById(name + '-view').classList.contains('active')", arg=name)
                    duration = page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => r(performance.now()))))")
                    if run:
                        durations.append(duration - started)
            result["warmNavigationMedianMs"] = round(statistics.median(durations), 1)
            result["warmNavigationMaxMs"] = round(max(durations), 1)

        if active and measure:
            before = page.evaluate("""async () => {
                const saved = await AppData.practice.completeAttempt({operationId:'seasonal-smoke-write',
                    record:{id:'seasonal-smoke-record', examId:'reading-seasonal-smoke', type:'reading',
                        totalQuestions:1, correctAnswers:1, answers:{1:'A'}}});
                if (!saved.committed) throw Error('Practice was not committed');
                return await AppData.practice.get('seasonal-smoke-record');
            }""")
            assert before["id"] == "seasonal-smoke-record"
            page.emulate_media(reduced_motion="reduce")
            page.wait_for_selector('.xmas26-stage[data-motion="paused"]')
            page.evaluate("AtlasSeasonalEvent.destroy()")
            assert canvas.count() == 0
            after = page.evaluate("AppData.practice.get('seasonal-smoke-record')")
            assert before == after
            open_ready(page, url.split("?")[0])
            assert before == page.evaluate("AppData.practice.get('seasonal-smoke-record')")
            result["practicePersistedAfterUnloadAndReload"] = True

        assert not failed and not errors, (failed, errors)
        if not active:
            assert not assets, list(assets)
        result["uniqueSeasonalRequests"] = len(assets)
        result["seasonalBodyBytes"] = sum(assets.values())
        result["requestedSeasonalFiles"] = sorted(path.removeprefix(PREFIX) for path in assets)
        return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=type(ROOT), default=ROOT)
    args = parser.parse_args()
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietHandler, directory=str(args.root)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_address[1]}/index.html"
    preview = url + "?christmasPreview=1"
    try:
        with sync_playwright() as playwright, playwright.chromium.launch() as browser:
            results = []
            for width, height, rate, dpr in [(1440, 900, 1, 1), (390, 844, 4, 3)]:
                results.append(probe(browser, url, False, width, height, rate, dpr))
                results.append(probe(browser, preview, True, width, height, rate, dpr))
            results.append(probe(browser, preview, True, 3840, 2160, 1, 2, measure=False))
            with browser.new_context() as context:
                page = context.new_page()
                page.goto((args.root / "index.html").resolve().as_uri() + "?christmasPreview=1")
                page.wait_for_function("AtlasSeasonalEvent.getState().status === 'active'")
                page.wait_for_function("document.querySelectorAll('.xmas26-art.is-loaded').length === 5")
            print(json.dumps({"results": results, "offlineArtwork": True}, indent=2))
    finally:
        server.shutdown()


if __name__ == "__main__":
    main()
