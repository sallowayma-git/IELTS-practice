#!/usr/bin/env python3
"""Tablet access over the LAN, end to end.

The desktop is the packaged release binary, staged and launched with an
ISOLATED %APPDATA% (the user's own data is never opened) and driven through
WebView2's CDP port.  The tablet is a separate Playwright Chromium context with
an iPad-like user agent and touch input, talking to the app over HTTP only.

Needs: a release binary (cargo build --release -p ielts-evo-tauri) built after
`npm --prefix apps/writing-vue run build`; Playwright for Python with Chromium.
Nothing here uses AI credentials: coach/companion calls are not made, so the
streaming path (channel messages over /__lan/events) is covered only by the
Rust and shim unit tests plus the write/submit round trips below.

Safety: refuses to start while an IELTS EVO process is already running (single
instance plugin; the user's own app) and never stops a process it did not
start.  It does not touch Windows Firewall; it prefers the machine's LAN
address and falls back to 127.0.0.1 (reported in the output).
"""
from __future__ import annotations

import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from packaged_tauri_flow import LISTENING_FIXTURE, ROOT, free_tcp_port  # noqa: E402

REPORTS = ROOT / "developer/tests/e2e/reports"
SHOTS = REPORTS / "lan-tablet"
APP = ROOT / "target/release/ielts-evo-tauri.exe"
PORT = 47821
IPAD_UA = ("Mozilla/5.0 (iPad; CPU OS 17_4 like Mac OS X) AppleWebKit/605.1.15 "
           "(KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1")
LANDSCAPE = {"width": 1180, "height": 820}
PORTRAIT = {"width": 820, "height": 1180}


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def log(message: str) -> None:
    print(f"[lan] {message}", flush=True)


# ---------------------------------------------------------------- utilities

def port_listening(host: str, port: int) -> bool:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.settimeout(0.5)
        return sock.connect_ex((host, port)) == 0


