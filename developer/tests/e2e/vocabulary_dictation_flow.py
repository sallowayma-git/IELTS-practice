"""Exercise local dictation practice, answer recovery and review recovery against deterministic IPC."""
import argparse
import os
import re

from playwright.sync_api import expect, sync_playwright

SCENARIOS = (
    'typed-flow', 'lost-reply', 'choice-flow', 'mixed-retype', 'hidden-practice', 'hidden-walkman',
    'hidden-word-list', 'coded-retry', 'retry-batches',
    'known-from-mistake-book', 'favorites-from-mistake-book', 'loop-tip-pauses', 'replay-countdown', 'stats-global-review', 'chapter-pool', 'management-entry', 'scoped-retry', 'scope-removed', 'favorite-removed', 'book-practice', 'book-tools',
)

DICTATION_MOCK = '''
    const scenario = new URLSearchParams(location.search).get('scenario');
    const snapKey = 'vocabulary-dictation-session';
    const modes = {'choice-flow':'listen_choice', 'mixed-retype':'smart', 'hidden-practice':'word_choice', 'hidden-walkman':'walkman', 'scoped-retry':'word_choice'};
    const settings = {mode: modes[scenario] || 'dictation', shuffle: false,
        batchSize: 0, autoSubmitWhenCorrect: false, repetitions: 1, feedbackSound: false,
        completionSound: false, keySound: false, retypeOnWrong:scenario === 'mixed-retype',
        keepAnswerUntilEnter:true, continuous:['hidden-practice','hidden-word-list','loop-tip-pauses','replay-countdown'].includes(scenario), intervalSeconds:2};
    const store = new Map([
        ['vocabulary-study-plan', {defaultMode:'dictation'}],
        ['vocabulary-active-list', scenario === 'stats-global-review' ? 'list:test' : 'all'],
        ['vocabulary-dictation-settings', settings],
        ['vocabulary-dictation-loop-tip-seen', scenario !== 'loop-tip-pauses'],
        ['vocabulary-custom-lists', [
            {id:'list:test', title:'专用词表', members:['second']},
            {id:'list:dictation-favorites', title:'听写收藏', members:[scenario === 'favorite-removed' ? 'second' : 'first']},
        ]],
    ]);
    const word = (id, term, definition) => ({id, term, normalizedTerm:term, definition,
        phonetic:'secret IPA', example:`I saw a ${term} today`, tags:['listening-spelling']});
    const first = scenario === 'choice-flow' ? word('first', 'every day', '每天') : word('first', 'blueberry', 'n. 蓝莓');
    const second = scenario === 'choice-flow' ? word('second', 'everyday', '日常的') : word('second', 'cedar', 'n. 雪松');
    if (scenario === 'mixed-retype') second.tags = ['reading'];
    if (scenario === 'stats-global-review') first.review = {dueAt:'2000-01-02T00:00:00Z', lastReviewedAt:'2000-01-01T00:00:00Z'};
    const items = [first, second];
    const reloadSnapshot = scenario === 'coded-retry' && sessionStorage.getItem(snapKey);
    if (reloadSnapshot) store.set(snapKey, JSON.parse(reloadSnapshot));
    if (scenario === 'retry-batches') {
        settings.wrongWordLoop = false;
        settings.batchSize = 30;
        for (let n = 1; n < 30; n++) items.push(word('extra-' + n, 'extra' + n, '其他词'));
        const queue = items.filter(item => item !== second).map(item => ({itemId:item.id, copy:0}));
        store.set(snapKey, {version:2, sessionId:'first-batch', poolLabel:'分批练习',
            pool:{kind:'lists', listIds:['all']}, index:30, queue, restIds:['second'], loop:false,
            history:queue.map(entry => ({...entry, correct:entry.itemId !== 'first', typed:'answer'}))});
    }
    const content = new Map([['list:test', {second: {definition:'词表专属释义'}}]]);
    if (scenario === 'book-tools') content.set('all', {
        first: {topic:'场景词', synonymGroup:'training-fixture'},
        second: {topic:'场景词', synonymGroup:'training-fixture'}
    });
    const favoritesRemoved = scenario === 'favorite-removed';
    if (scenario === 'scope-removed' || favoritesRemoved) store.set(snapKey, {
        version:2, sessionId:'saved-membership', poolLabel:'专用词表',
        listId:favoritesRemoved ? 'list:dictation-favorites' : 'list:test',
        pool:favoritesRemoved ? {kind:'favorites', listIds:[]} : {kind:'lists', listIds:['list:test']}, queue:[{itemId:'first', copy:0}, {itemId:'second', copy:0}],
        index:0, restIds:['first'], outbox:[{requestId:'old-answer', itemId:'first',
            sessionId:'saved-membership', listId:'list:test', practiceMode:'dictation',
            answeredAt:'2000-01-02T12:00:00Z', spellingAnswer:'blueberry', skipped:false}]
    });
    const known = new Set();
    const ok = data => ({ok:true, data});
    window.dictationTest = {requests:[], speaks:[], ratings:[], snapshot:() => store.get(snapKey), preference:key => store.get(key)};
    const fixture = window.dictationTest;
    window.Audio = class {
        play() { queueMicrotask(() => this.onerror && this.onerror()); return Promise.resolve(); }
        pause() {}
        load() {}
    };
    Object.defineProperty(window, 'speechSynthesis', {value:{
        getVoices:() => [{lang:'en-US', localService:true}],
        speak:utterance => {
            fixture.speaks.push(utterance.text);
            if (scenario === 'replay-countdown' && fixture.speaks.length === 1) return;
            setTimeout(() => utterance.onend && utterance.onend(), 5);
        },
        cancel:() => {},
    }});
    window.SpeechSynthesisUtterance = function(text){ this.text = text; };
    const invoke = async (command, args) => {
        switch (command) {
        case 'list_settings':
            return ok([...(args.namespace === 'frontend-preferences' ? store
                : args.namespace === 'vocabulary-list-content' ? content : new Map())].map(([key,value]) => ({key,value})));
        case 'upsert_setting':
            if (args.cmd.namespace === 'frontend-preferences') store.set(args.cmd.key, args.cmd.value);
            if (scenario === 'coded-retry' && args.cmd.key === snapKey)
                sessionStorage.setItem(snapKey, JSON.stringify(args.cmd.value));
            if (args.cmd.namespace === 'vocabulary-list-content') content.set(args.cmd.key, args.cmd.value);
            return ok(args.cmd);
        case 'vocab_list': return ok(items.slice(args.offset, args.offset + args.limit));
        case 'vocab_books': return [{id:'plot', title:'听写课本'}];
        case 'vocab_book_units': return [{id:'a', title:'A 章'}, {id:'b', title:'B 章'}];
        case 'vocab_book_member_ids': return args.unitId === 'a' ? [first.id] : [first.id, second.id];
        case 'vocab_book_words': throw new Error('Full book rows requested despite a loaded inventory');
        case 'vocab_dictation_mistakes':
            return ok([{itemId:'first', wrongCount:1}, {itemId:'second', wrongCount:2}]
                .filter(row => !known.has(row.itemId)).map(row => ({...row, lastWrongAt:'2026-12-01T12:00:00Z'})));
        case 'vocab_dictation_stats': return ok({due:[{date:'2000-01-02', count:1}],
            today:{learned:8, reviewed:2, minutes:4, answers:10, correct:8},
            totals:{learned:8, minutes:4, openMistakes:2, known:1}});
        case 'vocab_dictation_known_ids': return ok([...known]);
        case 'vocab_dictation_set_known':
            for (const id of args.itemIds) args.known ? known.add(id) : known.delete(id);
            return ok(null);
        case 'vocab_record_dictation_answer': {
            const cmd = args.cmd;
            fixture.requests.push(cmd);
            if (scenario === 'coded-retry' && !reloadSnapshot && cmd.itemId === 'second')
                return {ok:false, error:{code:'enrichment.error', message:'database busy', retryable:false}};
            const target = items.find(item => item.id === cmd.itemId).term;
            const correct = cmd.selectedItemId ? cmd.selectedItemId === cmd.itemId : cmd.spellingAnswer === target;
            const result = ok({answerId:cmd.requestId, correct:cmd.skipped ? null : correct});
            if (scenario === 'lost-reply' && fixture.requests.length === 1)
                return new Promise(resolve => { fixture.release = () => resolve(result); });
            return result;
        }
        case 'vocab_record_answer':
            fixture.ratings.push(args.cmd);
            return ok({answerId:args.cmd.requestId, item:items.find(item => item.id === args.cmd.itemId), scheduled:true});
        case 'vocab_wordbook_answer_summary':
            return fixture.ratings.filter(row => row.listId === args.listId).map(row => ({
                itemId:row.itemId, mode:'recognition', attempts:1, correct:Number(row.grade > 0)
            }));
        case 'vocab_generate_story':
            fixture.storyTerms = args.terms;
            return 'A blueberry grew next to a cedar.';
        case 'vocab_list_metadata': case 'vocab_initialize_core': return [];
        default: return ok([]);
        }
    };
    window.__TAURI_INTERNALS__ = {invoke};
    window.__TAURI__ = {core:{invoke}};
'''


