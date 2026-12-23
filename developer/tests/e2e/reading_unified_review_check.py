"""Real shipping-payload regressions for unified reading and shared drag behavior."""
import json
import os
import re
from contextlib import contextmanager
from pathlib import Path

from playwright.sync_api import expect, sync_playwright
from exam_freeze_visual_check import serve

ROOT = Path(__file__).resolve().parents[3]
PACK = ROOT / 'assets/resource-pack/reading/payloads'
IDS = ('p1-high-01', 'p1-medium-57', 'p1-low-11', 'p1-low-61', 'p2-medium-217',
       'p2-high-134', 'p2-high-201', 'p3-high-156', 'p3-low-175', 'p3-low-54', 'p3-low-219')
PAYLOADS = {asset_id: json.loads((PACK / f'{asset_id}.json').read_bytes()) for asset_id in IDS}

MOCK = r"""
(() => {
  const {payloads, initialDraft, preferenceFailure} = __FIXTURE__;
  const read = (key, fallback) => JSON.parse(localStorage.getItem(key) || JSON.stringify(fallback));
  const write = (key, value) => localStorage.setItem(key, JSON.stringify(value));
  if (initialDraft && !read('fixture-seeded', false)) {
    write('drafts', {[initialDraft.assetId]: {attempt: initialDraft, timer: initialDraft.timer || null}});
    write('annotations', initialDraft.annotations || []);
    write('fixture-seeded', true);
  }
  window.__reviewCalls = [];
  let idictationSession = null;
  const asset = id => ({id, fingerprint: 'fixture-' + id, title: payloads[id].meta.title, category: payloads[id].meta.category,
    activity: 'reading', schemaVersion: 1, pdfOnly: false, payloadRef: `payloads/${id}.json`});
  const invoke = async (command, args = {}) => {
    window.__reviewCalls.push({command, args: JSON.parse(JSON.stringify(args))});
    let data = null;
    const cmd = args.cmd || {};
    if (command === 'list_settings') {
      const keys = args.keys || [];
      data = preferenceFailure && keys.includes('runified_font_size') ? null : [];
    }
    if (command === 'reading_list_assets') data = Object.keys(payloads).map(asset);
    if (command === 'online_suite_get' && args.suiteId === 'old') {
      const saved = read('archive', {answers: {q5: 'Previous'}, revision: 1});
      const slots = ['p1-medium-57', 'p2-high-201', 'p3-high-156'].map((assetId, index) => {
        const {answerKey, reviewExplanations, ...payload} = payloads[assetId];
        const displayMap = {...payload.questionDisplayMap};
        if (!index) displayMap.q11 = '11–13';
        const slot = {assetId, part: 'P' + (index + 1), provider: index === 2 ? 'jiufen' : 'local',
          fingerprint: assetId, title: asset(assetId).title, payload, displayMap, durationMs: 3000,
          status: ['ready', 'completed', 'submitting'][index], answers: index ? {} : saved.answers};
        if (index === 1) Object.assign(slot, {correct: 1, total: 13, answers: {q7: 'C'},
          review: {answerKey, rows: [{questionId: 'q7', isCorrect: true}]}});
        return slot;
      });
      return {id: 'old', status: 'active', updatedAt: String(saved.revision), slots};
    }
    if (command === 'online_suite_save') {
      const {revision} = read('archive', {revision: 1});
      if (args.suiteId !== 'old' || args.part !== 'P1' || args.expectedUpdatedAt !== String(revision))
        throw new Error('Unexpected archive write');
      write('archive', {answers: args.answers, revision: revision + 1});
      return String(revision + 1);
    }
    if (command === 'idictation_reading_state') {
      return {phase: 'ready', sessionReady: idictationSession === args.assetId};
    }
    if (command === 'idictation_reading_open') {
      if (!payloads[args.assetId]) throw new Error('Unknown reading fixture');
      idictationSession = args.assetId;
      return idictationSession;
    }
    if (command === 'reading_get_asset_payload') data = {asset: asset(args.assetId), payload: payloads[args.assetId]};
    if (command === 'reading_get_open_draft') data = read('drafts', {})[args.assetId] || null;
    if (command === 'reading_save_draft' || command === 'idictation_reading_save') {
      data = {id: cmd.attemptId, assetId: cmd.assetId, status: 'draft',
        answers: Object.entries(cmd.answers).map(([questionId, answer]) => ({questionId, answer}))};
      write('drafts', {...read('drafts', {}), [cmd.assetId]: {attempt: data, timer: cmd.timerSnapshot}});
    }
    if (command === 'reading_submit_attempt' || command === 'idictation_reading_submit') {
      const payload = payloads[cmd.assetId];
      data = {attempt: {id: cmd.attemptId, assetId: cmd.assetId, status: 'completed', durationMs: cmd.durationMs},
        score: {correct: 0, total: payload.questionOrder.length, percentage: 0, accuracy: 0},
        comparisons: payload.questionOrder.map(questionId => ({questionId, userAnswer: cmd.answers[questionId] || '',
          correctAnswer: payload.answerKey[questionId], isCorrect: false, weight: 1, matchMode: 'single'}))};
      write('submittedAttempts', {...read('submittedAttempts', {}), [cmd.attemptId]: {
        submittedAssetFingerprint: asset(cmd.assetId).fingerprint, attempt: {
        ...data.attempt, activity: 'reading', questionCount: payload.questionOrder.length, scoreValue: 0,
        answers: data.comparisons.map(row => ({questionId: row.questionId, answer: row.userAnswer, isCorrect: row.isCorrect}))
      }}});
      const drafts = read('drafts', {}); delete drafts[cmd.assetId]; write('drafts', drafts);
    }
    if (command === 'get_history_detail') data = read('submittedAttempts', {})[args.attemptId] || null;
    // The exam page revalidates passage annotations against the rendered text;
    // an unchanged passage returns the stored rows as-is.
    if (command === 'annotation_list' || command === 'annotation_revalidate') data = read('annotations', []).filter(item =>
      item.assetId === args.assetId && item.attemptId === args.attemptId);
    if (command === 'annotation_upsert') {
      if (window.__pendingHighlight) await window.__pendingHighlight;
      data = {...cmd, id: cmd.id || `note-${crypto.randomUUID()}`};
      write('annotations', [...read('annotations', []).filter(item => item.id !== data.id), data]);
    }
    if (command === 'annotation_delete') {
      write('annotations', read('annotations', []).filter(item => item.id !== args.id)); data = true;
    }
    if (command === 'dictionary_lookup') data = {term: args.term, meaning: '茶'};
    if (command === 'timer_read') {
      const t = args.timer;
      const elapsedSeconds = Math.max(0, Math.floor(((t.running ? args.nowMs : t.pausedAtMs) - t.anchorMs - t.pausedOffsetMs) / 1000));
      data = {elapsedSeconds, shouldAutoSubmit: t.mode === 'countdown' && t.limitSeconds != null && elapsedSeconds >= t.limitSeconds};
    }
    if (command === 'list_history') data = {items: [], total: 0};
    if (command === 'idictation_reading_review') return {};
    if (command.startsWith('idictation_reading_')) return data;
    return {ok: true, data};
  };
  window.__TAURI_INTERNALS__ = {invoke};
  window.__TAURI__ = {core: {invoke}};
})();
"""