def lan_ip() -> str | None:
    """The address the OS routes to the internet from, as the app would pick it."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
        try:
            sock.connect(("192.0.2.1", 9))
            ip = sock.getsockname()[0]
        except OSError:
            return None
    return ip if not ip.startswith("127.") else None


def running_app_pids() -> list[int]:
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq ielts-evo-tauri.exe", "/FO", "CSV", "/NH"],
                         capture_output=True, text=True, check=False).stdout
    return [int(row.split('","')[1]) for row in out.splitlines() if row.startswith('"ielts-evo-tauri.exe"')]


def raw_http(base: str, method: str, path: str, *, body=None, headers=None, cookie=None):
    """One request, no cookies jar; returns (status, headers, text)."""
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(base + path, data=data, method=method)
    if body is not None:
        request.add_header("Content-Type", "application/json")
    if cookie:
        request.add_header("Cookie", cookie)
    for key, value in (headers or {}).items():
        request.add_header(key, value)
    try:
        with urllib.request.urlopen(request, timeout=20) as response:
            return response.status, dict(response.headers), response.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as error:
        return error.code, dict(error.headers), error.read().decode("utf-8", "replace")


def raw_socket_http(host: str, port: int, request_head: str) -> str:
    """For headers urllib refuses to forge (Host)."""
    with socket.create_connection((host, port), timeout=10) as sock:
        sock.sendall(request_head.encode())
        sock.settimeout(10)
        chunks = b""
        try:
            while True:
                part = sock.recv(4096)
                if not part:
                    break
                chunks += part
        except socket.timeout:
            pass
    return chunks.decode("utf-8", "replace")


def parse_invoke(text: str):
    return json.loads(text.strip())


# ---------------------------------------------------------------- the desktop

def write_tone(path: Path, seconds: int = 30, rate: int = 8000) -> None:
    import math
    import wave
    with wave.open(str(path), "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(rate)
        out.writeframes(b"".join(
            int(3000 * math.sin(2 * math.pi * 440 * n / rate)).to_bytes(2, "little", signed=True)
            for n in range(seconds * rate)))


def stage_runtime(app: Path, overrides: dict[str, Path]):
    """The host plus every declared resource in a throwaway folder.

    packaged_tauri_flow.stage_test_runtime also demands the frozen Python
    sidecar, which a local build does not have and this flow never uses (no AI),
    so the host and its resource packs are staged here.
    """
    config_path = ROOT / "src-tauri/tauri.conf.json"
    resources = json.loads(config_path.read_text(encoding="utf-8"))["bundle"]["resources"]
    temporary = tempfile.TemporaryDirectory(prefix="ielts-lan-runtime-", ignore_cleanup_errors=True)
    root = Path(temporary.name).resolve()
    shutil.copy2(app, root / app.name)
    for source_name, target_name in resources.items():
        source = overrides.get(target_name) or (config_path.parent / source_name).resolve()
        destination = root / target_name
        if source.is_dir():
            shutil.copytree(source, destination)
        else:
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, destination)
    return temporary, root / app.name


class Desktop:
    """The packaged app with an isolated data dir, reachable through CDP."""

    def __init__(self, playwright):
        self.playwright = playwright
        self.process: subprocess.Popen | None = None
        self.browser = None
        self.page = None
        self.appdata = tempfile.TemporaryDirectory(prefix="ielts-lan-appdata-", ignore_cleanup_errors=True)
        self.runtime = None
        self.cdp_port = free_tcp_port()
        self.errors: list[str] = []

    def start(self):
        self.pack = tempfile.TemporaryDirectory(prefix="ielts-lan-pack-", ignore_cleanup_errors=True)
        pack = Path(self.pack.name) / "listening"
        shutil.copytree(LISTENING_FIXTURE, pack)
        write_tone(pack / "audio/exam.wav")  # the shipped fixture is 48 bytes: nothing to seek in
        self.runtime, app = stage_runtime(APP, {"listening": pack})
        env = {
            **os.environ,
            "APPDATA": self.appdata.name,
            "LOCALAPPDATA": self.appdata.name,
            "WEBVIEW2_USER_DATA_FOLDER": str(Path(self.appdata.name) / "webview"),
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={self.cdp_port}",
        }
        self.process = subprocess.Popen([str(app)], env=env, cwd=str(app.parent),
                                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.time() + 90
        while time.time() < deadline:
            try:
                self.browser = self.playwright.chromium.connect_over_cdp(f"http://127.0.0.1:{self.cdp_port}")
                break
            except Exception:
                time.sleep(1)
        require(self.browser is not None, "WebView2 CDP port never opened")
        # CDP may be ready while the WebView is still at about:blank. Use
        # Playwright waits so the page creation and navigation events run.
        require(self.browser.contexts, "desktop webview context not found")
        context = self.browser.contexts[0]
        self.page = context.pages[0] if context.pages else context.wait_for_event("page", timeout=60000)
        self.page.wait_for_url(re.compile(r"^(?:https?|tauri)://(?:tauri\.)?localhost(?::\d+)?/"),
                               wait_until="domcontentloaded", timeout=60000)
        self.page.on("console", lambda m: self.errors.append(m.text) if m.type == "error" else None)
        self.page.on("pageerror", lambda e: self.errors.append(str(e)))
        self.page.wait_for_function("document.querySelector('#app') && document.querySelector('#app').children.length > 0",
                                    timeout=60000)
        try:  # a fresh profile opens the first-run tour over the page
            self.page.wait_for_selector("[data-tour-skip]", timeout=8000)
            self.page.locator("[data-tour-skip]").click()
            self.page.locator("[data-guided-tour]").wait_for(state="detached", timeout=10000)
        except Exception:
            pass
        require(str(Path(self.appdata.name) / "IELTS EVO") and (Path(self.appdata.name) / "IELTS EVO").exists(),
                "the app did not use the isolated data directory")

    def invoke(self, command: str, args: dict | None = None):
        return self.page.evaluate(
            "([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a).then(v => ({ok: true, v}), e => ({ok: false, e: String(e)}))",
            [command, args or {}])

    def goto(self, route: str):
        self.page.evaluate("(r) => { location.hash = r }", route)

    def stop(self):
        try:
            if self.browser:
                self.browser.close()
        except Exception:
            pass
        if self.process and self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(15)
            except subprocess.TimeoutExpired:
                self.process.kill()
        if self.runtime:
            self.runtime.cleanup()
        self.appdata.cleanup()
        if getattr(self, 'pack', None):
            self.pack.cleanup()


# ---------------------------------------------------------------- the tablet

INIT_SCRIPT = r"""
(() => {
  if (window.__lanWrapped) return; window.__lanWrapped = true;
  const original = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const url = typeof input === 'string' ? input : input.url;
    const response = await original(input, init);
    if (url.indexOf('/__lan/invoke') !== -1 || response.status === 401) {
      let cmd = '';
      try { cmd = JSON.parse(init && init.body || '{}').cmd || ''; } catch (e) {}
      response.clone().text().then((text) => {
        let code = '';
        try { const j = JSON.parse(text.trim()); code = (j.error && j.error.code) || ''; } catch (e) {}
        if (response.status === 401 || code === 'lan.forbidden') window.__lanReport && window.__lanReport(cmd || url, String(response.status), code);
      }).catch(() => {});
    }
    return response;
  };
})();
"""


class Tablet:
    def __init__(self, browser, name: str, viewport=LANDSCAPE):
        self.name = name
        self.context = browser.new_context(user_agent=IPAD_UA, viewport=viewport, has_touch=True, is_mobile=True,
                                           device_scale_factor=2, locale="zh-CN")
        self.page = self.context.new_page()
        self.console_errors: list[str] = []
        self.failed: list[str] = []
        self.forbidden: list[tuple[str, str, str]] = []
        self.page.on("console", lambda m: self.console_errors.append(m.text) if m.type == "error" else None)
        self.page.on("pageerror", lambda e: self.console_errors.append("pageerror: " + str(e)))
        self.page.on("requestfailed", lambda r: self.failed.append(f"{r.method} {r.url} {r.failure}"))
        self.page.on("response", lambda r: self.failed.append(f"{r.status} {r.url}") if r.status >= 400 and "/__lan/invoke" not in r.url else None)
        self.page.expose_function("__lanReport", lambda cmd, status, code: self.forbidden.append((cmd, status, code)))
        self.page.add_init_script(INIT_SCRIPT)

    def shot(self, label: str):
        SHOTS.mkdir(parents=True, exist_ok=True)
        path = SHOTS / f"{label}.png"
        self.page.screenshot(path=str(path), full_page=False)
        return path

    def close(self):
        self.context.close()


# ---------------------------------------------------------------- the flow

class Flow:
    def __init__(self, pw):
        self.pw = pw
        self.checks: dict[str, str] = {}
        self.notes: dict[str, object] = {}
        self.desktop = Desktop(pw)
        self.browser = None
        self.tablet: Tablet | None = None
        self.host = "127.0.0.1"
        self.base = ""

    # -- helpers
    def status(self) -> dict:
        reply = self.desktop.invoke("lan_status")
        require(reply["ok"] and reply["v"].get("ok"), f"lan_status failed: {reply}")
        return reply["v"]["data"]

    def code(self) -> str:
        code = self.status().get("pairingCode")
        require(code and re.fullmatch(r"\d{6}", code), f"no pairing code: {code}")
        return code

    def pass_(self, name: str, detail: str = ""):
        self.checks[name] = "passed"
        log(f"PASS {name} {detail}")

    def pair(self, tablet: Tablet):
        tablet.page.goto(self.base + "/")
        tablet.page.fill("#code", self.code())
        tablet.page.wait_for_selector("[data-practice-reading-home]", timeout=30000)

    def settle(self, tablet: Tablet, seconds: float = 1.5):
        time.sleep(seconds)

    def route(self, tablet: Tablet, hash_: str, selector: str):
        tablet.page.evaluate("(h) => { location.hash = h }", hash_)
        tablet.page.wait_for_selector(selector, timeout=30000)
        self.settle(tablet)

    def both_orientations(self, tablet: Tablet, label: str):
        for name, size in (("landscape", LANDSCAPE), ("portrait", PORTRAIT)):
            tablet.page.set_viewport_size(size)
            time.sleep(1)
            tablet.shot(f"{label}-{name}")
            overflow = tablet.page.evaluate(
                "() => document.documentElement.scrollWidth - document.documentElement.clientWidth")
            require(overflow <= 1, f"{label} {name}: page scrolls sideways by {overflow}px")
        tablet.page.set_viewport_size(LANDSCAPE)

    # -- a. off, then on through the settings card
    def feature_off_then_on(self):
        d = self.desktop
        require(not port_listening("127.0.0.1", PORT), f"port {PORT} is already in use before the test")
        self.pass_("offByDefault", f"port {PORT} closed at launch")
        d.goto("#/settings")
        d.page.wait_for_selector("#settings-lan", timeout=30000)
        d.page.locator("#settings-lan").scroll_into_view_if_needed()
        require(d.page.locator("#lan-switch").is_visible(), "settings card has no switch")
        d.page.locator("#lan-switch").click()
        d.page.wait_for_selector(".lan-pairing__code", timeout=20000)
        d.page.wait_for_selector("#settings-general #settings-sync #sync-details", timeout=5000)
        sync = d.invoke("device_sync", {"action": "status"})
        require(sync["v"]["data"]["phase"] == "off", "opening tablet access must not start sync")
        code = d.page.locator(".lan-pairing__code").inner_text().strip()
        require(re.fullmatch(r"\d{6}", code), f"pairing code is not 6 digits: {code!r}")
        require(d.page.locator(".lan-pairing__qr").is_visible(), "QR image missing")
        url = d.page.locator(".lan-pairing .settings-path").inner_text().strip()
        require(re.fullmatch(r"http://[\d.]+:\d+/", url), f"bad URL on card: {url}")
        require(port_listening("127.0.0.1", PORT), "port not listening after switching on")
        SHOTS.mkdir(parents=True, exist_ok=True)
        d.page.locator("#settings-lan").screenshot(path=str(SHOTS / "desktop-settings-card.png"))
        status = self.status()
        ip = status["addresses"][0]["ip"]
        self.host = ip if port_listening(ip, PORT) else "127.0.0.1"
        self.base = f"http://{self.host}:{status['port']}"
        self.notes["tabletBase"] = self.base
        self.notes["usedLanAddress"] = self.host != "127.0.0.1"
        self.pass_("settingsCardOn", f"{url} code shown, QR shown, tablet base {self.base}")
        # the QR payload really is /pair#<token>
        qr = d.page.locator(".lan-pairing__qr")
        png = SHOTS / "_qr.png"
        qr.screenshot(path=str(png))
        import cv2
        image = cv2.imread(str(png))
        image = cv2.resize(image, None, fx=4, fy=4, interpolation=cv2.INTER_NEAREST)
        image = cv2.copyMakeBorder(image, 80, 80, 80, 80, cv2.BORDER_CONSTANT, value=(255, 255, 255))
        decoded, _, _ = cv2.QRCodeDetector().detectAndDecode(image)
        png.unlink(missing_ok=True)
        require(re.fullmatch(r"http://[\d.]+:\d+/pair#[\w-]+", decoded or ""), f"QR does not decode to a pair link: {decoded!r}")
        self.qr_link = decoded
        self.pass_("qrDecodes", decoded.split("#")[0])

    # -- b. pairing, c. overlay
    def pairing(self):
        self.tablet = tablet = Tablet(self.browser, "tablet")
        page = tablet.page
        page.goto(self.base + "/")
        require(page.url.rstrip("/").endswith("/pair"), f"no session did not land on /pair: {page.url}")
        page.fill("#code", "000000" if self.code() != "000000" else "111111")
        page.wait_for_function("document.getElementById('status').dataset.kind === 'error'", timeout=10000)
        message = page.locator("#status").inner_text()
        require("配对码" in message, f"wrong code message: {message}")
        page.fill("#code", "")
        tablet.shot("pairing-page")
        self.pass_("wrongCodeRejected", message)
        # QR link from a fresh context: token pairs and leaves the address bar
        qr_port_host = self.qr_link.split("/pair#")
        token_url = f"{self.base}/pair#{qr_port_host[1]}"
        page.goto("about:blank")  # a hash-only change would not reload the page
        page.goto(token_url)
        try:
            page.wait_for_selector("[data-practice-reading-home]", timeout=30000)
        except Exception:
            raise AssertionError(f"QR link did not pair: url={page.url} status={page.locator('#status').inner_text() if page.locator('#status').count() else None}")
        require("#" in page.url and "pair" not in page.url, f"unexpected URL after QR pairing: {page.url}")
        history_entries = page.evaluate("() => history.length")
        self.notes["urlAfterQrPairing"] = page.url
        self.pass_("qrLinkPairs", f"landed on {page.url}")
        # c. the desktop locks and names the device
        overlay = self.desktop.page.locator(".lan-takeover")
        overlay.wait_for(timeout=20000)
        text = overlay.inner_text()
        require("iPad" in text, f"overlay does not name the device: {text!r}")
        SHOTS.mkdir(parents=True, exist_ok=True)
        self.desktop.page.screenshot(path=str(SHOTS / "desktop-overlay.png"))
        self.pass_("desktopOverlay", text.replace("\n", " "))
        # take back, pair again by typing the (new) code
        self.take_back()
        old = page.context.cookies()
        tablet.page.goto(self.base + "/")
        require(tablet.page.url.rstrip("/").endswith("/pair") or tablet.page.locator("#code").count() == 1,
                "revoked session still opened the app")
        tablet.page.fill("#code", self.code())
        tablet.page.wait_for_selector("[data-practice-reading-home]", timeout=30000)
        self.pass_("codePairs", "6-digit code entered on the pairing page")

    def take_back(self):
        d = self.desktop
        d.page.locator(".lan-takeover button.btn-primary").click()
        d.page.locator(".lan-takeover").wait_for(state="detached", timeout=30000)
        d.page.wait_for_selector("#app > *", timeout=30000)
        time.sleep(1.5)

    # -- d. reading
    def reading(self):
        tablet = self.tablet
        page = tablet.page
        self.route(tablet, "/?view=browse", ".reading-card__cta")
        self.both_orientations(tablet, "library")
        page.locator(".reading-card__cta").first.tap()
        page.wait_for_selector("[data-practice-reading-page]", timeout=30000)
        self.settle(tablet, 2.5)
        asset_id = page.url.split("/reading/")[1].split("?")[0]
        for question in ("q1", "q2"):
            page.locator(f"input[name={question}]").nth(1).tap()
        page.locator("input[name=q7]").fill("cooking")
        # every typed (fill-in) answer on the page, not one hand-picked field
        typed = page.evaluate("""() => Object.fromEntries(Array.from(document.querySelectorAll(
          '#question-groups input[type=text], #question-groups input:not([type]), #question-groups textarea'))
          .filter(el => el.name && el.name !== 'q7').slice(0, 2).map(el => [el.name, 'tablet-' + el.name]))""")
        for name, text in typed.items():
            page.locator(f"#question-groups [name={name}]").first.fill(text)
        page.evaluate("""() => {
          const node = document.querySelector('#left p:nth-of-type(2)') || document.querySelector('#left p');
          const range = document.createRange(); range.selectNodeContents(node);
          const selection = getSelection(); selection.removeAllRanges(); selection.addRange(range);
          document.dispatchEvent(new Event('selectionchange'));
        }""")
        page.get_by_text("Highlight", exact=True).tap()
        page.wait_for_selector("#left .hl", timeout=10000)
        time.sleep(4)
        expected_text = {"q7": "cooking", **typed}

        def saved_answers():
            draft = page.evaluate(
                "(a) => window.__TAURI_INTERNALS__.invoke('reading_get_open_draft', {assetId: a})", asset_id)
            return {row["questionId"]: row["answer"] for row in draft["data"]["attempt"]["answers"] if row["answer"]}

        answers = saved_answers()
        require(answers.get("q1") == "FALSE", f"draft not saved on the desktop: {answers}")
        require(all(answers.get(k) == v for k, v in expected_text.items()), f"typed answers not saved: {answers}")
        self.both_orientations(tablet, "reading")
        page.reload()
        page.wait_for_selector("[data-practice-reading-page]", timeout=30000)
        self.settle(tablet, 2.5)
        state = page.evaluate("() => [document.querySelectorAll('input[type=radio]:checked').length, document.querySelectorAll('#left .hl').length]")
        require(state[0] == 2 and state[1] >= 1, f"reload did not restore answers/highlight: {state}")
        shown = page.evaluate("""(names) => Object.fromEntries(names.map(n => [n,
          (document.querySelector('#question-groups [name=' + n + ']') || {}).value]))""", list(expected_text))
        require(shown == expected_text, f"typed answers did not survive the reload: shown {shown}, expected {expected_text}")
        # the next autosave after a restore must not blank what was typed: edit something else, wait, re-read
        page.locator("input[name=q2]").nth(0).tap()
        time.sleep(4)
        after = saved_answers()
        require(all(after.get(k) == v for k, v in expected_text.items()),
                f"an autosave after the restore destroyed typed answers: {after}")
        self.pass_("readingDraftRestored", f"answers saved {after}; after reload radios={state[0]} highlights={state[1]} text={shown}")
        page.locator("#submit-btn").tap()
        page.wait_for_selector(".practice-review-exit", timeout=30000)
        require("/review/" in page.url, f"submit did not reach the review page: {page.url}")
        self.pass_("readingSubmit", page.url.split("?")[0])
        self.notes["readingAssetId"] = asset_id

    # -- e. listening
    def listening(self):
        tablet = self.tablet
        page = tablet.page
        audio = []
        page.on("response", lambda r: audio.append((r.status, r.headers.get("content-range"), r.request.headers.get("range")))
                if "/__lan/audio/" in r.url else None)
        self.route(tablet, "/listening/l1-e2e", "[data-listening-question-groups]")
        page.wait_for_function("document.querySelector('audio') && document.querySelector('audio').readyState >= 1", timeout=20000)
        info = page.evaluate("""() => { const a = document.querySelector('audio');
          return {src: a.src, duration: a.duration, error: a.error && a.error.code}; }""")
        require("/__lan/audio/" in info["src"] and not info["error"], f"audio element: {info}")
        seek = page.evaluate("""() => { const a = document.querySelector('audio');
          return new Promise((resolve) => {
            a.addEventListener('seeked', () => resolve({time: a.currentTime, duration: a.duration}), {once: true});
            a.currentTime = a.duration / 2; setTimeout(() => resolve({time: a.currentTime, timeout: true}), 8000);
          }); }""")
        require(not seek.get("timeout") and seek["time"] > 1, f"seeking did not work: {seek}")
        require(audio and all(item[0] == 206 for item in audio), f"audio responses were not 206: {audio}")
        self.notes["audioResponses"] = audio
        self.both_orientations(tablet, "listening")
        self.pass_("listeningAudio", f"{info['duration']:.1f}s, seek to {seek['time']:.1f}s, responses {[a[0] for a in audio]}")

    # -- f. other pages
    PAGES = (
        ("vocabulary", "/vocabulary", "#app-main-content"),
        ("writing", "/writing", "#app-main-content"),
        ("notebook", "/notebook", "[data-notebook]"),
        ("checklist", "/checklist", "#app-main-content"),
        ("calendar", "/history?calendar=month", "#app-main-content"),
        ("history", "/history", ".history-page"),
        ("coach", "/coach", "#app-main-content"),
    )

    def other_pages(self):
        tablet = self.tablet
        for name, route, selector in self.PAGES:
            before = len(tablet.console_errors)
            self.route(tablet, route, selector)
            time.sleep(1)
            if name in ("vocabulary", "history"):
                self.both_orientations(tablet, name)
            else:
                tablet.shot(f"{name}-landscape")
            if name == "history":
                self.route(tablet, "/history?section=expressions", ".history-page")
                require(tablet.page.locator('[data-history-section="expressions"]').count() == 0
                        and tablet.page.locator('[data-history-section="records"][aria-current="page"]').count() == 1,
                        "the tablet must hide expression records and fall back to practice records")
            fresh = tablet.console_errors[before:]
            self.notes.setdefault("pageErrors", {})[name] = fresh
            self.pass_(f"page.{name}", f"console errors: {len(fresh)}")

    def writing_draft(self):
        """Typed while the page is still reading its draft: saved once the read finishes.

        The host's answer to writing_get_draft is held back so the window is wide
        and the same on every transport; text is typed inside it.  A second visit, with a
        stored draft behind the recover banner, must keep that draft untouched.
        """
        tablet = self.tablet
        page = tablet.page
        saved, seen, held = [], [], []
        page.on("request", lambda r: seen.append((r.post_data or "")[:60]) if r.url.endswith("/__lan/invoke") else None)
        page.on("request", lambda r: saved.append(json.loads(r.post_data or "{}"))
                if r.url.endswith("/__lan/invoke") and '"writing_save_draft"' in (r.post_data or "") else None)

        def hold_draft_read(route):
            if '"writing_get_draft"' in (route.request.post_data or ""):
                held.append(route)
            else:
                route.continue_()
        page.route("**/__lan/invoke", hold_draft_read)
        page.evaluate("(h) => { location.hash = h }", "/writing")
        page.wait_for_selector(".essay-input", timeout=30000)
        deadline = time.time() + 15
        while time.time() < deadline and not held:
            page.wait_for_timeout(100)  # lets Playwright deliver the request events
        require(held, "the writing page never asked for its draft")
        essay = "Tablets are useful for study because they are portable."
        page.locator(".topic-input").fill("Some people think tablets help study. Discuss.", timeout=5000)
        page.locator(".essay-input").fill(essay, timeout=5000)
        require(page.locator(".essay-input").input_value() == essay, "the editor did not accept text while the draft was being read")
        # the button cannot save yet, so it must not look pressable
        require(page.get_by_text("保存草稿").is_disabled(), "保存草稿 is enabled before the stored draft was read")
        page.wait_for_timeout(1200)
        require(not saved, f"a draft was written before the stored one was read: {saved}")
        for route in held:
            route.continue_()
        page.unroute("**/__lan/invoke")
        deadline = time.time() + 15
        while time.time() < deadline and not saved:
            page.wait_for_timeout(300)
        if not saved:
            tablet.shot("debug-writing")
        require(saved, f"text typed before the draft read finished was never saved; saw {seen}")
        page.get_by_text("保存草稿").tap(timeout=5000)
        attempt = saved[-1]["args"]["cmd"]["attemptId"]
        page.wait_for_timeout(1000)
        draft = page.evaluate("(a) => window.__TAURI_INTERNALS__.invoke('writing_get_draft', {attemptId: a})", attempt)
        require((draft.get("data") or {}).get("contentText") == essay, f"saved writing draft does not match: {draft}")
        self.pass_("writingDraftSaved", attempt)
        self.writing_early_text_keeps_stored_draft(attempt, essay)

    def writing_early_text_keeps_stored_draft(self, attempt: str, stored: str):
        """Typed before the read finishes, with an older draft stored: that draft stays until the learner chooses."""
        page = self.tablet.page
        held, writes = [], []
        page.on("request", lambda r: writes.append(1)
                if r.url.endswith("/__lan/invoke") and '"writing_save_draft"' in (r.post_data or "") else None)

        def hold_draft_read(route):
            if '"writing_get_draft"' in (route.request.post_data or ""):
                held.append(route)
            else:
                route.continue_()
        page.route("**/__lan/invoke", hold_draft_read)
        page.evaluate("(h) => { location.hash = h }", "/")
        page.wait_for_selector("[data-practice-reading-home]", timeout=30000)
        page.evaluate("(h) => { location.hash = h }", "/writing")
        page.wait_for_selector(".essay-input", timeout=30000)
        deadline = time.time() + 15
        while time.time() < deadline and not held:
            page.wait_for_timeout(100)
        require(held, "the writing page never asked for its draft the second time")
        newer = "Typed while the stored draft was still being read."
        page.locator(".essay-input").fill(newer, timeout=5000)
        for route in held:
            route.continue_()
        page.unroute("**/__lan/invoke")
        page.wait_for_selector(".draft-notification", timeout=15000)
        page.wait_for_timeout(2000)
        require(not writes, "the stored draft was overwritten before the learner chose recover or discard")
        reply = page.evaluate("(a) => window.__TAURI_INTERNALS__.invoke('writing_get_draft', {attemptId: a})", attempt)
        require((reply.get("data") or {}).get("contentText") == stored, f"stored draft changed behind the banner: {reply}")
        page.locator(".draft-banner__actions .btn-secondary").tap(timeout=5000)
        page.locator(".draft-notification").wait_for(state="detached", timeout=10000)
        require(page.locator(".essay-input").input_value() == stored, "recover did not restore the stored draft")
        self.pass_("writingStoredDraftProtected", "older draft untouched behind the banner, recovered on request")

    # -- g. absent entries
    def absent_entries(self):
        page = self.tablet.page
        self.route(self.tablet, "/", "[data-practice-reading-home]")
        links = page.evaluate("() => Array.from(document.querySelectorAll('a')).map(a => a.getAttribute('href') + '|' + a.textContent.trim())")
        require(not any("settings" in link for link in links), f"settings link on the tablet: {links}")
        page.evaluate("location.hash = '#/settings'")
        time.sleep(1.5)
        require("settings" not in page.url, f"tablet reached settings: {page.url}")
        text = page.inner_text("body")
        require("爱听写" not in text and "idictation" not in page.url, "idictation visible on the tablet")
        self.route(self.tablet, "/?view=browse", ".reading-card__cta")
        labels = page.evaluate("() => document.body.innerText")
        require("爱听写" not in labels, "idictation source filter visible on the tablet reading library")
        self.pass_("settingsAndIdictationAbsent")

    # -- h. take back
    def takeover_back(self):
        tablet = self.tablet
        page = tablet.page
        self.take_back_via_overlay = True
        self.take_back()
        page.wait_for_function("document.body.innerText.includes('电脑端已收回控制')", timeout=20000)
        tablet.shot("tablet-revoked")
        status = page.evaluate("""() => fetch('/__lan/invoke', {method: 'POST', headers: {'Content-Type': 'application/json'},
          body: JSON.stringify({cmd: 'list_history', args: {}})}).then(r => r.status)""")
        require(status == 401, f"invoke after take-back returned {status}")
        # the desktop shows the tablet's submission
        self.desktop.goto("#/history")
        self.desktop.page.wait_for_selector(".history-page", timeout=30000)
        time.sleep(2)
        listing = self.desktop.invoke("list_history", {})
        body = self.desktop.page.inner_text("body")
        require("Brief History" in body or "p1-medium-63" in body or "Food" in body,
                f"desktop history does not show the tablet's submission: {body[:400]}")
        self.pass_("takeBack", "tablet notice shown, invoke 401, desktop history lists the tablet attempt")

    # -- i. off
    def turn_off(self):
        d = self.desktop
        d.goto("#/settings")
        d.page.wait_for_selector("#lan-switch", timeout=30000)
        d.page.locator("#lan-switch").click()
        deadline = time.time() + 15
        while time.time() < deadline and port_listening("127.0.0.1", PORT):
            time.sleep(0.3)
        require(not port_listening("127.0.0.1", PORT), "port still listening after switching off")
        d.goto("#/")
        d.page.wait_for_selector("[data-practice-reading-home]", timeout=30000)
        self.pass_("turnOff", "port released, desktop home renders")

    # -- j. hostile HTTP
    def hostile(self):
        d = self.desktop
        reply = d.invoke("lan_start")
        require(reply["ok"], f"restart failed: {reply}")
        self.base = f"http://127.0.0.1:{self.status()['port']}"
        status, headers, _ = raw_http(self.base, "POST", "/__lan/pair", body={"secret": self.code()})
        require(status == 200, f"raw pairing failed: {status}")
        cookie = {k.lower(): v for k, v in headers.items()}.get("set-cookie", "").split(";")[0]
        require(cookie, "no session cookie")

        def call(cmd, args=None):
            code, _, text = raw_http(self.base, "POST", "/__lan/invoke", body={"cmd": cmd, "args": args or {}}, cookie=cookie)
            return code, parse_invoke(text)

        refused = {}
        for cmd, args in (
            ("ai_upsert_config", {"cmd": {"id": "x", "provider": "openai"}}),
            ("device_sync", {"action": "status"}),
            ("storage_usage_get", {}),
            ("storage_cleanup", {"scope": "wal", "confirmed": False}),
            ("storage_compact", {"confirmed": False}),
            ("history_issue_clear_token", {"cmd": {"activity": "writing"}}),
            ("clear_history", {}),
            ("lan_stop", {}),
            ("lan_start", {}),
            ("lan_resolve_pair", {"requestId": "expired", "approved": True}),
            ("plugin:window|close", {"label": "main"}),
            ("list_settings", {}),
            ("list_settings", {"namespace": "ai-credentials"}),
            ("upsert_setting", {"cmd": {"namespace": "app", "key": "anything", "value": "1"}}),
        ):
            code, body = call(cmd, args)
            ok = code == 200 and body.get("ok") is False and (body.get("error") or {}).get("code") == "lan.forbidden"
            require(ok, f"{cmd} was not refused: {code} {body}")
            refused[cmd + ("" if not args else ":" + json.dumps(args, sort_keys=True)[:40])] = "lan.forbidden"
        self.notes["refused"] = refused
        require(self.status()["running"], "lan_stop over HTTP stopped the server")
        # one allowed command still works with the same session
        code, body = call("list_settings", {"namespace": "frontend-preferences"})
        require(code == 200 and body.get("ok") is True, f"allowed list_settings failed: {code} {body}")
        host_header = raw_socket_http("127.0.0.1", self.status()["port"],
                                      "GET /pair HTTP/1.1\r\nHost: evil.example.com\r\nConnection: close\r\n\r\n")
        require(host_header.startswith("HTTP/1.1 400"), f"bad Host not rejected: {host_header[:60]!r}")
        code, _, text = raw_http(self.base, "POST", "/__lan/invoke", body={"cmd": "list_history", "args": {}},
                                 headers={"Origin": "http://evil.example.com"}, cookie=cookie)
        require(code == 403, f"foreign Origin not rejected: {code} {text[:80]}")
        code, _, _ = raw_http(self.base, "POST", "/__lan/invoke", body={"cmd": "list_history", "args": {}})
        require(code == 401, f"invoke without session: {code}")
        self.pass_("hostileHttp", f"{len(refused)} commands refused, bad Host 400, foreign Origin 403, no session 401")
        d.invoke("lan_stop")

    # -- run
    def run(self):
        before = real_appdata_snapshot()
        self.desktop.start()
        self.browser = self.pw.chromium.launch()
        try:
            self.feature_off_then_on()
            self.pairing()
            self.reading()
            self.listening()
            self.other_pages()
            self.writing_draft()
            self.absent_entries()
            self.takeover_back()
            self.turn_off()
            self.hostile()
            refused = [item for item in self.tablet.forbidden if item[2] == "lan.forbidden"]
            require(not refused, f"the tablet UI called commands the host refuses (gate the page or report an allowlist candidate): {refused}")
            self.pass_("noForbiddenFromUi")
            require(real_appdata_snapshot() == before, "the user's real app data changed during the run")
            self.pass_("realDataUntouched")
        finally:
            tablet = self.tablet
            if tablet:
                report = {
                    "checks": self.checks, "notes": self.notes,
                    "tabletConsoleErrors": tablet.console_errors,
                    "tabletFailedRequests": tablet.failed,
                    "forbidden": sorted(set(tablet.forbidden)),
                    "desktopConsoleErrors": self.desktop.errors,
                }
                REPORTS.mkdir(parents=True, exist_ok=True)
                (REPORTS / "lan-tablet-flow-report.json").write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
                log("report: " + json.dumps({k: report[k] for k in ("forbidden", "tabletConsoleErrors", "tabletFailedRequests")}, ensure_ascii=False))

    def close(self):
        if self.tablet:
            try:
                self.tablet.close()
            except Exception:
                pass
        if self.browser:
            self.browser.close()
        self.desktop.stop()


def real_appdata_snapshot():
    """Newest mtime and file count of the user's real data folder (read-only stat)."""
    root = Path(os.environ.get("APPDATA", "")) / "IELTS EVO"
    if not root.exists():
        return None
    files = [p for p in root.rglob("*") if p.is_file()]
    return len(files), max((p.stat().st_mtime_ns for p in files), default=0)


def main() -> int:
    if not APP.is_file():
        print(f"missing release binary: {APP}", file=sys.stderr)
        return 2
    if running_app_pids():
        print("an IELTS EVO process is already running (probably yours); close it first. Nothing was started.", file=sys.stderr)
        return 2
    if port_listening("127.0.0.1", PORT):
        print(f"port {PORT} is in use by something else; stop it first.", file=sys.stderr)
        return 2
    from playwright.sync_api import sync_playwright
    with sync_playwright() as pw:
        flow = Flow(pw)
        try:
            flow.run()
        except Exception as error:
            import traceback
            log(f"FAIL {type(error).__name__}: {str(error)[:600]}\n{''.join(traceback.format_exc().splitlines(True)[-6:])}")
            return 1
        finally:
            flow.close()
    log("all checks passed: " + ", ".join(flow.checks))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
