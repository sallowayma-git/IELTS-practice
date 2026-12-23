"""Exercise progress, persistent flags and next reading through the Vite/Tauri bridge."""
import copy
import json
import os
import re
from pathlib import Path

from playwright.sync_api import expect, sync_playwright
from exam_freeze_visual_check import serve
from reading_unified_review_check import MOCK, PAYLOADS, calls

FIRST = 'p1-high-01'
SECOND = 'p1-low-11'
REMOTE_CARD = 'jiufen:reading:remote-fixture'
REMOTE_NATIVE = 'jiufen-native-queue-test'
BOUND = 'p1-medium-63'
ONLINE_ONLY = 'p1-high-230'
TITLE_ONLY = 'p1-medium-57'
PACK = Path(__file__).resolve().parents[3] / 'assets/resource-pack/reading/payloads'

LIBRARY_MOCK = r"""
    const seededProgress = {
      'p1-high-01': {assetId: 'p1-high-01', attemptCount: 2, averageDurationMs: 65000,
        timedAttemptCount: 2, totalDurationMs: 130000, isFavorite: false, isManuallyDone: false},
      'p1-medium-63': {assetId: 'p1-medium-63', attemptCount: 1, averageDurationMs: 30000,
        timedAttemptCount: 1, totalDurationMs: 30000, isFavorite: false, isManuallyDone: false},
      'jiufen:reading:2017137445860642818': {assetId: 'jiufen:reading:2017137445860642818',
        attemptCount: 3, averageDurationMs: 90000, timedAttemptCount: 2, totalDurationMs: 180000,
        isFavorite: true, isManuallyDone: true},
      'jiufen:reading:2028322598247038978': {assetId: 'jiufen:reading:2028322598247038978',
        attemptCount: 1, averageDurationMs: null, timedAttemptCount: 0, totalDurationMs: 0},
      'jiufen:reading:loose-title': {assetId: 'jiufen:reading:loose-title', attemptCount: 8,
        averageDurationMs: 10000, timedAttemptCount: 8, totalDurationMs: 80000}
    };
    if (command === 'practice_library_progress') {
      return {ok: true, data: Object.values(read('reading-library-progress', seededProgress))};
    }
    if (command === 'practice_library_update_flags') {
      const {assetId, isFavorite, isManuallyDone} = args.cmd;
      const progress = read('reading-library-progress', seededProgress);
      const row = {...(progress[assetId] || {assetId, attemptCount: 0, averageDurationMs: null,
        timedAttemptCount: 0, totalDurationMs: 0,
        isFavorite: false, isManuallyDone: false})};
      if (isFavorite !== undefined) row.isFavorite = isFavorite;
      if (isManuallyDone !== undefined) row.isManuallyDone = isManuallyDone;
      write('reading-library-progress', {...progress, [assetId]: row});
      return {ok: true, data: {isFavorite: row.isFavorite, isManuallyDone: row.isManuallyDone}};
    }
    if (command === 'jiufen_restore' || command === 'jiufen_is_connected') return true;
    if (command === 'jiufen_draft_assets') return [];
    if (command === 'jiufen_library') return {items: [
      {id: 'remote-fixture', title: 'C Atlas Jiufen continuation', albums: []},
      {id: '2017137445860642818', title: 'D Bound card', albums: []},
      {id: '2028322598247038978', title: 'E Online practice only', albums: []},
      {id: 'loose-title', title: 'F Title match only', albums: [{id: 'reading', title: 'Z家阅读'}]}
    ].map(row => ({...row, channel: 'reading', parts: ['P1'], available: true})), warning: null};
    if (command === 'jiufen_open_unit') return 'jiufen-native-queue-test';
    if (command === 'jiufen_asset_payload') return {asset: {...asset('p1-high-01'),
      id: args.assetId, title: 'C Atlas Jiufen continuation'}, payload: payloads['p1-high-01']};
    if (command === 'endless_list_active' || command === 'online_suite_list') return {ok: true, data: []};
    if (command === 'reading_list_assets') {
      if (read('reading-library-list-failed', false)) return {ok: false, error: {message: 'Index unavailable'}};
      return {ok: true, data: Object.keys(payloads).filter(id => id !== read('reading-library-removed', null))
        .map(id => ({...asset(id), sourceKind: 'builtin'}))};
    }
    let data = null;
"""