def type_answer(prompt, text):
    prompt.get_by_role('textbox').fill(text)
    prompt.get_by_role('textbox').press('Enter')


def queue_ids(page):
    """The snapshot is written after the round renders; wait for it."""
    page.wait_for_function('dictationTest.snapshot()?.queue?.length > 0')
    return page.evaluate("dictationTest.snapshot().queue.map(entry => entry.itemId)")


def open_pool(panel, pool):
    panel.locator(f'[data-dictation-pool="{pool}"]').click()
    dialog = panel.locator('dialog[open]')
    expect(dialog.get_by_label('练习模式')).to_be_visible()
    expect(dialog.get_by_label('每批词数')).to_be_visible()
    return dialog


def start_round(panel):
    dialog = panel.locator('dialog[open]')
    if not dialog.count():
        dialog = open_pool(panel, 'listeningMistakes')
    dialog.get_by_role('button', name='开始听写').click()
    expect(panel.locator('[data-dictation-prompt]')).to_be_visible()


def switch_to_review_and_back(page):
    # A mode change is refused while a save is in flight, so wait for the outbox.
    page.wait_for_function('dictationTest.snapshot()?.outbox.length === 0')
    page.get_by_role('link', name='复习', exact=True).click()
    expect(page).to_have_url(re.compile(r'#/vocabulary\?mode=review$'))
    expect(page.locator('[data-tour="nav-sub-study"]')).to_have_attribute('aria-current', 'page')
    page.get_by_role('link', name='听写', exact=True).click()
    expect(page).to_have_url(re.compile(r'#/vocabulary\?mode=dictation$'))


