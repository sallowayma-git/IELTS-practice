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


def check_large_overview(page, db, profile):
    """A read-only preview stays scoped to the selected subject as other records arrive."""
    import sqlite3
    from contextlib import closing
    assert db.is_file() and db.resolve().is_relative_to(Path(profile).resolve())
    insert = """INSERT INTO attempts(schema_version,id,activity,mode,status,started_at,created_at,updated_at)
        VALUES(1,?,?,?,'completed','2026-12-11','2026-12-11','2026-12-11')"""
    with closing(sqlite3.connect(db)) as conn:
        conn.executemany(insert, ((f'test-writing-{i}', 'writing', 'freeform') for i in range(10000)))
        conn.commit()

    def preview():
        result = page.evaluate("""async () => {
            const start = performance.now()
            const response = await window.__TAURI_INTERNALS__.invoke('storage_usage_get')
            if (!response.ok) throw Error(JSON.stringify(response.error))
            const {history, historyVersions} = response.data
            return {ms: performance.now() - start, history, historyVersions}
        }""")
        assert len(result['historyVersions']['writing']) == 64
        return result

    first = preview()
    assert first['history']['all'] == first['history']['writing'] == 10000
    with closing(sqlite3.connect(db)) as conn:
        conn.execute(insert, ('test-reading', 'reading', 'single'))
        conn.commit()
    second = preview()
    assert second['history']['all'] == 10001 and second['history']['reading'] == 1
    for key in ('reading', 'writing', 'listening', 'vocabulary', 'all'):
        changed = first['historyVersions'][key] != second['historyVersions'][key]
        assert changed == (key in ('reading', 'all')), key
    assert len(list(Path(profile).rglob('pre-clear-history-*.db'))) == 1
    return dict(counts=second['history'], previewMs=[first['ms'], second['ms']], writingUnchanged=True)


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
        # Work exclusively inside the temporary application profile. Seed a
        # completed attempt separately from the real draft to test both cases.
        import sqlite3
        from contextlib import closing
        db = Path(profile) / 'IELTS EVO' / 'db' / 'ielts-evo-v2.db'
        assert db.is_file() and db.resolve().is_relative_to(Path(profile).resolve())
        # The learner authorized an empty scope. A record arriving before
        # the next host call must invalidate this single-use token.
        issued = page.evaluate("""async () => {
            const invoke = window.__TAURI_INTERNALS__.invoke
            const usage = await invoke('storage_usage_get')
            return invoke('history_issue_clear_token',
                {cmd:{activity:'writing'}, expectedVersion:usage.data.historyVersions.writing})
        }""")
        assert issued['ok'] and issued['data']['clearableCount'] == 0, issued
        with closing(sqlite3.connect(db)) as conn:
            conn.execute("""INSERT INTO attempts(schema_version,id,activity,mode,status,started_at,content_text,created_at,updated_at)
              VALUES(1,'settings-done','writing','freeform','completed','2026-12-10','test','2026-12-10','2026-12-10')""")
            conn.commit()
        def clear_stale():
            return page.evaluate("""token => window.__TAURI_INTERNALS__.invoke('clear_history',
                {cmd:{activity:'writing',token}})""", issued['data']['token'])
        denied = clear_stale()
        assert not denied['ok'] and denied['error']['code'] == 'history.scope_changed', denied
        replay = clear_stale()
        assert not replay['ok'] and replay['error']['code'] == 'history.clear_token', replay
        assert not list(Path(profile).rglob('pre-clear-history-*.db'))
        report['staleConfirmation'] = [denied['error']['code'], replay['error']['code']]
        page.evaluate("location.hash = '#/settings'")
        page.locator('#settings-reading button').click(timeout=10000)
        summary = page.locator('.library-data-dialog')
        summary.locator('.storage-chart').wait_for(timeout=5000)
        assert summary.locator('[data-section=history] .data-value').inner_text() == '1'
        report['overview'] = summary.inner_text()
        outputs = ROOT / 'developer' / 'tests' / 'e2e' / 'reports'
        outputs.mkdir(parents=True, exist_ok=True)
        page.locator('.library-data-dialog').evaluate('el => Promise.all(el.getAnimations().map(a => a.finished))')
        page.screenshot(animations='disabled', path=outputs / 'settings-packaged-overview.png')
        summary.locator('[data-section=storage]').click()
        card = page.locator('.library-data-dialog [data-storage-usage]')
        card.locator('.storage-chart').wait_for(timeout=5000)
        assert card.locator('.storage-legend li').count() == 4
        report['storageCard'] = card.inner_text()
        page.screenshot(animations='disabled', path=outputs / 'settings-packaged-storage.png')
        if card.locator('.inline-message-error, [data-storage-key=database] button:enabled').count():
            raise AssertionError('Fresh profile should report usage without offering compaction')
        # Confirmed cleanup can touch only this throwaway profile.
        assert (Path(profile) / 'IELTS EVO' / 'db' / 'ielts-evo-v2.db').is_file()
        refused = page.evaluate("""window.__TAURI_INTERNALS__.invoke('storage_cleanup',
            {scope:'wal', confirmed:false})""")
        assert not refused['ok']
        for scope in ['wal', 'snapshots', 'operational']:
            action = card.locator(f'button[data-storage-key={scope}], [data-storage-key={scope}] button')
            if action.is_disabled():
                assert scope != 'operational'
                continue
            action.click()
            page.locator('.dialog-overlay .dialog-actions button').last.click()
            page.locator('.dialog-overlay').wait_for(state='detached', timeout=10000)
            assert not card.locator('.inline-message-error').count()
            card.locator('[role=status]').wait_for(timeout=5000)
            report[scope] = card.locator('[role=status]').inner_text()
        page.locator('.library-data-dialog [data-section=history]').click()
        history = page.locator('.library-data-dialog .danger-zone')
        assert history.locator('.btn-danger-ghost').count() == 5
        assert history.locator('[data-history=reading] .btn-danger-ghost').is_disabled()
        history.locator('[data-history=writing] .btn-danger-ghost').click()
        dialog = page.locator('.dialog-overlay')
        assert dialog.locator('.btn-danger').is_disabled()
        dialog.locator('input').fill(dialog.locator('input').get_attribute('placeholder'))
        # The scope changes while the typed confirmation is open. Keep the
        # count identical and verify that a new confirmation is still required.
        with closing(sqlite3.connect(db)) as conn:
            conn.execute("UPDATE attempts SET id='settings-replaced' WHERE id='settings-done'")
            conn.commit()
        dialog.locator('.btn-danger').click()
        dialog.locator('[role=alert]').wait_for(timeout=5000)
        report['changedWhileConfirming'] = dialog.locator('[role=alert]').inner_text()
        assert '记录有变化' in report['changedWhileConfirming'], report['changedWhileConfirming']
        assert not list(Path(profile).rglob('pre-clear-history-*.db'))
        dialog.locator('.btn-secondary').click()
        history.locator('[data-history=writing] .btn-danger-ghost').click()
        dialog.locator('input').fill(dialog.locator('input').get_attribute('placeholder'))
        dialog.locator('.btn-danger').click()
        history.locator('[role=status]').wait_for(timeout=10000)
        report['history'] = history.locator('[role=status]').inner_text()
        page.locator('.dialog-overlay').wait_for(state='detached')
        assert history.locator('[data-history=all] .btn-danger-ghost').is_disabled()
        page.locator('[data-section=storage]').click()
        assert summary.locator('[data-section=history] .data-value').inner_text() == '0'
        with closing(sqlite3.connect(db.as_uri() + '?mode=ro', uri=True)) as conn:
            remaining_drafts = conn.execute("SELECT count(*) FROM attempts WHERE id='timing' AND status='draft'").fetchone()[0]
            assert remaining_drafts == 1
            assert conn.execute("SELECT count(*) FROM attempts WHERE id='settings-replaced'").fetchone()[0] == 0
        backups = list(Path(profile).rglob('pre-clear-history-*.db'))
        assert len(backups) == 1, backups
        with closing(sqlite3.connect(backups[0].as_uri() + '?mode=ro', uri=True)) as saved:
            assert saved.execute("PRAGMA quick_check").fetchone()[0] == 'ok'
            assert saved.execute("SELECT count(*) FROM attempts WHERE id='settings-replaced'").fetchone()[0] == 1
        report['verifiedClearBackup'] = len(backups)
        report['remainingDrafts'] = remaining_drafts
        report['remainingHistory'] = int(summary.locator('[data-section=history] .data-value').inner_text())
        report['destinations'] = []
        for section, selector, destination, query in [
            ('reading', '[data-part=P2]', '[data-library-part=P2][aria-pressed=true]', 'part=P2'),
            ('writing', '[data-task="2"]', '#topic-filter-type [aria-pressed=true]', 'type=task2'),
            ('history', '[data-history=writing] .btn-secondary', '[data-history-tab=writing][aria-selected=true]', 'activity=writing'),
        ]:
            if report['destinations']:
                page.evaluate("location.hash = '#/settings'")
                page.locator('#settings-reading button').click(timeout=10000)
            summary.locator(f'[data-section={section}]').click()
            page.locator('.library-data-dialog').locator(selector).click()
            page.locator(destination).wait_for(timeout=10000)
            assert query in page.url, page.url
            report['destinations'].append(page.evaluate('location.hash'))
        report['largeOverview'] = check_large_overview(page, db, profile)
        page.evaluate("location.hash = '#/settings'")
        page.locator('[data-appearance-locale="en-US"]').click(timeout=10000)
        page.locator('[data-appearance-locale="en-US"][aria-pressed=true]').wait_for(timeout=5000)
        page.locator('#settings-general [data-settings-open=devices]').click()
        devices = page.locator('.device-sync-dialog')
        assert devices.locator('#device-dialog-title').inner_text() == 'Device sync'
        devices.locator('summary').click()
        assert 'VPN' in devices.inner_text() and '3 backups' in devices.inner_text()
        devices.locator('.settings-detail-close').click()
        page.locator('#settings-reading button').click()
        summary.locator('.storage-chart').wait_for(timeout=5000)
        assert page.locator('.library-data-dialog h3').first.inner_text() == 'Data management'
        assert 'Practice history' in summary.inner_text()
        displayed = summary.locator('[data-section=history] .data-value').inner_text()
        assert ''.join(ch for ch in displayed if ch.isdigit()) == '10001', displayed
        report['englishOverview'] = summary.inner_text()
        page.locator('.library-data-dialog').evaluate('el => Promise.all(el.getAnimations().map(a => a.finished))')
        page.screenshot(animations='disabled', path=outputs / 'settings-packaged-overview-en.png')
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