def check(browser, base):
    payloads = copy.deepcopy({asset_id: PAYLOADS[asset_id] for asset_id in (FIRST, SECOND)})
    payloads[BOUND] = json.loads((PACK / f'{BOUND}.json').read_bytes())
    payloads[ONLINE_ONLY] = json.loads((PACK / f'{ONLINE_ONLY}.json').read_bytes())
    payloads[TITLE_ONLY] = copy.deepcopy(PAYLOADS[TITLE_ONLY])
    payloads[FIRST]['meta']['title'] = 'A Atlas baseline'
    payloads[SECOND]['meta']['title'] = 'B Atlas continuation'
    payloads[BOUND]['meta']['title'] = 'D Bound card'
    payloads[ONLINE_ONLY]['meta']['title'] = 'E Online practice only'
    payloads[TITLE_ONLY]['meta']['title'] = 'F Title match only'
    page = browser.new_page(viewport={'width': 1440, 'height': 960})
    page.on('pageerror', lambda error: print(f'Page error: {error}'))
    page.on('console', lambda message: print(f'Console {message.type}: {message.text}')
            if message.type in ('error', 'warning') else None)
    page.add_init_script(MOCK.replace('    let data = null;', LIBRARY_MOCK).replace('__FIXTURE__',
                         json.dumps({'payloads': payloads, 'initialDraft': None}, ensure_ascii=False)))
    page.goto(f'{base}/#/?view=browse')
    first, second, remote = [page.locator(f'[data-reading-asset-id="{asset_id}"]')
                             for asset_id in (FIRST, SECOND, REMOTE_CARD)]
    bound, online_only, title_only = [page.locator(f'[data-reading-asset-id="{asset_id}"]')
                                       for asset_id in (BOUND, ONLINE_ONLY, TITLE_ONLY)]
    expect(first.locator('[data-reading-attempt-count] strong')).to_have_text('2')
    expect(first.locator('[data-reading-average-duration] strong')).to_have_text('1:05')
    expect(second.locator('[data-reading-average-duration] strong')).to_have_text('—')
    expect(remote).to_be_visible()
    expect(bound.locator('[data-reading-attempt-count] strong')).to_have_text('4')
    expect(bound.locator('[data-reading-average-duration] strong')).to_have_text('1:10')
    expect(bound.locator('[data-reading-favorite]')).to_have_attribute('aria-pressed', 'false')
    expect(bound.locator('[data-reading-manually-done]')).to_have_attribute('aria-pressed', 'false')
    expect(online_only.locator('[data-reading-attempt-count] strong')).to_have_text('1')
    expect(online_only.locator('[data-reading-average-duration] strong')).to_have_text('—')
    expect(title_only.locator('[data-reading-attempt-count] strong')).to_have_text('0')
    same_title_remote = page.locator('[data-reading-asset-id="jiufen:reading:loose-title"]')
    expect(same_title_remote.locator('[data-reading-attempt-count] strong')).to_have_text('8')
    first.locator('[data-reading-favorite]').click()
    completion_dot = second.locator('[data-reading-manually-done]')
    expect(completion_dot).to_have_attribute('data-accuracy-band', 'none')
    completion_dot.click()
    expect(completion_dot).to_have_attribute('data-accuracy-band', 'manual')
    bound.locator('[data-reading-favorite]').click()
    expect(bound.locator('[data-reading-favorite]')).to_have_attribute('aria-pressed', 'true')
    bound.locator('[data-reading-favorite]').click()
    expect(bound.locator('[data-reading-favorite]')).to_have_attribute('aria-pressed', 'false')
    expect(bound.locator('[data-reading-attempt-count] strong')).to_have_text('4')
    expect(first.locator('[data-reading-favorite]')).to_have_attribute('aria-pressed', 'true')
    expect(second.locator('[data-reading-manually-done]')).to_have_attribute('aria-pressed', 'true')
    assert calls(page, 'practice_library_update_flags') == [
        {'cmd': {'activity': 'reading', 'assetId': FIRST, 'isFavorite': True}},
        {'cmd': {'activity': 'reading', 'assetId': SECOND, 'isManuallyDone': True}},
        {'cmd': {'activity': 'reading', 'assetId': BOUND, 'isFavorite': True}},
        {'cmd': {'activity': 'reading', 'assetId': BOUND, 'isFavorite': False}},
    ]

    page.reload()
    expect(first.locator('[data-reading-favorite]')).to_have_attribute('aria-pressed', 'true')
    expect(second.locator('[data-reading-manually-done]')).to_have_attribute('aria-pressed', 'true')
    page.locator('[data-reading-favorite-filter]').click()
    expect(first).to_be_visible()
    expect(second).to_have_count(0)
    expect(bound).to_have_count(0)
    page.locator('[data-reading-favorite-filter]').click()
    completion = page.locator('[data-reading-completion-filter]')
    completion.select_option('done')
    expect(first).to_be_visible()
    expect(second).to_be_visible()
    expect(remote).to_have_count(0)
    expect(online_only).to_be_visible()
    expect(title_only).to_have_count(0)
    expect(same_title_remote).to_be_visible()
    completion.select_option('new')
    expect(first).to_have_count(0)
    expect(second).to_have_count(0)
    expect(remote).to_be_visible()
    expect(online_only).to_have_count(0)
    expect(title_only).to_be_visible()
    expect(same_title_remote).to_have_count(0)
    completion.select_option('all')

    first.locator('[data-action=start]').click()
    expect(page).to_have_url(re.compile(fr'/reading/{FIRST}\?practiceQueue='))
    expect(page.locator('[data-next-reading-library]')).to_have_count(0)
    page.locator('#submit-btn').click()
    expect(page).to_have_url(re.compile(fr'/reading/{FIRST}/review/[^?]+\?practiceQueue='))
    first_review_url = page.url
    next_reading = page.locator('[data-next-reading-library]')
    next_reading.click()
    expect(page).to_have_url(re.compile(fr'/reading/{SECOND}\?practiceQueue='))
    expect(next_reading).to_have_count(0)
    page.locator('#submit-btn').click()
    expect(page).to_have_url(re.compile(fr'/reading/{SECOND}/review/[^?]+\?practiceQueue='))
    page.reload()
    expect(page.locator('#results')).to_be_visible()
    assert calls(page, 'jiufen_open_unit') == []
    next_reading.click()
    expect(page).to_have_url(re.compile(fr'/reading/{REMOTE_NATIVE}\?practiceQueue='))
    expect(page.locator('#question-groups .unified-group').first).to_be_visible()
    assert calls(page, 'jiufen_open_unit') == [{'unitId': 'remote-fixture', 'channel': 'reading'}]
    assert calls(page, 'jiufen_asset_payload') == [{'assetId': REMOTE_NATIVE}]
    expect(page.locator('[data-zyz-version-notice]')).to_have_count(0)

    page.goto(first_review_url)
    expect(page.locator('#results')).to_be_visible()
    page.evaluate('''assetId => {
      window.__reviewCalls = [];
      localStorage.setItem('reading-library-removed', JSON.stringify(assetId));
      localStorage.setItem('reading-library-list-failed', 'true');
    }''', SECOND)
    next_reading.click()
    expect(page.get_by_role('alert').filter(has_text='暂时无法打开下一篇，请重试。')).to_be_visible()
    expect(page).to_have_url(first_review_url)
    assert calls(page, 'jiufen_open_unit') == []
    page.evaluate("localStorage.removeItem('reading-library-list-failed')")
    next_reading.click()
    expect(page).to_have_url(re.compile(fr'/reading/{REMOTE_NATIVE}\?practiceQueue='))
    assert calls(page, 'reading_list_assets') == [{}, {}]
    assert calls(page, 'jiufen_open_unit') == [{'unitId': 'remote-fixture', 'channel': 'reading'}]
    assert calls(page, 'reading_get_asset_payload') == []

    imported_attempt = 'zyz-reading:' + 'a' * 64
    page.evaluate('''({id, assetId}) => {
      const records = JSON.parse(localStorage.getItem('submittedAttempts') || '{}');
      records[id] = {attempt: {id, assetId, activity: 'reading', status: 'completed',
        scoreValue: 1 / 13, correctCount: 1, questionCount: 13,
        annotations: [{scope: 'source', kind: 'zyz-import', attemptId: id, assetId,
          anchor: {matchedFingerprint: 'fixture-' + assetId}}],
        answers: [{questionId: 'q1', answer: 'historic answer', isCorrect: false}]}};
      localStorage.setItem('submittedAttempts', JSON.stringify(records));
    }''', {'id': imported_attempt, 'assetId': FIRST})
    page.goto(f'{base}/#/reading/{FIRST}/review/{imported_attempt}')
    expect(page.locator('[data-zyz-version-notice]')).to_have_text('ZYZ 历史题卷版本未核验，当前题面仅供参考。')
    expect(page.locator('#results')).to_be_visible()
    expect(page.locator('#results')).to_contain_text('historic answer')
    assert calls(page, 'reading_submit_attempt') == []
    assert calls(page, 'reading_save_draft') == []
    page.locator('#reset-btn').click()
    expect(page).to_have_url(f'{base}/#/reading/{FIRST}')
    expect(page.locator('[data-zyz-version-notice]')).to_have_count(0)
    page.close()
    print('PASS: verified reading metrics, independent flags, ordered local/Jiufen continuation and ZYZ version notice')


def main():
    base = os.environ.get('READING_LIBRARY_PROGRESS_BASE_URL')
    server = None
    if not base:
        server, base = serve()
    try:
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch()
            try:
                check(browser, base.rstrip('/'))
            finally:
                browser.close()
    finally:
        if server:
            server.terminate()
            server.wait(timeout=5)


if __name__ == '__main__':
    main()