def selected(page, name):
    return page.locator(f'input[name="{name}"]:checked').evaluate_all('(nodes) => nodes.map(node => node.value)')


def calls(page, command):
    return page.evaluate('(command) => window.__reviewCalls.filter(call => call.command === command).map(call => call.args)', command)


def wait_save(page, expression):
    page.wait_for_function(f"() => window.__reviewCalls.some(call => call.command === 'reading_save_draft' && ({expression}))")


@contextmanager
def practice(browser, base, asset_id, draft=None, route='reading-unified', payloads=None, preference_failure=False):
    context = browser.new_context(viewport={'width': 1440, 'height': 960})
    page = context.new_page()
    errors, console_errors = [], []
    page.on('pageerror', lambda error: errors.append(error.stack or str(error)))
    page.on('console', lambda msg: console_errors.append(msg.text) if msg.type == 'error' else None)
    fixture = {'payloads': payloads or PAYLOADS, 'initialDraft': draft, 'preferenceFailure': preference_failure}
    try:
        page.add_init_script(MOCK.replace('__FIXTURE__', json.dumps(fixture, ensure_ascii=False)))
        page.goto(f'{base}/#/{route}/{asset_id}')
        page.wait_for_selector('#question-groups .unified-group')
        page.wait_for_timeout(100)
        yield page
        assert not errors, errors
    except Exception:
        print(json.dumps({'pageErrors': errors, 'consoleErrors': console_errors,
                          'calls': page.evaluate('(window.__reviewCalls || []).slice(-15)'),
                          'checked': page.locator('input:checked').evaluate_all('(nodes) => nodes.map(n => [n.name,n.value])')}, ensure_ascii=False))
        raise
    finally:
        context.close()