def check_typed_flow(page, panel, prompt):
    expect(panel.locator('[data-dictation-pool]')).to_have_count(4)
    expect(panel.get_by_label('练习模式')).to_be_hidden()
    open_pool(panel, 'favorites')
    page.keyboard.press('Escape')
    expect(panel.locator('[data-dictation-pool="favorites"]')).to_be_focused()
    start_round(panel)
    html = prompt.inner_html()
    assert not any(secret in html for secret in ('blueberry', 'secret IPA')), 'the prompt leaked the answer'
    expect(prompt).to_contain_text('___')
    expect(panel).to_contain_text('0 / 2')
    type_answer(prompt, 'wrong')
    expect(panel.locator('[data-dictation-feedback]')).to_contain_text('blueberry')
    page.wait_for_function('dictationTest.requests.length === 1')
    first = page.evaluate('dictationTest.requests[0]')
    assert (first['itemId'], first['practiceMode'], first['spellingAnswer'], first['skipped']) == ('first', 'dictation', 'wrong', False)
    type_answer(prompt, 'cedar')
    expect(panel).to_contain_text('1 / 2')
    type_answer(prompt, 'blueberry')
    type_answer(prompt, 'blueberry')
    summary = panel.locator('[data-dictation-summary]')
    expect(summary).to_contain_text('50%')
    page.wait_for_function('dictationTest.requests.length === 4 && dictationTest.snapshot() === null')
    assert page.evaluate('dictationTest.requests.map(request => request.spellingAnswer)') == [
        'wrong', 'cedar', 'blueberry', 'blueberry'
    ]
    summary.get_by_role('button', name='再练错词（1）').click()
    expect(prompt).to_be_visible()
    assert queue_ids(page) == ['first']


def check_lost_reply(page, panel, prompt):
    start_round(panel)
    type_answer(prompt, 'blueberry')
    page.wait_for_function('!!dictationTest.release')
    expect(panel).to_contain_text('1 / 2')
    assert page.evaluate('dictationTest.snapshot().outbox.length') == 1
    page.evaluate('dictationTest.release()')
    page.wait_for_function('dictationTest.snapshot().outbox.length === 0')
    type_answer(prompt, 'cedar')
    expect(panel.locator('[data-dictation-summary]')).to_be_visible()


def check_choice_flow(page, panel, prompt):
    start_round(panel)
    expect(prompt.get_by_role('button', name='播放词音')).to_be_visible()
    prompt.get_by_role('button', name='日常的').click()
    page.wait_for_function('dictationTest.requests.length === 1')
    request = page.evaluate('dictationTest.requests[0]')
    assert (request['practiceMode'], request['spellingAnswer'], request['skipped']) == ('listen_choice', 'everyday', False)
    assert (request['itemId'], request['selectedItemId']) == ('first', 'second')
    expect(prompt.locator('.choice-body__option.is-wrong')).to_contain_text('日常的')
    assert page.evaluate('dictationTest.snapshot().history[0].correct') is False
    expect(prompt.locator('.choice-body__option:not([disabled])').first).to_be_enabled(timeout=8000)
    page.keyboard.press('5')
    page.wait_for_function('dictationTest.requests.length === 2')
    assert page.evaluate('dictationTest.requests[1].skipped') is True
    assert 'selectedItemId' not in page.evaluate('dictationTest.requests[1]')


def check_mixed_retype(page, panel, prompt):
    open_pool(panel, 'lists')
    start_round(panel)
    type_answer(prompt, 'wrong')
    expect(prompt.get_by_role('textbox')).to_be_visible()
    expect(prompt.locator('.type-body__term')).to_have_text('blueberry')
    type_answer(prompt, 'blueberry')
    expect(prompt.get_by_role('button', name='雪松')).to_be_visible()
    prompt.get_by_role('button', name='雪松').click()
    expect(prompt.get_by_role('button', name='雪松')).to_be_visible()
    page.wait_for_function('dictationTest.requests.length >= 2')
    assert page.evaluate('dictationTest.requests.map(row => row.practiceMode)') == ['dictation', 'word_choice']
    assert page.evaluate('dictationTest.requests.map(row => row.selectedItemId)') == [None, 'second']


def check_hidden_word_list(page, panel, prompt):
    start_round(panel)
    expect(prompt.get_by_role('timer')).to_be_visible()
    page.get_by_role('link', name='词表', exact=True).click()
    expect(prompt).to_be_hidden()
    speech_count = page.evaluate('dictationTest.speaks.length')
    page.wait_for_timeout(4200)
    assert page.evaluate('dictationTest.requests') == []
    assert page.evaluate('dictationTest.snapshot().history') == []
    page.get_by_role('link', name='听写', exact=True).click()
    resume = panel.get_by_role('button', name='继续', exact=True)
    expect(resume).to_be_visible()
    page.wait_for_timeout(2200)
    assert page.evaluate('dictationTest.requests') == []
    assert page.evaluate('dictationTest.speaks.length') == speech_count
    assert page.evaluate('dictationTest.snapshot().index') == 0
    resume.click()
    type_answer(prompt, 'blueberry')
    page.wait_for_function('dictationTest.requests.length === 1')
    assert page.evaluate('dictationTest.requests[0].itemId') == 'first'


