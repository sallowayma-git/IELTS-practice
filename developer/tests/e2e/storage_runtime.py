"""Measure the current Windows release binary using an isolated installation."""
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.request

import psutil
from playwright.sync_api import sync_playwright

from packaged_tauri_flow import ROOT, stage_test_runtime


def memory(root):
    rows = []
    for process in [root, *root.children(recursive=True)]:
        try:
            info = process.memory_full_info()
            rows.append(dict(name=process.name(), uss=info.uss, rss=info.rss))
        except psutil.NoSuchProcess:
            continue
    return dict(processes=rows, totalUss=sum(row['uss'] for row in rows))


def measure(app, profile, browser):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    env = dict(os.environ, APPDATA=profile, LOCALAPPDATA=profile,
               WEBVIEW2_USER_DATA_FOLDER=str(Path(profile) / 'webview'),
               WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f'--remote-debugging-port={port}')
    startup = subprocess.STARTUPINFO()
    startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
    startup.wShowWindow = 0
    launch = subprocess.Popen([str(app)], cwd=app.parent, env=env, startupinfo=startup)
    root = psutil.Process(launch.pid)
    try:
        url = f'http://127.0.0.1:{port}'
        for _ in range(80):
            if launch.poll() is not None:
                raise RuntimeError('Test host exited early. Run separately from other IELTS EVO sessions.')
            try:
                with urllib.request.urlopen(url + '/json/version', timeout=.5):
                    break
            except OSError:
                time.sleep(.2)
        client = browser.chromium.connect_over_cdp(url, timeout=5000)
        page = client.contexts[0].pages[0]
        page.wait_for_function("!!window.__TAURI_INTERNALS__ && !!document.querySelector('#app')")
        time.sleep(4)
        report = dict(exe=app.stat().st_size, idle=memory(root))
        report['draftMs'] = page.evaluate('''async () => {
          const cmd = {attemptId:'timing',assetId:'p1-high-01',answers:{q1:'TRUE',q2:'A'},
                       markedQuestions:[],questionTimeline:[],idempotencyKey:'timing'}
          const times = []
          for (let i=0; i<1050; ++i) {
            const start = performance.now()
            const result = await window.__TAURI_INTERNALS__.invoke('reading_save_draft', {cmd})
            if (!result.ok) throw Error(JSON.stringify(result.error))
            if (i>=50) times.push(performance.now()-start)
          }
          times.sort((a,b) => a-b)
          return {p50:times[499],p95:times[949],p99:times[989]}
        }''')
        report['after'] = memory(root)
        report['dbFiles'] = {f.name: f.stat().st_size for f in Path(profile).rglob('*.db*')
                             if f.is_file() and 'webview' not in f.parts}
        skip = page.locator('[data-tour-skip]')
        if skip.is_visible():
            skip.click(timeout=5000)
        page.evaluate("location.hash = '#/settings'")
        card = page.locator('[data-storage-usage]')
        card.locator('.setting-row__control button').click(timeout=10000)
        card.locator('.setting-row__copy > span').nth(7).wait_for(timeout=5000)
        report['storageCard'] = card.inner_text()
        if card.locator('.inline-message-error, .btn-link').count():
            raise AssertionError('Fresh profile should report usage without offering compaction')
        client.close()
        return report
    finally:
        if launch.poll() is None:
            children = root.children(recursive=True)
            launch.terminate()
            launch.wait(5)
            _, alive = psutil.wait_procs(children, timeout=5)
            for child in alive:
                if child.is_running():
                    child.kill()
            psutil.wait_procs(alive, timeout=5)


if __name__ == '__main__':
    if any(p.info['name'] == 'ielts-evo-tauri.exe' for p in psutil.process_iter(['name'])):
        raise SystemExit('Run separately from other IELTS EVO sessions.')
    stage, exe, _ = stage_test_runtime(ROOT / 'target/release/ielts-evo-tauri.exe')
    with stage, tempfile.TemporaryDirectory() as profile, sync_playwright() as pw:
        print(json.dumps(measure(exe, profile, pw), indent=2))