def check_dictionary_by_phase(browser, base):
    with practice(browser, base, 'p1-high-01', route='reading') as page:
        select_tea = """heading => {
            const node = heading.firstChild;
            const range = document.createRange();
            const start = node.textContent.indexOf('Tea');
            range.setStart(node, start);
            range.setEnd(node, start + 3);
            window.getSelection().removeAllRanges();
            window.getSelection().addRange(range);
        }"""
        title = page.locator('#left h3').filter(has_text='A Brief History of Tea').first
        lookup = page.locator('#selbar [data-role=lookup]')
        bubble = page.locator('#review-highlight-dictionary-bubble')

        title.evaluate(select_tea)
        expect(page.locator('#selbar')).to_be_visible()
        expect(lookup).to_have_count(0)
        expect(page.locator('#selbar [data-role=note]')).to_be_visible()
        page.locator('#selbar [data-role=highlight]').click()
        title.locator('.hl').click()
        expect(bubble).to_have_count(0)
        assert calls(page, 'dictionary_lookup') == []

        page.locator('#notes-drawer-btn').click()
        page.locator('#reading-note-drawer .reading-note-outline-add').click()
        expect(page.get_by_role('textbox', name='Note body')).to_be_visible()
        page.evaluate("""() => {
          const editor = document.querySelector('#reading-note-editor textarea');
          editor.value = 'Last edit before submitting';
          editor.dispatchEvent(new Event('input', { bubbles: true }));
          document.querySelector('#submit-btn').click();
        }""")
        expect(page).to_have_url(re.compile(r'/reading/p1-high-01/review/[^/?]+$'))
        attempt_id = calls(page, 'reading_submit_attempt')[-1]['cmd']['attemptId']
        expect(page).to_have_url(f'{base}/#/reading/p1-high-01/review/{attempt_id}')
        expect(page.locator('#results')).to_be_visible()
        wrong_dropzones = page.locator('[data-practice-reading-page] :is(.paragraph-dropzone,.match-dropzone).wrong')
        expect(wrong_dropzones).to_have_count(13)
        assert any(call['cmd'].get('noteText') == 'Last edit before submitting' and call['cmd']['attemptId'] is None
                   for call in calls(page, 'annotation_upsert'))
        title.locator('.hl').click()
        expect(bubble).to_be_visible()
        page.wait_for_function("() => window.__reviewCalls.some(call => call.command === 'dictionary_lookup')")
        assert calls(page, 'dictionary_lookup') == [{'term': 'Tea'}]

        page.locator('#reset-btn').click()
        expect(page).to_have_url(f'{base}/#/reading/p1-high-01')
        expect(page.locator('#question-groups .match-dropzone')).to_have_count(5)
        expect(wrong_dropzones).to_have_count(0)
        expect(bubble).to_have_count(0)
        title.evaluate(select_tea)
        expect(page.locator('#selbar [data-role=highlight]')).to_be_visible()
        expect(lookup).to_have_count(0)
        assert calls(page, 'dictionary_lookup') == [{'term': 'Tea'}]

        page.goto(f'{base}/#/reading/p1-high-01/review/{attempt_id}?question=q9')
        expect(page.locator('.q-column[data-question-id=q9] .q-item.active')).to_be_visible()
        expect(wrong_dropzones).to_have_count(13)
        assert len(calls(page, 'reading_submit_attempt')) == 1

        page.locator('#notes-drawer-btn').click()
        page.locator('#reading-note-drawer .reading-note-outline-add').click()
        expect(page.get_by_role('textbox', name='Note body')).to_be_visible()
        page.evaluate("""() => {
          const editor = document.querySelector('#reading-note-editor textarea');
          editor.value = 'Last edit before changing passages';
          editor.dispatchEvent(new Event('input', { bubbles: true }));
          window.location.hash = '#/reading/p1-low-11';
        }""")
        page.wait_for_function("() => window.__reviewCalls.some(call => call.command === 'reading_get_asset_payload' && call.args.assetId === 'p1-low-11')")
        assert [call['cmd']['assetId'] for call in calls(page, 'annotation_upsert')
                if call['cmd'].get('noteText') == 'Last edit before changing passages'] == ['p1-high-01']
    print('PASS: single reading enters review, redo reopens practice, and pending notes survive submit and passage change')


def check_highlight_replay(browser, base):
    payloads = json.loads(json.dumps(PAYLOADS))
    payloads['p1-high-01']['passage']['blocks'][0]['html'] += (
        '<p id="highlight-fixture">Crane and then Crane, <em>takes flight</em> today.</p>'
    )
    with practice(browser, base, 'p1-high-01', route='reading', payloads=payloads) as page:
        paragraph = page.locator('#highlight-fixture')
        paragraph.evaluate("node => node.scrollIntoView({ block: 'center' })")
        marks = paragraph.locator('.hl')
        select_repeat = """paragraph => {
            const text = paragraph.textContent;
            const start = text.lastIndexOf('Crane');
            const end = text.indexOf(' flight');
            const walker = document.createTreeWalker(paragraph, NodeFilter.SHOW_TEXT);
            const range = document.createRange();
            let offset = 0;
            let startSet = false;
            while (walker.nextNode()) {
                const node = walker.currentNode;
                const next = offset + node.data.length;
                if (!startSet && start >= offset && start < next) {
                    range.setStart(node, start - offset);
                    startSet = true;
                }
                if (startSet && end > offset && end <= next) {
                    range.setEnd(node, end - offset);
                    break;
                }
                offset = next;
            }
            window.getSelection().removeAllRanges();
            window.getSelection().addRange(range);
            const rect = range.getBoundingClientRect();
            return !paragraph.dispatchEvent(new MouseEvent('contextmenu', {
                bubbles: true, cancelable: true, clientX: rect.left, clientY: rect.top
            }));
        }"""
        assert paragraph.evaluate(select_repeat), 'right-click should open practice marking on a valid selection'
        highlight = page.locator('#selbar [data-role=highlight]')
        highlight.click()
        expect(marks).to_have_count(2)
        assert marks.evaluate_all('nodes => nodes.every(node => node.tabIndex === -1 && !node.hasAttribute("aria-label"))')
        assert paragraph.evaluate(select_repeat)
        highlight.click()
        expect(marks).to_have_count(2)
        expect(paragraph.locator('.hl .hl')).to_have_count(0)
        assert paragraph.text_content() == 'Crane and then Crane, takes flight today.'

        page.locator('#submit-btn').click()
        expect(page).to_have_url(re.compile(r'/reading/p1-high-01/review/[^/?]+$'))
        expect(marks).to_have_count(2)
        page.reload()
        expect(marks).to_have_count(2)
        expect(paragraph.locator('em .hl')).to_have_text('takes')
        assert [text.strip() for text in marks.all_text_contents()] == ['Crane,', 'takes']
        assert marks.first.evaluate('node => node.previousSibling?.textContent') == 'Crane and then '
        assert paragraph.text_content() == 'Crane and then Crane, takes flight today.'
    print('PASS: second repeated word and inline highlight restore without nesting or changing passage text')