def check_coded_retry(page, panel, prompt):
    start_round(panel)
    type_answer(prompt, 'blueberry')
    page.wait_for_function('dictationTest.snapshot()?.outbox.length === 0 && dictationTest.requests.length === 1')
    type_answer(prompt, 'cedar')
    expect(panel.locator('[data-dictation-summary]')).to_be_visible()
    retry = panel.get_by_role('button', name='重试保存')
    for _ in range(4):
        retry.click()
    expect(retry).to_be_enabled()
    requests = page.evaluate("dictationTest.requests.filter(row => row.itemId === 'second')")
    assert len(requests) == 5 and all(command == requests[0] for command in requests)
    assert page.evaluate('dictationTest.snapshot().outbox') == [requests[0]]
    page.reload()
    page.wait_for_function('dictationTest.snapshot() === null && dictationTest.requests.length === 1')
    assert page.evaluate('dictationTest.requests') == [requests[0]]
    expect(retry).to_have_count(0)


def check_retry_batches(page, panel, prompt):
    panel.get_by_role('button', name='继续', exact=True).click()
    for text in ('wrong', 'blueberry'):
        panel.get_by_role('button', name='再练错词（1）').click()
        expect(prompt).to_be_visible()
        page.wait_for_function('dictationTest.snapshot()?.retry && dictationTest.snapshot().index === 0')
        assert queue_ids(page) == ['first']
        assert page.evaluate('dictationTest.snapshot().restIds') == ['second']
        type_answer(prompt, text)
    next_batch = panel.get_by_role('button', name='下一批')
    expect(next_batch).to_be_visible()
    switch_to_review_and_back(page)
    panel.get_by_role('button', name='继续', exact=True).click()
    next_batch.click()
    expect(prompt).to_be_visible()
    page.wait_for_function("dictationTest.snapshot()?.queue[0]?.itemId === 'second'")
    assert queue_ids(page) == ['second']
    expect(panel.locator('.stage__title')).to_have_text('分批练习')
    type_answer(prompt, 'cedar')
    expect(panel.locator('[data-dictation-summary]')).to_be_visible()
    expect(next_batch).to_have_count(0)
    # The summary renders before the final IPC receipt clears the saved round.
    page.wait_for_function('dictationTest.snapshot() === null')
    requests = page.evaluate('dictationTest.requests')
    assert [row['itemId'] for row in requests] == ['first', 'first', 'second'], requests
    assert len({row['requestId'] for row in requests}) == 3, requests


def check_hidden_practice(page, panel, prompt):
    start_round(panel)
    stats = page.get_by_role('tab', name='统计', exact=True)
    stats.click()
    expect(prompt).to_be_hidden()
    page.keyboard.press('1')
    # Wait past the configured countdown to catch both shortcut and timer submissions.
    page.wait_for_timeout(2200)
    assert page.evaluate('dictationTest.requests.length') == 0
    page.get_by_role('tab', name='练习', exact=True).click()
    expect(prompt.get_by_role('button', name='蓝莓')).to_be_visible()
    for action in ('听写设置', '词表'):
        panel.get_by_role('button', name=action, exact=True).click()
        dialog = panel.get_by_role('dialog')
        expect(dialog).to_be_visible()
        page.wait_for_timeout(2200)
        assert page.evaluate('dictationTest.requests.length') == 0
        dialog.get_by_role('button', name='关闭', exact=True).click()
    prompt.get_by_role('button', name='蓝莓').click()
    page.wait_for_function('dictationTest.requests[0]?.itemId === "first"')


def check_hidden_walkman(page, panel, prompt):
    start_round(panel)
    page.wait_for_function('dictationTest.speaks.length > 0')
    page.get_by_role('tab', name='统计', exact=True).click()
    expect(prompt).to_be_hidden()
    speech_count = page.evaluate('dictationTest.speaks.length')
    page.keyboard.press('ArrowDown')
    # Give the original playback loop time to advance if it was left running.
    page.wait_for_timeout(2200)
    assert page.evaluate('dictationTest.speaks.length') == speech_count
    assert page.evaluate('dictationTest.snapshot().walkIndex') == 0
    page.get_by_role('tab', name='练习', exact=True).click()
    expect(prompt).to_be_visible()
    page.wait_for_function('(count) => dictationTest.speaks.length > count', arg=speech_count)
    prompt.get_by_role('button', name='下一个', exact=True).click()
    expect(prompt).to_contain_text('2 / 2')
    page.wait_for_function("dictationTest.speaks.at(-1) === 'cedar'")
    expect(prompt).to_contain_text('1 / 2', timeout=5000)
    page.wait_for_function("dictationTest.speaks.at(-1) === 'blueberry'")


