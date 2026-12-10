"""Exercise local dictation and review recovery against deterministic IPC."""
import argparse

from playwright.sync_api import expect, sync_playwright


def verify(base_url):
    with sync_playwright() as playwright, playwright.chromium.launch() as browser:
        for scenario in ('lost-reply', 'deleted-receipt', 'deleted-missing', 'invalid-spelling',
                         'chapter-pool', 'management-entry', 'native-audio', 'native-audio-only'):
            page = browser.new_page(reduced_motion='reduce')
            page.add_init_script('''
                const scenario = new URLSearchParams(location.search).get('scenario');
                const snapKey = 'vocabulary-dictation-session';
                const store = new Map([
                    ['vocabulary-study-plan', {defaultMode:'dictation'}],
                    ['vocabulary-active-list', 'all'],
                    ['vocabulary-custom-lists', [{id:'list:test', title:'专用词表', members:['second']}]],
                ]);
                const word = (id, term) => ({id,term,normalizedTerm:term,definition:'secret definition',
                    phonetic:'secret IPA',example:'secret example',tags:['listening-spelling']});
                const first = word('first', 'blueberry');
                const second = word('second', 'cedar');
                const deleted = scenario.startsWith('deleted-');
                const invalid = scenario === 'invalid-spelling';
                const nativeAudio = scenario.startsWith('native-audio');
                const items = deleted ? [second] : [first, second];
                const outcome = correct => ({ok:true,data:{answerId:'old-request',correct}});
                const ok = data => ({ok:true,data});
                if (deleted || invalid) store.set(snapKey, {version:1,sessionId:'old-session',title:'词池',
                    remaining:['first','second'],counts:{correct:0,wrong:0,skipped:0},missed:[],
                    feedback:null,pending:{itemId:'first',sessionId:'old-session',requestId:'old-request',
                    spellingAnswer:invalid ? '汉'.repeat(171) : 'blueberry',skipped:false,answeredAt:'2026-12-01T00:00:00Z'}});
                Math.random = () => 0.9999;
                window.dictationTest = {requests:[], speaks:[], voices:[], localVoice:true, cancels:0, srs:[], snapshot:() => store.get(snapKey),
                    preference:key => store.get(key)};
                const fixture = window.dictationTest;
                fixture.utterances = [];
                fixture.audioEvents = [];
                fixture.audioRequests = [];
                fixture.enumerations = 0;
                fixture.localVoice = !nativeAudio;
                Object.defineProperty(window, 'speechSynthesis', {value:{
                    getVoices:() => {
                        fixture.enumerations++;
                        return [{lang:'en-US',localService:false},
                            ...(fixture.localVoice ? [{lang:'en-GB',localService:true}] : [])];
                    },
                    speak:utterance => {
                        fixture.utterances.push(utterance);
                        fixture.speaks.push(utterance.text);
                        fixture.voices.push(utterance.voice?.lang);
                    },
                    cancel:() => fixture.cancels++,
                }});
                window.SpeechSynthesisUtterance = scenario === 'native-audio-only' ? undefined
                    : function(text){ this.text = text; };
                let audioSequence = 0;
                window.AudioContext = class {
                    id = ++audioSequence;
                    state = 'suspended';
                    destination = {};
                    async resume() {
                        this.state = 'running';
                        fixture.audioEvents.push(['resume', this.id, navigator.userActivation.isActive]);
                    }
                    async decodeAudioData(wav) {
                        fixture.audioEvents.push(['decode', this.id]);
                        if (new TextDecoder().decode(wav) !== 'RIFF-fake-WAV') throw new Error('Expected a WAV');
                        return {};
                    }
                    createBufferSource() {
                        const id = this.id;
                        return {
                            start:() => fixture.audioEvents.push(['start',id]),
                            stop:() => fixture.audioEvents.push(['stop',id]),
                            connect:() => {},
                            disconnect:() => fixture.audioEvents.push(['disconnect',id])
                        };
                    }
                    async close() {
                        this.state = 'closed';
                        fixture.audioEvents.push(['close',this.id]);
                    }
                };
                const invoke = async (command, args) => {
                    switch (command) {
                    case 'list_settings':
                        return ok(args.namespace === 'frontend-preferences'
                            ? [...store].map(([key,value]) => ({key,value})) : []);
                    case 'upsert_setting':
                        if (args.cmd.namespace === 'frontend-preferences') store.set(args.cmd.key, args.cmd.value);
                        return ok(args.cmd);
                    case 'vocab_list': return ok(items.slice(args.offset, args.offset + args.limit));
                    case 'vocab_books':
                        return [{id:'plot',title:'听写课本'}];
                    case 'vocab_book_units':
                        return [{id:'a',title:'A 章'},{id:'b',title:'B 章'}];
                    case 'vocab_book_words':
                        return args.offset ? [] : args.unitId === 'a' ? [first] : [first, second];
                    case 'vocab_dictation_mistakes':
                        return ok([{itemId:'first',wrongCount:1},{itemId:'second',wrongCount:2}]);
                    case 'vocab_dictation_word_audio':
                        if (!nativeAudio) return ok(null);
                        fixture.audioRequests.push(args.term);
                        if (fixture.audioRequests.length === 1)
                            return new Promise(resolve => { fixture.releaseAudio = () => resolve(ok(btoa('RIFF-fake-WAV'))); });
                        return ok(btoa('RIFF-fake-WAV'));
                    case 'vocab_record_answer':
                        fixture.srs.push(args.cmd);
                        return ok(null);
                    case 'vocab_record_dictation_answer': {
                        const cmd = args.cmd;
                        fixture.requests.push(cmd);
                        if (scenario === 'deleted-receipt') return outcome(true);
                        if (scenario === 'deleted-missing') return {ok:false,error:{code:'vocab.dictation_item_missing'}};
                        if (invalid && cmd.requestId === 'old-request')
                            return {ok:false,error:{code:'vocab.dictation_invalid_spelling'}};
                        const result = ok({answerId:cmd.requestId,correct:cmd.skipped ? null : cmd.spellingAnswer === 'blueberry'});
                        if (scenario === 'lost-reply' && fixture.requests.length === 1)
                            return new Promise(resolve => { fixture.release = () => resolve(result); });
                        return result;
                    }
                    case 'vocab_list_reviews': case 'vocab_list_metadata': case 'vocab_initialize_core': return [];
                    default: return ok([]);
                    }
                };
                window.__TAURI_INTERNALS__ = {invoke};
                window.__TAURI__ = {core:{invoke}};
            ''')
            page.goto(f'{base_url.rstrip("/")}/?scenario={scenario}#/vocabulary')
            panel = page.locator('[data-vocab-dictation]')
            prompt = panel.locator('[data-dictation-prompt]')
            feedback = panel.locator('[data-dictation-feedback]')
            if scenario.startswith('deleted-'):
                expect(prompt).to_be_visible()
                assert page.evaluate('dictationTest.requests[0].requestId') == 'old-request'
                expect(panel).to_contain_text('1 / 2' if scenario == 'deleted-receipt' else '0 / 1')
                expect(panel).not_to_contain_text('blueberry')
                assert page.evaluate('dictationTest.snapshot().pending') is None
                page.close()
                print(f'{scenario}: passed')
                continue

            if scenario == 'invalid-spelling':
                expect(prompt).to_be_visible()
                expect(prompt.get_by_role('textbox')).to_have_value('汉' * 171)
                assert page.evaluate('dictationTest.snapshot().pending') is None
                assert page.evaluate('dictationTest.snapshot().remaining') == ['first','second']
                prompt.get_by_role('button', name='提交拼写').click()
                expect(panel.get_by_role('alert')).to_contain_text('拼写太长')
                assert page.evaluate('dictationTest.requests.length') == 1
                assert page.evaluate('dictationTest.snapshot().pending') is None
                prompt.get_by_role('textbox').fill('blueberry')
                prompt.get_by_role('button', name='提交拼写').click()
                expect(feedback).to_contain_text('拼写正确')
                assert page.evaluate('dictationTest.requests.length') == 2
                page.close()
                print(f'{scenario}: passed')
                continue

            if scenario == 'management-entry':
                page.get_by_role('button', name='设置', exact=True).click()
                page.get_by_role('button', name='学习设置').click()
                page.get_by_label('打开生词本时进入').select_option('review')
                page.get_by_role('button', name='保存学习计划').click()
                expect(page.get_by_role('status').filter(has_text='下次打开生词本')).to_be_visible()
                assert page.evaluate("dictationTest.preference('vocabulary-study-plan').defaultMode") == 'review'
                expect(panel).to_be_visible()
                page.get_by_role('button', name='返回设置', exact=True).click()
                page.get_by_role('button', name='查看词表', exact=True).click()
                page.get_by_role('button', name='听写收藏 blueberry').click()
                expect(page.get_by_role('button', name='听写收藏 blueberry')).to_have_attribute('aria-pressed', 'true')
                page.get_by_label('选择词书').select_option('list:test')
                page.get_by_role('button', name='听写当前词表').click()
                expect(panel.get_by_label('听写词池')).to_have_value('lists')
                expect(panel.get_by_label('专用词表')).to_be_checked()
                panel.get_by_role('button', name='开始听写').click()
                expect(prompt).to_be_visible()
                assert page.evaluate('dictationTest.snapshot().remaining') == ['second']
                page.close()
                print(f'{scenario}: passed')
                continue

            if scenario == 'chapter-pool':
                review = page.locator('.vocab-session')
                page.get_by_role('button', name='复习', exact=True).click()
                expect(review).to_be_visible()
                review.get_by_role('button', name='朗读 blueberry').click()
                cancels_before_dictation = page.evaluate('dictationTest.cancels')
                page.get_by_role('button', name='听写', exact=True).click()
                expect(review).to_have_count(0)
                assert page.evaluate('dictationTest.cancels') == cancels_before_dictation + 1
                panel.get_by_label('听写词池').select_option('lists')
                panel.get_by_label('全部生词').uncheck()
                panel.get_by_label('查看词书章节').select_option('plot')
                panel.get_by_label('A 章').check()
                panel.get_by_label('B 章').check()
            panel.get_by_role('button', name='开始听写').click()
            expect(prompt).to_be_visible()
            expect(panel).to_contain_text('0 / 2')
            assert page.evaluate('dictationTest.snapshot().remaining') == ['first','second']
            assert not any(secret in prompt.inner_html() for secret in ('blueberry', 'secret example', 'secret IPA'))
            if scenario.startswith('native-audio'):
                assert page.evaluate('dictationTest.enumerations') == (0 if scenario == 'native-audio-only' else 1)
                if scenario == 'native-audio':
                    page.evaluate('dictationTest.localVoice = true')
                    prompt.get_by_role('button', name='播放词音').click()
                    page.evaluate("dictationTest.utterances.at(-1).onerror({error:'audio-hardware'})")
                    expect(prompt.get_by_role('status')).to_contain_text('系统英语语音暂不可用')
                    prompt.get_by_role('button', name='播放词音').click()
                    page.evaluate('dictationTest.localVoice = false')
                prompt.get_by_role('button', name='播放词音').click()
                page.wait_for_function('!!dictationTest.releaseAudio')
                assert page.evaluate('dictationTest.audioEvents[0]') == ['resume', 1, True]
                if scenario == 'native-audio':
                    page.evaluate('dictationTest.releaseAudio()')
                    page.wait_for_function("dictationTest.audioEvents.some(([what,id]) => what === 'start' && id === 1)")
                    page.evaluate("dictationTest.utterances.at(-1).onerror({error:'audio-hardware'})")
                    expect(prompt.get_by_role('status')).to_have_count(0)
                prompt.get_by_role('button', name='跳过').click()
                feedback.get_by_role('button', name='下一词').click()
                expect(prompt).to_be_visible()
                prompt.get_by_role('button', name='播放词音').click()
                page.wait_for_function("dictationTest.audioEvents.some(([what,id]) => what === 'start' && id === 2)")
                if scenario == 'native-audio-only':
                    page.evaluate('dictationTest.releaseAudio()')
                assert page.evaluate('dictationTest.audioRequests') == ['blueberry', 'cedar']
                starts = [2] if scenario == 'native-audio-only' else [1, 2]
                assert page.evaluate("dictationTest.audioEvents.filter(([what])=>what === 'start')") == [['start', id] for id in starts]
                assert page.evaluate("dictationTest.audioEvents.some(([what,id])=>what === 'close' && id === 1)")
                assert page.evaluate('dictationTest.speaks') == ([] if scenario == 'native-audio-only' else ['blueberry'] * 2)
                page.get_by_role('button', name='复习', exact=True).click()
                expect(prompt).to_have_count(0)
                assert page.evaluate("dictationTest.audioEvents.filter(([what,id])=>id === 2 && ['stop','disconnect','close'].includes(what))") == [
                    ['stop', 2], ['disconnect', 2], ['close', 2]]
                page.close()
                print(f'{scenario}: passed')
                continue
            page.evaluate('dictationTest.localVoice = false')
            prior_spoken = page.evaluate('dictationTest.speaks.length')
            prompt.get_by_role('button', name='播放词音').click()
            expect(prompt.get_by_role('status')).to_contain_text('本地英语语音暂不可用')
            assert page.evaluate('dictationTest.speaks.length') == prior_spoken
            page.evaluate('dictationTest.localVoice = true')
            prompt.get_by_role('button', name='播放词音').click()
            assert page.evaluate('dictationTest.speaks.at(-1)') == 'blueberry'
            assert page.evaluate('dictationTest.voices.at(-1)') == 'en-GB'
            prompt.get_by_role('textbox').fill('wrong')
            prompt.get_by_role('button', name='提交拼写').click()
            if scenario == 'lost-reply':
                page.wait_for_function('!!dictationTest.release')
                page.get_by_role('link', name='历史', exact=True).click()
                expect(panel).to_have_count(0)
                page.get_by_role('link', name='生词', exact=True).click()
            expect(feedback).to_contain_text('blueberry')
            expect(feedback).to_contain_text('secret IPA')
            expect(feedback).to_contain_text('secret example')
            feedback.get_by_role('button', name='收藏词').click()
            expect(feedback.get_by_role('button', name='已收藏')).to_have_attribute('aria-pressed', 'true')
            feedback.get_by_role('button', name='下一词').click()
            expect(prompt).to_be_visible()
            prompt.get_by_role('button', name='播放词音').click()
            if scenario == 'lost-reply':
                counters = page.evaluate('[dictationTest.speaks.at(-1), dictationTest.cancels]')
                assert counters[0] == 'cedar'
                page.evaluate('dictationTest.release()')
                page.wait_for_function('dictationTest.requests.length === 2')
                assert page.evaluate('dictationTest.requests[0].requestId === dictationTest.requests[1].requestId')
                assert page.evaluate('dictationTest.snapshot().feedback') is None
                assert page.evaluate('dictationTest.cancels') == counters[1]
            prompt.get_by_role('button', name='跳过').click()
            feedback.get_by_role('button', name='查看本轮结果').click()
            expect(panel.locator('[data-dictation-summary]')).to_contain_text('答对 0 · 错误 1 · 跳过 1')
            panel.get_by_role('button', name='重试本轮错词（1）').click()
            expect(prompt).to_be_visible()
            assert page.evaluate('dictationTest.snapshot().remaining') == ['first']
            assert page.evaluate('dictationTest.srs.length') == 0
            panel.get_by_role('button', name='换词池').click()
            panel.get_by_label('听写词池').select_option('dictationMistakes')
            panel.get_by_label('至少写错').select_option('2')
            panel.get_by_role('button', name='开始听写').click()
            expect(prompt).to_be_visible()
            assert page.evaluate('dictationTest.snapshot().remaining') == ['second']
            panel.get_by_role('button', name='换词池').click()
            panel.get_by_label('听写词池').select_option('favorites')
            panel.get_by_role('button', name='开始听写').click()
            expect(prompt).to_be_visible()
            assert page.evaluate('dictationTest.snapshot().remaining') == ['first']
            page.close()
            print(f'{scenario}: passed')
        for scenario in ('list-switch', 'terminal-replay'):
            verify_review_resume(browser, base_url, scenario)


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
    const reviews = new Map([['first', {lastReviewedAt:'2000-01-01', dueAt:'2000-01-02'}]]);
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
        case 'vocab_list_reviews': return [...reviews].map(([itemId, review]) => ({listId, itemId, review}));
        case 'vocab_list_metadata': case 'vocab_initialize_core': return [];
        case 'vocab_record_answer': {
            const cmd = args.cmd;
            fixture.requests.push(cmd);
            if (terminal && fixture.requests.length === 1) return {ok:false, error:{code:'test.lost_reply'}};
            const accept = () => {
                if (!cmd.final) return ok({answerId:cmd.requestId, item:null});
                const review = {lastReviewedAt:'2000-01-02', dueAt:'2100-01-01', correctCount:1};
                reviews.set(cmd.itemId, review);
                return ok({answerId:cmd.requestId, item:{...first, review}});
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
    parser.add_argument('base_url')
    verify(parser.parse_args().base_url)