def check_matching_highlight_limits(browser, base):
    with practice(browser, base, 'p2-high-201', route='reading') as page:
        toolbar = page.locator('#selbar')
        select = """([start, end]) => {
            const range = document.createRange();
            range.setStartBefore(document.querySelector(start));
            range.setEndAfter(document.querySelector(end || start));
            window.getSelection().removeAllRanges();
            window.getSelection().addRange(range);
        }"""
        for start, end in [
            ('.options-pool p', None),
            ('#card-C', None),
            ('#question-groups h4', '.options-pool p'),
        ]:
            page.evaluate(select, [start, end])
            page.locator(start).first.dispatch_event('contextmenu')
            page.wait_for_timeout(80)  # let the selectionchange timeout run
            expect(toolbar).not_to_be_visible()
        page.locator('.match-row .label').first.evaluate("node => node.scrollIntoView({block: 'center'})")
        page.evaluate(select, ['.match-row .label', None])
        toolbar.locator('[data-role=highlight]').click()
        expect(page.locator('.match-row .label .hl')).to_have_count(1)
        expect(page.locator('.options-pool .hl, .cardpool .hl')).to_have_count(0)
        page.locator('#card-C').drag_to(page.locator('[data-question="q7"]'))
        wait_save(page, "call.args.cmd.answers.q7 === 'C'")
        page.reload()
        expect(page.locator('[data-question="q7"]')).to_contain_text('C')
        expect(page.locator('.match-row .label .hl')).to_have_count(1)
    print('PASS: matching prompts accept marks; heading and matching choices reject marks without breaking drag')