def check_chapter_pool(page, panel, prompt):
    open_pool(panel, 'lists')
    panel.get_by_label('全部生词').uncheck()
    panel.get_by_label('查看词书章节').select_option('plot')
    panel.get_by_label('A 章').check()
    panel.get_by_label('B 章').check()
    start_round(panel)
    expect(panel).to_contain_text('0 / 2')
    assert queue_ids(page) == ['first', 'second']
    for pool, minimum, expected in (('dictationMistakes', '2', ['second']), ('favorites', None, ['first'])):
        panel.get_by_role('button', name='返回', exact=True).click()
        panel.get_by_role('button', name='重新开始').click()
        open_pool(panel, pool)
        if minimum:
            panel.get_by_label('至少写错').select_option(minimum)
        start_round(panel)
        assert queue_ids(page) == expected


def check_management_entry(page, panel, prompt):
    expect(page).to_have_url(re.compile(r'#/vocabulary\?mode=dictation$'))
    expect(page.locator('.nav-sub-item[aria-current="page"]')).to_have_text('听写')
    page.get_by_role('button', name='设置', exact=True).click()
    page.get_by_role('button', name='学习设置').click()
    page.get_by_label('打开生词本时进入').select_option('review')
    page.get_by_role('button', name='保存学习计划').click()
    expect(page.get_by_role('status').filter(has_text='下次打开生词本')).to_be_visible()
    assert page.evaluate("dictationTest.preference('vocabulary-study-plan').defaultMode") == 'review'
    expect(panel).to_be_visible()
    page.get_by_role('button', name='关闭', exact=True).click()
    page.get_by_role('link', name='词表', exact=True).click()
    page.get_by_label('选择词书').select_option('list:test')
    page.get_by_role('button', name='更多', exact=True).click()
    page.get_by_role('menuitem', name='听写当前词表').click()
    expect(panel.locator('dialog[open]').get_by_label('专用词表')).to_be_checked()
    start_round(panel)
    assert queue_ids(page) == ['second']
    expect(prompt).to_contain_text('词表专属释义')
    panel.get_by_role('button', name='返回', exact=True).click()
    expect(panel.locator('dialog[open]')).to_have_count(0)
    open_pool(panel, 'listeningMistakes')


def check_scoped_retry(page, panel, prompt):
    page.get_by_role('link', name='词表', exact=True).click()
    page.get_by_label('选择词书').select_option('list:test')
    page.get_by_text('整理与练习', exact=True).click()
    page.get_by_role('button', name='听写所选范围').click()
    expect(prompt).to_contain_text('词表专属释义')
    type_answer(prompt, 'wrong')
    type_answer(prompt, 'cedar')
    type_answer(prompt, 'cedar')
    panel.get_by_role('button', name='再练错词（1）').click()
    expect(prompt.get_by_role('textbox')).to_be_visible()
    page.wait_for_function("dictationTest.snapshot()?.pool?.kind === 'scoped' && dictationTest.snapshot()?.index === 0")
    switch_to_review_and_back(page)
    panel.get_by_role('button', name='继续', exact=True).click()
    expect(prompt.get_by_role('textbox')).to_be_visible()
    expect(prompt).to_contain_text('词表专属释义')


def check_scope_removed(page, panel, prompt, definition='词表专属释义'):
    page.wait_for_function('dictationTest.snapshot()?.outbox.length === 0')
    assert page.evaluate('dictationTest.requests.map(row => row.requestId)') == ['old-answer']
    panel.get_by_role('button', name='继续', exact=True).click()
    expect(prompt).to_contain_text(definition)
    assert queue_ids(page) == ['second']
    assert page.evaluate('dictationTest.snapshot().restIds') == []
    type_answer(prompt, 'cedar')
    summary = panel.locator('[data-dictation-summary]')
    expect(summary).to_be_visible()
    expect(summary.get_by_role('button', name='下一批')).to_have_count(0)


def check_favorite_removed(page, panel, prompt):
    check_scope_removed(page, panel, prompt, definition='雪松')


def check_book_practice(page, panel, prompt):
    page.get_by_role('link', name='词表', exact=True).click()
    page.get_by_text('整理与练习', exact=True).click()
    first = page.locator('[data-vocab-row]').filter(has_text='blueberry')
    first.locator('.vrow__toggle').click()
    first.get_by_label('blueberry 的重要度').select_option('3')
    expect(first.get_by_label('blueberry 的重要度')).to_be_enabled()
    first.get_by_role('button', name='拼写易错', exact=True).click()
    expect(first.get_by_role('button', name='拼写易错', exact=True)).to_have_attribute('aria-pressed', 'true')
    page.locator('[data-vocab-filters]').click()  # the default 1280x720 window folds the filters
    page.get_by_label('重要度', exact=True).select_option(label='3')
    expect(page.locator('[data-vocab-row]')).to_have_count(1)
    page.get_by_role('button', name='英译汉划卡').click()
    cards = page.get_by_role('region', name='英译汉划卡')
    expect(cards.get_by_text('blueberry', exact=True)).to_be_visible()
    expect(cards.get_by_text('n. 蓝莓', exact=True)).to_have_count(0)
    cards.get_by_role('button', name='显示释义').click()
    expect(cards.get_by_text('n. 蓝莓', exact=True)).to_be_visible()
    cards.get_by_role('button', name='不认识').click()
    expect(cards).to_contain_text('本轮错词 1 个')
    assert page.evaluate('dictationTest.ratings.map(r => [r.itemId, r.grade, r.final])') == [['first', 0, True]]
    cards.get_by_role('button', name='关闭', exact=True).click()
    page.get_by_text('整理与练习', exact=True).click()
    page.get_by_role('button', name='词表错题本').click()
    mistakes = page.get_by_role('region', name='词表错题本')
    mistakes.get_by_role('combobox').select_option('recognition')
    expect(mistakes).to_contain_text('错误 1 次')
    expect(mistakes).to_contain_text('答对 0 / 1')
    mistakes.get_by_role('button', name='关闭', exact=True).click()
    page.get_by_text('整理与练习', exact=True).click()
    page.get_by_role('button', name='听写所选范围').click()
    expect(prompt).to_be_visible()
    assert queue_ids(page) == ['first']
    panel.get_by_role('button', name='节奏听写').click()
    expect(panel.get_by_text('节奏得分 0')).to_be_visible()