def check_full_test_highlights(browser, base):
    asset_id = 'idictation-reading-fixture'
    order = ['q1', 'q2', 'q3']
    payload = {
        'examId': asset_id, 'meta': {'title': 'Three passages', 'category': 'P1'},
        'passage': {'blocks': [
            {'blockId': f'part-{part}', 'html': f'<p>Passage {part} <span class="mark-me">same phrase</span></p>'}
            for part in range(1, 4)
        ]},
        'questionGroups': [
            {'groupId': f'group-{part}', 'section': part, 'kind': 'short_answer',
             'questionIds': [qid], 'bodyHtml': f'<p><span class="mark-me">same prompt</span><input name="{qid}"></p>'}
            for part, qid in enumerate(order, start=1)
        ],
        'questionCount': 3, 'questionOrder': order, 'answerKey': dict.fromkeys(order, 'word'),
        'questionDisplayMap': {qid: str(index) for index, qid in enumerate(order, start=1)}
    }
    select = """node => {
        const range = document.createRange();
        range.selectNodeContents(node);
        window.getSelection().removeAllRanges();
        window.getSelection().addRange(range);
        node.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    }"""
    with practice(browser, base, asset_id, route='reading', payloads={asset_id: payload}) as page:
        assert calls(page, 'idictation_reading_open') == [{'testId': None, 'assetId': asset_id}]
        assert len(calls(page, 'idictation_reading_state')) >= 2
        def switch(part):
            page.locator('.listening-section-nav__item').nth(part - 1).click()
            expect(page.locator(f'#left [data-block-id="part-{part}"]')).to_be_visible()

        for part in (1, 2, 3):
            switch(part)
            expect(page.locator('.mark-me .hl')).to_have_count(0)
            page.locator(f'#question-groups input[name=q{part}]').fill(f'Answer {part}')
            for pane in ('#left', '#question-groups'):
                if part == 1 and pane == '#question-groups':
                    page.evaluate('() => { window.__pendingHighlight = new Promise(resolve => { window.__save = resolve }) }')
                page.locator(pane + ' .mark-me').evaluate(select)
                page.locator('#selbar [data-role=highlight]').click()
                expect(page.locator(pane + ' .mark-me .hl')).to_have_count(1)
            if part == 1:
                page.locator('.listening-section-nav__item').nth(1).click()
                expect(page.locator('#left [data-block-id="part-1"]')).to_be_visible()
                page.evaluate('() => window.__save()')
                expect(page.locator('#left [data-block-id="part-2"]')).to_be_visible()
        for part in (1, 3, 2):
            switch(part)
            expect(page.locator('.mark-me .hl')).to_have_count(2)
            expect(page.locator(f'#question-groups input[name=q{part}]')).to_have_value(f'Answer {part}')
        assert not calls(page, 'annotation_delete')
        assert len(calls(page, 'annotation_upsert')) == 6
        target = page.locator('#question-groups .mark-me .hl')
        removed_id = target.get_attribute('data-annotation-id')
        target.evaluate(select)
        page.locator('#selbar [data-role=remove-highlight]').click()
        expect(target).to_have_count(0)
        switch(3)
        page.locator('#submit-btn').click()
        expect(page).to_have_url(re.compile(r'/reading/idictation-reading-fixture/review/[^/?]+$'))
        assert [call['id'] for call in calls(page, 'annotation_delete')] == [removed_id]
        assert len(calls(page, 'annotation_upsert')) == 6
        assert len(calls(page, 'idictation_reading_submit')) == 1
        page.reload()
        expect(page.locator('#left .mark-me .hl')).to_have_count(1)
        for part in (3, 2, 1):
            switch(part)
            expect(page.locator('#left .mark-me .hl')).to_have_count(1)
            expect(page.locator('#question-groups .mark-me .hl')).to_have_count(0 if part == 2 else 1)
            field = page.locator(f'#question-groups input[name=q{part}]')
            expect(field).to_have_value(f'Answer {part}')
            expect(field).to_be_disabled()
        assert not calls(page, 'annotation_delete') and not calls(page, 'annotation_upsert')
    legacy = {'id': 'old-mark', 'assetId': asset_id, 'attemptId': 'old-paper', 'scope': 'passage',
              'kind': 'highlight', 'anchor': {'text': 'same phrase', 'before': 'Passage 2'}}
    draft = {'id': 'old-paper', 'assetId': asset_id, 'answers': [], 'annotations': [legacy]}
    with practice(browser, base, asset_id, draft, route='reading', payloads={asset_id: payload}) as page:
        expect(page.locator('#left .hl')).to_have_count(0)
        page.locator('.listening-section-nav__item').nth(1).click()
        expect(page.locator('#left [data-annotation-id="old-mark"]')).to_have_count(1)
        page.evaluate('() => { window.__pendingHighlight = new Promise(resolve => { window.__save = resolve }) }')
        page.locator('#question-groups .mark-me').evaluate(select)
        page.locator('#selbar [data-role=highlight]').click()
        page.wait_for_function("() => window.__reviewCalls.some(call => call.command === 'annotation_upsert')")
        new_mark = page.locator('#question-groups .mark-me .hl')
        new_id = new_mark.get_attribute('data-annotation-id')
        new_mark.evaluate(select)
        page.locator('#selbar [data-role=remove-highlight]').click()
        page.evaluate('() => window.__save()')
        page.locator('.listening-section-nav__item').nth(2).click()
        expect(page.locator('#left [data-block-id="part-3"]')).to_be_visible()
        assert [call['id'] for call in calls(page, 'annotation_delete')] == [new_id]
        assert page.evaluate("JSON.parse(localStorage.getItem('annotations'))") == [legacy]
    print('PASS: three-part highlights survive delayed writes, explicit removal, submit and review reload')


def check_unavailable_preferences(browser, base):
    with practice(browser, base, 'p1-medium-57', route='reading', preference_failure=True) as page:
        keys = {key for request in calls(page, 'list_settings') for key in request.get('keys', [])}
        assert 'runified_font_size' in keys
        assert 'suite_auto_advance_after_submit' not in keys
        assert len(calls(page, 'reading_get_asset_payload')) == 1
        page.locator('#settings-btn').click()
        page.locator('#settings-panel [data-size="large"]').click()
        expect(page.locator('#runified-root')).to_have_class(re.compile(r'\bfont-large\b'))
        page.locator('#options-close-btn').click()
        page.locator('#question-groups input[name=q5]').fill('waterproof')
        wait_save(page, "call.args.cmd.answers.q5 === 'waterproof'")
        assert not [call for call in calls(page, 'upsert_setting')
                    if call['cmd']['key'] in {'suite_auto_advance_after_submit', 'runified_font_size'}]
    print('PASS: failed preference reads keep the passage editable and display changes local')


def check_timed_fill_in(browser, base):
    with practice(browser, base, 'p1-medium-57', route='reading') as page:
        fill_in = page.locator('#question-groups input[name=q5]')
        fill_in.fill('New ')
        fill_in.evaluate("""input => {
            input.setSelectionRange(4, 4);
            const value = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
            window.__answerSync = {writes: 0, lookups: 0};
            Object.defineProperty(input, 'value', {
                configurable: true, get() { return value.get.call(this) },
                set(next) { window.__answerSync.writes++; value.set.call(this, next) }
            });
            const select = document.querySelectorAll.bind(document);
            document.querySelectorAll = selector => {
                if (selector.includes('[name=') && (selector.includes('radio') || selector.includes('select'))) {
                    window.__answerSync.lookups++;
                }
                return select(selector);
            };
        }""")
        ticks = len(calls(page, 'timer_read'))
        page.wait_for_function("""minimum =>
            window.__reviewCalls.filter(call => call.command === 'timer_read').length >= minimum
        """, arg=ticks + 2)
        wait_save(page, "call.args.cmd.answers.q5 === 'New '")
        assert page.evaluate('window.__answerSync') == {'writes': 0, 'lookups': 0}
        assert fill_in.evaluate("""input => [input.value, input === document.activeElement,
            input.selectionStart, input.selectionEnd]""") == ['New ', True, 4, 4]
        page.keyboard.type('York')
        expect(fill_in).to_have_value('New York')
        wait_save(page, "call.args.cmd.answers.q5 === 'New York'")
        page.reload()
        expect(fill_in).to_have_value('New York')


def check_archived_reading(browser, base):
    route = 'archive-old-P1?suiteSessionId=archive-old&suiteContinue=1'
    with practice(browser, base, route, route='reading') as page:
        field = page.locator('#question-groups input[name=q5]')
        expect(field).to_have_value('Previous')
        field.fill('Stored offline')
        page.wait_for_function("""() => window.__reviewCalls.some(call =>
            call.command === 'online_suite_save' && call.args.answers.q5 === 'Stored offline')""")
        assert not calls(page, 'reading_save_draft')
        page.reload()
        expect(field).to_have_value('Stored offline')
        page.goto(f'{base}/#/online-reading-suite/old?part=P2&question=q7')
        panel = page.locator('[data-suite-review-workspace] [data-reading-review-panel]')
        expect(panel).to_be_visible()
        expect(page).to_have_url(re.compile(r'/reading-suite/archive-old/review\?.*part=1'))
        row = panel.locator('[data-review-question-id=q7]')
        expect(row.locator('td').nth(0)).to_have_text('20')
        expect(row.locator('td').nth(1)).to_have_text('C')
        assert all(args == {'suiteId': 'old', 'fillMissing': False} for args in calls(page, 'online_suite_get'))
        assert not calls(page, 'online_suite_submit') and not calls(page, 'reading_get_asset_payload')
    print('PASS: archived reading draft and old review links use the shared reader offline')