def check_book_tools(page, panel, prompt):
    page.get_by_role('link', name='词表', exact=True).click()
    page.get_by_text('整理与练习', exact=True).click()
    page.locator('[data-vocab-filters]').click()
    page.get_by_label('主题', exact=True).select_option(label='场景词')
    page.get_by_role('button', name='单词地图').click()
    expect(page.locator('.word-map')).to_contain_text('场景词')
    page.get_by_role('button', name='同替配对').click()
    match = page.get_by_role('region', name='同替配对')
    match.get_by_role('button', name='blueberry').click()
    match.get_by_role('button', name='cedar').click()
    expect(match).to_contain_text('本组完成')
    match.get_by_role('button', name='关闭', exact=True).click()
    page.get_by_text('整理与练习', exact=True).click()
    page.get_by_role('button', name='单词编故事').click()
    story = page.get_by_role('region', name='单词编故事')
    expect(story.get_by_role('list')).to_contain_text('blueberry')
    story.get_by_role('button', name='生成故事').click()
    expect(story).to_contain_text('A blueberry grew next to a cedar.')
    assert sorted(page.evaluate('dictationTest.storyTerms')) == ['blueberry', 'cedar']


def check_known_from_mistake_book(page, panel, prompt):
    expect(panel.locator('[data-dictation-pool="listeningMistakes"]')).to_be_enabled()
    page.locator('#vocabulary-dictation-tab-mistakes').click()
    card = page.locator('.mcard[data-item-id="first"]')
    card.get_by_role('checkbox').check()
    page.get_by_role('button', name='标熟', exact=True).click()
    page.get_by_role('dialog', name='标熟').get_by_role('button', name='确定', exact=True).click()
    expect(card).to_have_count(0)
    page.get_by_role('tab', name='练习', exact=True).click()
    start_round(panel)
    assert queue_ids(page) == ['second']


def check_favorites_from_mistake_book(page, panel, prompt):
    expect(panel.locator('[data-dictation-pool="favorites"]')).to_be_enabled()
    page.locator('#vocabulary-dictation-tab-mistakes').click()
    page.locator('.mcard[data-item-id="second"]').get_by_role('checkbox').check()
    page.get_by_role('button', name='收藏', exact=True).click()
    page.wait_for_function("""dictationTest.preference('vocabulary-custom-lists')
        .find(list => list.id === 'list:dictation-favorites').members.includes('second')""")
    page.get_by_role('tab', name='练习', exact=True).click()
    open_pool(panel, 'favorites')
    start_round(panel)
    assert queue_ids(page) == ['first', 'second']


def check_loop_tip_pauses(page, panel, prompt):
    start_round(panel)
    type_answer(prompt, 'wrong')
    tip = panel.locator('.stage__tip')
    expect(tip).to_be_visible()
    page.wait_for_function('dictationTest.requests.length === 1')
    page.wait_for_timeout(2400)
    assert page.evaluate('dictationTest.requests.length') == 1
    tip.get_by_role('button').click()
    type_answer(prompt, 'cedar')
    page.wait_for_function('dictationTest.requests.length === 2')
    assert page.evaluate('dictationTest.requests[1].skipped') is False


def check_replay_countdown(page, panel, prompt):
    start_round(panel)
    page.wait_for_function("dictationTest.speaks.length === 1")
    prompt.get_by_role('button', name='播放词音').click()
    page.wait_for_function("dictationTest.speaks.length >= 2")
    page.wait_for_function("dictationTest.requests.length >= 1")
    first = page.evaluate('dictationTest.requests[0]')
    assert first['itemId'] == 'first' and first['skipped'] is True


def check_stats_global_review(page, panel, prompt):
    expect(panel.locator('[data-dictation-pool="listeningMistakes"]')).to_be_visible()
    assert page.evaluate("dictationTest.preference('vocabulary-active-list')") == 'list:test'
    page.get_by_role('tab', name='统计', exact=True).click()
    accuracy = page.get_by_text('今日正确率 80%', exact=True)
    mistakes = page.get_by_role('button', name='待清错词 2', exact=True)
    expect(accuracy).to_be_visible()
    indicators = [item.bounding_box() for item in (accuracy, mistakes)]
    assert abs((indicators[0]['y'] + indicators[0]['height'] / 2)
               - (indicators[1]['y'] + indicators[1]['height'] / 2)) <= 1, indicators
    charts = page.locator('.dictation-stats__card').filter(has=page.locator('figure')).all()
    assert len(charts) == 2
    first, second = (chart.bounding_box() for chart in charts)
    assert first['x'] + first['width'] < second['x'] and first['y'] == second['y'], (first, second)
    page.get_by_role('button', name='去复习 (1词)', exact=True).click()
    expect(page.locator('.vocab-session__term')).to_have_text('blueberry')
    assert page.evaluate("dictationTest.preference('vocabulary-active-list')") == 'all'


CHECKS = {
    'hidden-word-list': check_hidden_word_list,
    'coded-retry': check_coded_retry,
    'retry-batches': check_retry_batches,
    'stats-global-review': check_stats_global_review,
    'replay-countdown': check_replay_countdown,
    'favorites-from-mistake-book': check_favorites_from_mistake_book,
    'loop-tip-pauses': check_loop_tip_pauses,
    'known-from-mistake-book': check_known_from_mistake_book,
    'typed-flow': check_typed_flow, 'lost-reply': check_lost_reply, 'choice-flow': check_choice_flow,
    'mixed-retype': check_mixed_retype, 'hidden-practice': check_hidden_practice, 'hidden-walkman': check_hidden_walkman,
    'chapter-pool': check_chapter_pool, 'management-entry': check_management_entry, 'scoped-retry': check_scoped_retry,
    'scope-removed': check_scope_removed, 'favorite-removed': check_favorite_removed,
    'book-practice': check_book_practice,
    'book-tools': check_book_tools,
}


def verify(base_url):
    with sync_playwright() as playwright, playwright.chromium.launch() as browser:
        for scenario in SCENARIOS:
            page = browser.new_page(reduced_motion='reduce')
            page.add_init_script(DICTATION_MOCK)
            page.goto(f'{base_url.rstrip("/")}/?scenario={scenario}#/vocabulary')
            panel = page.locator('[data-vocab-dictation]')
            CHECKS[scenario](page, panel, panel.locator('[data-dictation-prompt]'))
            page.close()
            print(f'{scenario}: passed')
        for scenario in ('list-switch', 'terminal-replay'):
            verify_review_resume(browser, base_url, scenario)
        check_sub_navigation(browser, base_url)


REVIEW_MOCK = '''
    const scenario = new URLSearchParams(location.search).get('scenario');
    const terminal = scenario === 'terminal-replay';
    const word = (id, term) => ({id, term, normalizedTerm:term, definition:term, tags:[]});
    const first = word('first', 'blueberry');
    const second = word('second', 'cedar');
    const other = word('other', 'hazelnut');
    const listId = 'list:a';
    const key = 'vocabulary-session:' + listId;
    const store = new Map([
        ['vocabulary-study-plan', {defaultMode:'review'}],
        ['vocabulary-active-list', listId],
        ['vocabulary-custom-lists', [
            {id:listId, title:'词表 A', members:terminal ? ['first'] : ['first','second']},
            {id:'list:b', title:'词表 B', members:['other']},
        ]],
    ]);
    const review = {stability:1, difficulty:5, intervalDays:1, lastReviewedAt:'2000-01-01T00:00:00Z',
        dueAt:'2000-01-02T00:00:00Z', lastGrade:2, correctCount:0, lapses:0};
    first.review = review;
    const finalAnswer = {requestId:'terminal-request', itemId:'first', listId,
        sessionId:'saved-round', answeredAt:'2000-01-02T12:00:00Z', recognition:3, grade:3,
        spellingAnswer:'blueberry', spellingMisses:0, skipped:false, cycleType:null,
        intraCycles:0, final:true, intraGrades:[]};
    if (terminal) store.set(key, {version:1, sessionId:'saved-round', batchSize:24, batchNumber:1,
        batchTotal:1, batchCompleted:1, dueTotal:1, freshTotal:0, duePending:1, batchIds:['first'],
        completedIds:['first'], batch:[], backlog:[], stats:{wrong:0,hard:0,good:0,easy:1},
        outcomes:{correct:1,near:0,wrong:0}, batchOutcomes:{correct:1,near:0,wrong:0}, pending:[finalAnswer]});
    const fixture = window.reviewTest = {requests:[], snapshot:() => store.get(key)};
    const ok = data => ({ok:true, data});
    const invoke = async (command, args) => {
        switch (command) {
        case 'list_settings':
            return ok(args.namespace === 'frontend-preferences' ? [...store].map(([key,value]) => ({key,value})) : []);
        case 'upsert_setting':
            if (args.cmd.namespace === 'frontend-preferences') store.set(args.cmd.key, args.cmd.value);
            return ok(args.cmd);
        case 'vocab_list': return ok([first, second, other].slice(args.offset, args.offset + args.limit));
        case 'vocab_list_metadata': case 'vocab_initialize_core': return [];
        case 'vocab_record_answer': {
            const cmd = args.cmd;
            fixture.requests.push(cmd);
            if (terminal && fixture.requests.length === 1) return {ok:false, error:{code:'test.lost_reply'}};
            const accept = () => {
                const item = [first, second, other].find(entry => entry.id === cmd.itemId);
                const scheduled = cmd.cycleType === null;
                if (scheduled) item.review = {...review, lastReviewedAt:'2000-01-02T00:00:00Z',
                    dueAt:'2100-01-01T00:00:00Z', correctCount:1};
                return ok({answerId:cmd.requestId, item:{...item}, scheduled});
            };
            if (terminal) return new Promise(resolve => { fixture.acknowledge = () => resolve(accept()); });
            return accept();
        }
        default: return ok([]);
        }
    };
    window.__TAURI_INTERNALS__ = {invoke};
    window.__TAURI__ = {core:{invoke}};
'''