def run(browser, base):
    check_archived_reading(browser, base)
    check_timed_fill_in(browser, base)
    check_unavailable_preferences(browser, base)
    check_full_test_highlights(browser, base)
    check_matching_highlight_limits(browser, base)
    check_dictionary_by_phase(browser, base)
    check_highlight_replay(browser, base)
    draft = {'id': 'mixed-draft', 'assetId': 'p1-medium-57', 'answers': [
        {'questionId': 'q5', 'answer': 'old fill-in'},
        {'questionId': 'q6', 'answer': 'another old fill-in'},
        {'questionId': 'q11', 'answer': ['C', 'E', 'G']},
    ]}
    with practice(browser, base, 'p1-medium-57', draft) as page:
        fill_in = page.locator('#question-groups input[name=q5]')
        expect(fill_in).to_have_value('old fill-in')
        expect(page.locator('#question-groups input[name=q6]')).to_have_value('another old fill-in')
        expect(fill_in).to_have_attribute('autocomplete', 'off')
        assert selected(page, 'q11') == ['C', 'E', 'G']
        fill_in.fill('new fill-in')
        page.locator('#submit-btn').click()
        expect(page.locator('#results')).to_be_visible()
        submitted = calls(page, 'reading_submit_attempt')[-1]['cmd']['answers']
        assert submitted['q5'] == 'new fill-in' and submitted['q6'] == 'another old fill-in'

    with practice(browser, base, 'p3-low-219') as page:
        page.locator('.header #timer').click()
        expect(page.locator('.header #timer')).to_have_class('paused')
        for value in ('A', 'D', 'E'):
            page.locator(f'input[name="q12_40"][value="{value}"]').check()
        assert selected(page, 'q12_40') == ['A', 'D', 'E']
        wait_save(page, "JSON.stringify(call.args.cmd.answers.q12) === '[\"A\",\"D\",\"E\"]'")
        saved = calls(page, 'reading_save_draft')[-1]['cmd']['answers']
        assert set(saved) == set(PAYLOADS['p3-low-219']['questionOrder'])
        page.reload()
        expect(page.locator('input[name="q12_40"]:checked')).to_have_count(3)
        assert selected(page, 'q12_40') == ['A', 'D', 'E']
        page.wait_for_timeout(900)
        assert calls(page, 'reading_save_draft') == [], 'hydration must not write a draft'
        page.locator('#submit-btn').click()
        expect(page.locator('#results')).to_be_visible()
        submitted = calls(page, 'reading_submit_attempt')[-1]['cmd']['answers']
        assert submitted['q12'] == ['A', 'D', 'E']
        assert set(submitted) == set(PAYLOADS['p3-low-219']['questionOrder'])
        expect(page.locator('input[name="q12_40"]:checked')).to_have_count(3)
        for value in ('A', 'D', 'E'):
            expect(page.locator(f'label.option-correct input[name="q12_40"][value="{value}"]')).to_be_checked()
        page.locator('#reset-btn').click()
        expect(page.locator('input[name="q12_40"]:checked')).to_have_count(0)
        page.reload()
        expect(page.locator('#question-groups .unified-group')).to_have_count(3)
        expect(page.locator('input[name="q12_40"]:checked')).to_have_count(0)
    print('PASS: mixed checkbox name preserves its logical answer across save, reload, submit and reset')

    with practice(browser, base, 'p1-medium-57') as page:
        for value in ('C', 'E', 'G'):
            page.locator(f'input[name="q11"][value="{value}"]').check()
        wait_save(page, "JSON.stringify(call.args.cmd.answers.q11) === '[\"C\",\"E\",\"G\"]'")
        page.reload()
        expect(page.locator('input[name="q11"]:checked')).to_have_count(3)
        assert selected(page, 'q11') == ['C', 'E', 'G']
        page.locator('#submit-btn').click()
        expect(page.locator('#results')).to_be_visible()
        assert calls(page, 'reading_submit_attempt')[-1]['cmd']['answers']['q11'] == ['C', 'E', 'G']
        page.locator('#reset-btn').click()
        expect(page.locator('input[type="checkbox"]:checked')).to_have_count(0)
    print('PASS: array checkbox draft, reload, submission and reset')

    draft = {'id': 'checkbox-draft', 'assetId': 'p1-medium-57',
             'answers': [{'questionId': 'q9', 'answer': 'A'}, {'questionId': 'q10', 'answer': 'C'}]}
    with practice(browser, base, 'p1-medium-57', draft) as page:
        expect(page.locator('input[name="q9_10"]:checked')).to_have_count(2)
        assert selected(page, 'q9_10') == ['A', 'C']
        page.wait_for_timeout(900)
        assert calls(page, 'reading_save_draft') == [], 'hydration must not write a draft'
        page.locator('#submit-btn').click()
        expect(page.locator('#results')).to_be_visible()
        answers = calls(page, 'reading_submit_attempt')[-1]['cmd']['answers']
        assert (answers['q9'], answers['q10']) == ('A', 'C')
        page.locator('#reset-btn').click()
        expect(page.locator('input[type="checkbox"]:checked')).to_have_count(0)
    # Exercise the other compound spelling using the same real checkbox markup.
    compound = json.loads(json.dumps(PAYLOADS))
    p = compound['p1-medium-57']
    for group in p['questionGroups']:
        if 'name="q11"' in group['bodyHtml']:
            group['bodyHtml'] = group['bodyHtml'].replace('name="q11"', 'name="q11-12-13"')
            group['questionIds'] += ['q12', 'q13']
    p['questionOrder'] += ['q12', 'q13']
    p['answerKey'].update(q11='C', q12='E', q13='G')
    draft['answers'] = [{'questionId': q, 'answer': a} for q, a in zip(('q11', 'q12', 'q13'), ('C', 'E', 'G'))]
    with practice(browser, base, 'p1-medium-57', draft, payloads=compound) as page:
        expect(page.locator('input[name="q11-12-13"]:checked')).to_have_count(3)
        page.locator('#submit-btn').click()
        page.locator('#reset-btn').click()
        expect(page.locator('input[type="checkbox"]:checked')).to_have_count(0)
    print('PASS: compound checkbox hydration and clearing, with no hydration writes')

    with practice(browser, base, 'p1-low-11') as page:
        source = page.locator('#subfam-B')
        source.click()
        page.locator('[data-question="q5"]').click()
        assert 'option-consumed' not in (source.get_attribute('class') or '')
        source.click()
        page.locator('[data-question="q8"]').click()
        wait_save(page, "call.args.cmd.answers.q5 === 'B' && call.args.cmd.answers.q8 === 'B'")
        page.locator('[data-question="q5"] [data-dropzone-clear]').click()
        wait_save(page, "call.args.cmd.answers.q5 === '' && call.args.cmd.answers.q8 === 'B'")
        page.reload()
        expect(page.locator('[data-question="q8"]')).to_contain_text('B Bovinae')
        expect(page.locator('[data-question="q5"] [data-dropzone-clear]')).to_have_count(0)
    print('PASS: reusable drag answers and removal autosave survive reload')

    # R12: native reuse expressed only via data-clone="true" pool cards (no
    # allowOptionReuse metadata) — p2-high-201 group 2, q7 and q8 both need C.
    with practice(browser, base, 'p2-high-201') as page:
        source = page.locator('#card-C')
        source.click()
        page.locator('[data-question="q7"]').click()
        assert 'option-consumed' not in (source.get_attribute('class') or '')
        source.click()
        page.locator('[data-question="q8"]').click()
        wait_save(page, "String(call.args.cmd.answers.q7).toUpperCase() === 'C' && String(call.args.cmd.answers.q8).toUpperCase() === 'C'")
        expect(page.locator('[data-question="q8"]')).to_contain_text('C')
    print('PASS: data-clone native reuse keeps clone cards interactive for both questions')

    for route in ('reading-unified', 'reading'):
        with practice(browser, base, 'p2-medium-217', route=route) as page:
            page.locator('#pool-people [data-value="A"]').click()
            page.locator('[data-question="q8"]').click()
            expect(page.locator('[data-question="q8"]')).to_contain_text('Fumihide Tanaka')
            assert 'option-consumed' not in page.locator('#pool-paragraphs [data-value="A"]').get_attribute('class')
            page.locator('#pool-paragraphs [data-value="A"]').click()
            page.locator('[data-question="q1"]').click()
            expect(page.locator('[data-question="q1"] [data-dropzone-clear]')).to_have_text('A')
    non_reusable = json.loads(json.dumps(PAYLOADS))
    non_reusable['p2-medium-217']['questionGroups'][1]['allowOptionReuse'] = False
    with practice(browser, base, 'p2-medium-217', payloads=non_reusable) as page:
        page.locator('#pool-people [data-value="A"]').drag_to(page.locator('[data-question="q8"]'))
        expect(page.locator('[data-question="q8"]')).to_contain_text('Fumihide Tanaka')
        assert 'option-consumed' in page.locator('#pool-people [data-value="A"]').get_attribute('class')
        assert 'option-consumed' not in page.locator('#pool-paragraphs [data-value="A"]').get_attribute('class')
        wait_save(page, "call.args.cmd.answers.q8 === 'A'")
        page.locator('[data-question="q8"] [data-dropzone-clear]').click()
        expect(page.locator('#pool-people [data-value="A"]')).not_to_have_class('option-consumed')
        assert 'option-consumed' not in page.locator('#pool-people [data-value="A"]').get_attribute('class')
    print('PASS: labels and consumed state respect group ownership on both reading pages')

    note = {'id': 'saved-note', 'assetId': 'p1-high-01', 'attemptId': 'note-draft', 'scope': 'passage',
            'kind': 'note', 'anchor': {'text': 'Tea', 'occurrence': 0}, 'createdAt': '2026-01-01T00:00:00Z'}
    draft = {'id': 'note-draft', 'assetId': 'p1-high-01', 'answers': [],
             'annotations': [note, {**note, 'id': 'other-note', 'attemptId': 'other-attempt'}]}
    with practice(browser, base, 'p1-high-01', draft) as page:
        page.locator('#notes-drawer-btn').click()
        expect(page.locator('.reading-note-row')).to_have_count(1)
        expect(page.locator('#left [data-annotation-id="saved-note"]')).to_have_count(1)
        page.reload()
        page.locator('#notes-drawer-btn').click()
        expect(page.locator('.reading-note-row')).to_have_count(1)
        # Passage highlights stay on the draft attempt; the free-text note pad is
        # asset-level by design (attemptId null).
        reads = calls(page, 'annotation_list') + calls(page, 'annotation_revalidate')
        assert all(call['attemptId'] in ('note-draft', None) for call in reads)
        assert any(call['attemptId'] == 'note-draft' for call in reads)
        page.evaluate("location.hash = '#/reading-unified/p1-low-11'")
        expect(page.locator('#subfam-B')).to_be_visible()
        expect(page.locator('.reading-note-row')).to_have_count(0)
        page.locator('#subfam-B').click()
        page.locator('[data-question="q5"]').click()
        wait_save(page, "call.args.cmd.assetId === 'p1-low-11' && call.args.cmd.attemptId !== 'note-draft'")
    print('PASS: note hydration stays scoped to the attempt and clears on asset change')

    with practice(browser, base, 'p1-low-61') as page:
        page.locator('#timer').click()
        expect(page.locator('#timer')).to_have_class('paused')
        wait_save(page, 'call.args.cmd.timerSnapshot.running === false')
        page.reload()
        expect(page.locator('#timer')).to_have_class('paused')
        page.locator('#timer').click()
        expect(page.locator('#timer')).not_to_have_class('paused')
        wait_save(page, 'call.args.cmd.timerSnapshot.running === true')
        page.locator('#submit-btn').click()
        expect(page.locator('.reading-passage-explanation')).to_have_count(9)
        assert page.locator('.reading-passage-explanation .reading-explanation-card__label').all_text_contents() == [
            f'Paragraph {letter}' for letter in 'ABCDEFGHI']
        assert page.locator('[data-reading-inline-note]').evaluate_all('''nodes => nodes.every(node =>
            node.closest('.passage-block') && node.previousElementSibling.tagName === 'P')'''), 'translations must follow original paragraphs'
        expect(page.locator('[data-reading-official-passage-explanations]')).to_have_count(0)
        page.locator('#exit-btn').click()
        page.wait_for_url(f'{base}/#/')
    print('PASS: timer pause/resume persistence, all paragraph explanations, and Exit navigation')

    for route in ('reading-unified', 'reading'):
        for asset_id in ('p2-high-134', 'p3-high-156', 'p3-low-175', 'p3-low-54'):
            with practice(browser, base, asset_id, route=route) as page:
                page.wait_for_function("() => [...document.querySelectorAll('#question-groups img')].length > 0 && "
                                       "[...document.querySelectorAll('#question-groups img')].every(img => img.complete && img.naturalWidth > 0)")
                assert page.locator('#question-groups img').evaluate_all("nodes => nodes.every(img => img.src.startsWith('data:image/'))")
    print('PASS: all four local diagram assets decode offline in both reading pages')


def main():
    base = os.environ.get('READING_UNIFIED_VISUAL_BASE_URL')
    server = None
    if not base:
        server, base = serve()
    try:
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch()
            try:
                run(browser, base.rstrip('/'))
            finally:
                browser.close()
    finally:
        if server:
            server.terminate()
            server.wait(timeout=5)


if __name__ == '__main__':
    main()