def check_sub_navigation(browser, base_url):
    """Every entry marks itself, from any other entry and from old deep links."""
    page = browser.new_page(reduced_motion='reduce')
    try:
        page.add_init_script(REVIEW_MOCK)
        page.goto(f'{base_url.rstrip("/")}/#/vocabulary?from=more')
        current = page.locator('.nav-sub-item[aria-current="page"]')
        expect(page).to_have_url(re.compile(r'#/vocabulary\?from=more&mode=review$'))
        expect(current).to_have_text('复习')
        expect(page.locator('[data-tour="vocabulary-settings"]')).to_be_enabled()
        entries = ('study', 'dictation', 'paraphrase', 'words')
        for start in entries:
            for target in entries:
                page.locator(f'[data-tour="nav-sub-{start}"]').click()
                page.locator(f'[data-tour="nav-sub-{target}"]').click()
                expect(current).to_have_count(1)
                expect(current).to_have_attribute('data-tour', f'nav-sub-{target}')
        page.goto(f'{base_url.rstrip("/")}/#/vocabulary?readingSources=1')
        expect(current).to_have_attribute('data-tour', 'nav-sub-words')
        print('sub-navigation: passed')
    finally:
        page.close()


def verify_review_resume(browser, base_url, scenario):
    page = browser.new_page(reduced_motion='reduce')
    try:
        page.add_init_script(REVIEW_MOCK)
        page.goto(f'{base_url.rstrip("/")}/?scenario={scenario}#/vocabulary')
        panel = page.locator('.vocab-session')
        term = panel.locator('.vocab-session__term')
        ratings = panel.locator('.vocab-session__ratings')

        def switch_list(list_id, title):
            page.get_by_role('button', name='设置', exact=True).click()
            dialog = page.locator('#vocabulary-settings-dialog')
            dialog.get_by_role('button', name='切换词表', exact=True).click()
            dialog.get_by_label('切换学习词库').select_option(list_id)
            expect(page.locator('.vocabulary-head .section-meta')).to_contain_text(title)
            dialog.get_by_role('button', name='关闭', exact=True).click()

        def answer(spelling, rating, next_label):
            ratings.get_by_role('button', name=rating, exact=True).click()
            panel.get_by_role('textbox', name='拼写单词').fill(spelling)
            panel.locator('.vocab-session__form').get_by_role('button', name='确认').click()
            panel.get_by_role('button', name=next_label).click()

        if scenario == 'list-switch':
            expect(term).to_have_text('blueberry')
            answer('blueberry', '很熟 1', '下一词')
            expect(term).to_have_text('cedar')
            answer('cedar', '认识 2', '下一词')
            page.wait_for_function("reviewTest.snapshot()?.batch[0]?.cycleType === 'normal' && !reviewTest.snapshot().pending.length")
            saved = page.evaluate('reviewTest.snapshot()')
            assert saved['stats']['easy'] == 1 and saved['batch'][0]['intraGrades'] == [2]
            switch_list('list:b', '词表 B')
            expect(term).to_have_text('hazelnut')
            switch_list('list:a', '词表 A')
            expect(term).to_have_text('cedar')
            expect(panel.get_by_role('progressbar')).to_have_attribute('aria-valuenow', '1')
            assert page.evaluate('reviewTest.snapshot()') == saved
        else:
            retry = panel.get_by_role('button', name='重试保存')
            done = panel.get_by_role('button', name='完成', exact=True)
            expect(retry).to_be_visible()
            expect(panel.get_by_role('heading', name='本轮复习结束')).to_be_visible()
            expect(ratings).to_have_count(0)
            expect(done).to_be_disabled()
            retry.click()
            page.wait_for_function('!!reviewTest.acknowledge')
            expect(ratings).to_have_count(0)
            expect(done).to_be_disabled()
            page.evaluate('reviewTest.acknowledge()')
            expect(done).to_be_enabled()
            done.click()
            switch_list('list:b', '词表 B')
            expect(term).to_have_text('hazelnut')
            switch_list('list:a', '词表 A')
            expect(panel).to_have_count(0)
            assert page.evaluate('reviewTest.requests.map(entry => entry.requestId)') == ['terminal-request'] * 2
            assert page.evaluate('reviewTest.snapshot()') is None
        print(f'{scenario}: passed')
    finally:
        page.close()


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('base_url', nargs='?', default=os.environ.get('VOCABULARY_DICTATION_BASE_URL'))
    args = parser.parse_args()
    if not args.base_url:
        parser.error('provide a base URL or set VOCABULARY_DICTATION_BASE_URL')
    verify(args.base_url)
