"""Read-only UI verification against an existing Jiufen listening attempt."""
import argparse
import json
import os
import shutil
import tempfile
from pathlib import Path

from packaged_tauri_flow import (
    Driver, ROOT, pick_ports, require, select_native_driver, stage_test_runtime,
    start_tauri_driver, stop_process, wait_for_value, wait_for_vue,
)
from jiufen_material_live import invoke


def blind_fixture(base_url):
    """Exercise the Jiufen review contract with deterministic IPC and clock."""
    from playwright.sync_api import expect, sync_playwright

    with sync_playwright() as playwright, playwright.chromium.launch() as browser:
        page = browser.new_page()
        page.add_init_script('''
            const assetId = 'jiufen-native-listening-blind-fixture';
            const queueNativeId = 'jiufen-native-listening-queue-single-part';
            const queueAssets = [
                {id:'queue-local-a', title:'A Local P1', parts:['P1'], category:'P1'},
                {id:'queue-local-excluded', title:'B Local P2', parts:['P2'], category:'P2'},
                {id:'queue-local-final', title:'D Local P1', parts:['P1'], category:'P1'}
            ];
            const attemptId = 'blind-fixture-attempt';
            const questions = [1, 2, 3, 4].map(n => `q${n}`);
            const answerKey = Object.fromEntries(questions.map(id => [id, `REAL-KEY-${id}`]));
            const groups = questions.map((id, i) => ({groupId:id, kind:'sentence_completion',
                section:i < 2 ? 1 : i, questionIds:[id], leadHtml:`Question ${i+1}`,
                bodyHtml:`<p>Fixture question ${i+1} <input type="text" name="${id}" value="DRAFT-${id}"
                    aria-label="REAL-KEY-${id}" placeholder="${i+1}"><span class="option-correct" aria-label="REAL-KEY-${id}">Option label</span></p>`}));
            const part = (section, sentences) => ({id:`p${section}`, section, paragraphs:[{id:`p${section}-a`, sentences}]});
            const sentence = (id, startSeconds, endSeconds) => ({id, startSeconds, endSeconds, text:`Transcript secret ${id}`});
            const studyMaterial = {
                parts:[part(1,[sentence('p1-s1',12,16),sentence('p1-s2',null,null),sentence('p1-extra',50,53)]),
                       part(2,[sentence('p2-s1',23,26)]),part(3,[sentence('p3-s1',37,40)])],
                questions:{q1:{partId:'p1',sentenceIds:['p1-s1']},q2:{partId:'p1',sentenceIds:['p1-s2']},
                           q3:{partId:'p2',sentenceIds:['p2-s1']},q4:{partId:'p3',sentenceIds:['p3-s1']}}
            };
            const payload = {meta:{title:'Blind fixture'},questionOrder:questions,questionGroups:groups,
                questionDisplayMap:{q1:'1',q2:'2',q3:'11',q4:'21'}};
            const attempt = {id:attemptId, assetId, titleSnapshot:'Blind fixture', status:'completed',
                activity:'listening', questionCount:4, correctCount:0,
                answers:questions.map(questionId => ({questionId,answer:`USER-ANSWER-${questionId}`,isCorrect:false}))};
            window.fixtureSubmitCalls = 0;
            window.fixtureSharedTrack = new URLSearchParams(location.search).get('fixture') === 'shared';
            window.fixtureIpc = [];
            window.fixtureOpens = [];
            window.fixtureFlags = [];
            const savedAttempts = new Map();
            const flags = new Map();
            const assetTitle = id => id === queueNativeId ? 'C Online P1' : queueAssets.find(entry => entry.id === id)?.title;
            const singlePart = id => ({...payload, meta:{title:assetTitle(id)}, questionOrder:['q1'], questionGroups:groups.slice(0,1)});
            const submit = ({attemptId,assetId}) => {
                window.fixtureSubmitCalls++;
                const title = assetTitle(assetId);
                const record = {...attempt,id:attemptId,assetId,titleSnapshot:title || attempt.titleSnapshot};
                if (title) {record.answers = record.answers.slice(0,1);record.questionCount=1;}
                savedAttempts.set(attemptId,record);
                return {attempt:record,review:{answerKey}};
            };
            const invoke = async (command,args) => {
                window.fixtureIpc.push(command);
                switch (command) {
                    case 'get_history_detail': return {ok:true, data:{attempt:savedAttempts.get(args.attemptId) || {...attempt,id:args.attemptId},
                        submittedAssetFingerprint:args.attemptId === 'version-mismatch' ? 'original-fingerprint' : null}};
                    case 'jiufen_asset_payload': return {payload:args.assetId === queueNativeId ? singlePart(queueNativeId) : payload,
                        asset:{id:args.assetId, fingerprint:'current-fingerprint', schemaVersion:2}};
                    case 'jiufen_review': return {answerKey, studyMaterial, reviewExplanations:{q1:'Official analysis secret'}};
                    case 'jiufen_listening_audio': return {1:'data:audio/wav;base64,AA==#fixture-p1',2:window.fixtureSharedTrack
                        ? 'data:audio/wav;base64,AA==#fixture-p1' : 'data:audio/wav;base64,AA==#fixture-p2'};
                    case 'jiufen_study_material': return studyMaterial;
                    case 'jiufen_submit': return submit(args.cmd);
                    case 'jiufen_library': return [{id:'queue-part', title:'C Online P1', channel:'listening', parts:['P1'], available:true}];
                    case 'jiufen_open_unit': window.fixtureOpens.push(args);return queueNativeId;
                    case 'jiufen_draft_assets': return [];
                    case 'jiufen_is_connected': case 'jiufen_restore': return true;
                    case 'listening_list_assets': return {ok:true,data:queueAssets};
                    case 'listening_get_asset_payload': return {ok:true,data:singlePart(args.assetId)};
                    case 'listening_submit_attempt': return {ok:true,data:submit(args.cmd)};
                    case 'practice_library_progress': return {ok:true,data:[...flags].map(([assetId,value]) => ({assetId,...value}))};
                    case 'practice_library_update_flags': {
                        const {activity, assetId, ...fields}=args.cmd;
                        const patch=Object.fromEntries(Object.entries(fields).filter(([,value])=>typeof value==='boolean'));
                        const value={isFavorite:false,isManuallyDone:false,...flags.get(assetId),...patch};
                        flags.set(assetId,value);window.fixtureFlags.push({activity,assetId,...patch});
                        return {ok:true,data:value};
                    }
                    case 'list_settings': return {ok:true, data:[]};
                    default: return {ok:true,data:null};
                }
            };
            window.__TAURI_INTERNALS__ = {invoke,convertFileSrc:id=>`data:audio/wav;base64,AA==#${id}`};
            window.__TAURI__ = {core:{invoke}};
            const clock = new WeakMap();
            const get = audio => clock.get(audio) || {paused:true, time:0};
            const set = (audio, value) => clock.set(audio, {...get(audio), ...value});
            const media = HTMLMediaElement.prototype;
            window.fixturePlays = [];
            window.fixturePauses = [];
            Object.defineProperties(media, {
                duration:{configurable:true,get:()=>120},
                paused:{configurable:true,get(){return get(this).paused}},
                currentTime:{configurable:true,get(){return get(this).time},set(value){set(this,{time:value})}}
            });
            media.play = function() {
                set(this,{paused:false});
                window.fixturePlays.push([this.getAttribute('src').split('#').at(-1),this.currentTime]);
                this.dispatchEvent(new Event('playing'));
                if (window.fixtureHoldPlay) return new Promise(resolve => { window.fixtureResolvePlay = resolve });
                return Promise.resolve();
            };
            media.pause = function() {
                set(this,{paused:true});
                window.fixturePauses.push(this.getAttribute('src').split('#').at(-1));
                this.dispatchEvent(new Event('pause'));
            };
        ''')
        page.goto(f'{base_url.rstrip("/")}/#/listening/jiufen-native-listening-blind-fixture/review/blind-fixture-attempt?question=q1')
        answer = page.locator('[data-review-question-id=q1]')
        expect(answer).to_have_class('listening-review__row is-wrong is-active')
        expect(answer).to_contain_text('REAL-KEY-q1')
        page.locator('[data-listening-review-view=questions]').click()
        expect(page.locator('[data-listening-blind-review]')).to_be_visible()
        expect(page.locator('[data-listening-review], [data-transcript-english], .option-correct, .reading-coach-panel')).to_have_count(0)
        expect(page.locator('[data-unified-practice-nav] .q-item:is(.correct,.incorrect,.answered)')).to_have_count(0)
        expect(page.locator('#question-groups input[name=q1]')).to_have_value('')
        expect(page.locator('#question-groups input[name=q1]')).to_be_disabled()
        require(not page.locator('[data-listening-practice]').evaluate("root => /REAL-KEY|USER-ANSWER|DRAFT-|Official analysis secret/.test(root.innerHTML)"),
                'blind review exposed answer, previous entry or explanation')

        clip = page.locator('[data-play-question-location]')
        clip.click()
        assert page.evaluate('window.fixturePlays.at(-1)') == ['fixture-p1', 12]
        page.locator('audio').evaluate("a => {a.currentTime=15.99; a.dispatchEvent(new Event('timeupdate'))}")
        assert not page.locator('audio').evaluate('a => a.paused')
        page.locator('audio').evaluate("a => {a.currentTime=16; a.dispatchEvent(new Event('timeupdate'))}")
        assert page.locator('audio').evaluate('a => a.paused')
        expect(clip).to_have_text('重播定位片段')
        expect(page.locator('[data-transcript-english]')).to_have_count(0)
        page.locator('[data-reveal-listening-transcript]').click()
        expect(page.locator('[data-transcript-english]')).to_have_text('Transcript secret p1-s1')
        expect(page.get_by_text('逐句翻译')).to_have_count(0)

        page.locator('[data-blind-wrong-question=q2]').click()
        expect(page.locator('[data-transcript-english]')).to_have_count(0)
        expect(clip).to_be_disabled()
        expect(page.get_by_text('本题有定位原文，暂无片段时间轴。')).to_be_visible()
        assert page.evaluate('window.fixturePlays.length') == 1

        page.locator('[data-blind-wrong-question=q1]').click()
        assert page.evaluate('window.fixturePlays.at(-1)') == ['fixture-p1', 12]
        page.get_by_role('button', name='Part 2，1 题', exact=True).click()
        assert page.evaluate('window.fixturePauses.at(-1)') == 'fixture-p1'
        expect(page.locator('[data-transcript-english]')).to_have_count(0)
        clip.click()
        assert page.evaluate('window.fixturePlays.at(-1)') == ['fixture-p2', 23]
        page.get_by_role('button', name='Part 3，1 题', exact=True).click()
        assert page.evaluate('window.fixturePauses.at(-1)') == 'fixture-p2'
        expect(clip).to_be_disabled()
        expect(page.get_by_text('本 Part 录音暂不可用。')).to_be_visible()
        page.locator('[data-reveal-listening-transcript]').click()
        expect(page.locator('[data-transcript-english]')).to_have_text('Transcript secret p3-s1')

        page.locator('[data-listening-review-view=answers]').click()
        expect(page.locator('[data-review-question-id=q4]')).to_contain_text('REAL-KEY-q4')

        page.evaluate("window.fixtureIpc.length=0; location.hash='#/listening/jiufen-native-listening-blind-fixture/review/version-mismatch'")
        expect(page.locator('[data-listening-version-mismatch]')).to_be_visible()
        expect(page.locator('[data-local-practice-record]')).to_contain_text('USER-ANSWER-q1')
        expect(page.locator('[data-listening-review], [data-study-transcript], #question-groups')).to_have_count(0)
        assert page.evaluate("window.fixtureIpc.filter(cmd => cmd === 'jiufen_asset_payload').length") == 1
        assert not page.evaluate("window.fixtureIpc.some(cmd => ['jiufen_review','jiufen_study_material','jiufen_listening_audio'].includes(cmd))")

        page.evaluate("location.hash='#/listening/jiufen-native-listening-blind-fixture'")
        expect(page.locator('audio')).to_have_attribute('src', 'data:audio/wav;base64,AA==#fixture-p1')
        page.evaluate('window.fixtureHoldPlay=true')
        page.locator('.listening-audio__play').click()
        assert not page.locator('audio').evaluate('a => a.paused')
        page.get_by_role('button', name='Part 2，1 题', exact=True).click()
        page.evaluate('window.fixtureHoldPlay=false; window.fixtureResolvePlay()')
        expect(page.locator('audio')).to_have_attribute('src', 'data:audio/wav;base64,AA==#fixture-p2')
        assert page.evaluate('window.fixturePauses.at(-1)') == 'fixture-p1'
        assert page.locator('audio').evaluate('a => a.paused')

        page.goto(f'{base_url.rstrip("/")}/?fixture=shared#/listening/jiufen-native-listening-blind-fixture')
        expect(page.locator('audio')).to_have_attribute('src', 'data:audio/wav;base64,AA==#fixture-p1')
        page.locator('.listening-audio__play').click()
        page.get_by_role('button', name='Part 2，1 题', exact=True).click()
        assert not page.locator('audio').evaluate('a => a.paused')

        page.evaluate("""() => {
            window.allowFixtureReview = false;
            document.querySelector('#app').__vue_app__.config.globalProperties.$router.beforeEach(to =>
                to.name !== 'PracticeListeningReview' || window.allowFixtureReview);
        }""")
        page.locator('#submit-btn').click()
        expect(page.locator('[data-listening-submitted]')).to_contain_text('作答已交卷，复盘暂未打开。')
        expect(page.locator('#question-groups input[name=q3]')).to_be_disabled()
        expect(page.locator('#submit-btn')).to_be_disabled()
        page.locator('#submit-btn').evaluate('button => button.click()')
        assert page.evaluate('window.fixtureSubmitCalls') == 1
        page.evaluate('window.allowFixtureReview=true')
        page.get_by_role('button', name='打开复盘', exact=True).click()
        expect(page.locator('[data-listening-review]')).to_be_visible()
        assert page.evaluate('window.fixtureSubmitCalls') == 1

        print('Listening fixture passed: concealed DOM, seek/stop, reveal, missing timing/audio, track switching, mismatched version and blocked review navigation')

        # Above the compact query the filters are inline.
        page.set_viewport_size({'width': 1440, 'height': 900})
        page.goto(f'{base_url.rstrip("/")}/?fixture=queue#/listening')
        cards = page.locator('[data-listening-asset-id]')
        expect(cards).to_have_count(4)
        search = page.locator('#listening-search')
        search.fill('  online p1  ')
        expect(cards).to_have_count(1)
        expect(cards).to_contain_text('C Online P1')
        search.fill('no matching set')
        expect(cards).to_have_count(0)
        expect(page.locator('.listening-library__status')).to_be_visible()
        search.clear()
        expect(cards).to_have_count(4)
        local = cards.filter(has_text='A Local P1')
        online = cards.filter(has_text='C Online P1')
        local.locator('[data-listening-favorite]').click()
        completion_dot = local.locator('[data-listening-manually-done]')
        expect(completion_dot).to_have_attribute('data-accuracy-band', 'none')
        completion_dot.click()
        expect(completion_dot).to_have_attribute('data-accuracy-band', 'manual')
        expect(local.locator('[data-listening-favorite]')).to_have_attribute('aria-pressed', 'true')
        expect(local.locator('[data-listening-manually-done]')).to_have_attribute('aria-pressed', 'true')
        online.locator('[data-listening-favorite]').click()
        expect(online.locator('[data-listening-favorite]')).to_have_attribute('aria-pressed', 'true')
        flags = page.evaluate('window.fixtureFlags')
        assert flags == [
            {'activity': 'listening', 'assetId': 'queue-local-a', 'isFavorite': True},
            {'activity': 'listening', 'assetId': 'queue-local-a', 'isManuallyDone': True},
            {'activity': 'listening', 'assetId': 'jiufen:listening:queue-part', 'isFavorite': True},
        ], flags
        page.locator('[data-listening-favorites-filter]').click()
        expect(cards).to_have_count(2)
        page.locator('[data-library-part=P1]').click()
        local.get_by_role('link', name='开始练习').click()
        page.locator('#submit-btn').click()
        next_listening = page.locator('[data-listening-next-practice]')
        expect(next_listening).to_be_visible()
        deep_link = page.url.split('?practiceQueue')[0]
        next_listening.click()
        expect(page.get_by_role('heading', name='C Online P1')).to_be_visible()
        assert page.evaluate('window.fixtureOpens') == [{'unitId': 'queue-part', 'channel': 'listening'}]
        expect(page.locator('#question-groups input')).to_have_count(1)
        page.locator('#submit-btn').click()
        expect(page.locator('[data-listening-review]')).to_be_visible()
        expect(next_listening).to_have_count(0)
        page.goto(deep_link)
        expect(page.locator('[data-listening-review]')).to_be_visible()
        expect(next_listening).to_have_count(0)
        print('Listening library fixture passed: independent flags, favorite cohort, local-to-provider continuation, single Part, and history deep link')


def main(binary):
    reports = ROOT / 'developer/tests/e2e/reports'
    case = json.loads((reports / 'jiufen-material-live.json').read_text(encoding='utf-8'))['listening']
    require('score' in case, 'An already submitted listening attempt is required')
    report = {}
    staged, runtime, _ = stage_test_runtime(binary)
    with staged, tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as webview, tempfile.TemporaryFile(mode='w+') as log:
        ports = pick_ports(None)
        driver = Driver(f'http://127.0.0.1:{ports[0]}')
        proc = start_tauri_driver(driver, shutil.which('tauri-driver'), str(select_native_driver().path), ports,
                                  {**os.environ, 'WEBVIEW2_USER_DATA_FOLDER': webview}, log)
        try:
            driver.create(str(runtime))
            wait_for_vue(driver)
            driver.call('POST', f'/session/{driver.sid}/window/rect', {'width': 1400, 'height': 1000})
            driver.call('POST', f'/session/{driver.sid}/timeouts', {'script': 120000})
            require(invoke(driver, 'jiufen_restore'), 'Atlas session unavailable')
            reading = json.loads((reports / 'jiufen-material-live.json').read_text(encoding='utf-8'))['reading']
            driver.script('location.hash=arguments[0]', [f'#/reading/{reading["assetId"]}/review/{reading["attemptId"]}'])
            wait_for_value(driver, "return Boolean(document.querySelector('[data-locate-answer=q1]'))", 90)
            driver.script('location.hash=arguments[0]', [f'#/listening/{case["assetId"]}'])
            wait_for_value(driver, "return document.querySelectorAll('#question-groups [name]').length > 0", 60)
            require(not driver.script("return Boolean(document.querySelector('[data-study-transcript]'))"), 'practice exposes review material')
            wait_for_value(driver, "return document.querySelector('audio')?.readyState >= 1", 60)
            driver.script("document.querySelector('audio').muted=true; document.querySelector('.listening-audio__play').click()")
            wait_for_value(driver, "return !document.querySelector('audio').paused", 10)
            driver.script("document.querySelector('.listening-audio__play').click()")
            wait_for_value(driver, "return document.querySelector('audio').paused", 10)
            driver.script("const seek=document.querySelector('.listening-audio__seek'); seek.value=20; seek.dispatchEvent(new Event('input',{bubbles:true}))")
            wait_for_value(driver, "return Math.abs(document.querySelector('audio').currentTime-20) < 1", 10)
            driver.script("const volume=document.querySelector('[aria-label=音量]'); volume.value=0.25; volume.dispatchEvent(new Event('input',{bubbles:true}))")
            require(driver.script("return document.querySelector('audio').volume === 0.25"), 'volume control failed')
            driver.screenshot(reports / 'listening-layout-practice.png')
            report['transport'] = 'play, pause, seek, volume passed'

            driver.script('location.hash=arguments[0]', [f'#/listening/{case["assetId"]}/review/{case["attemptId"]}'])
            wait_for_value(driver, "return Boolean(document.querySelector('[data-locate-answer=q1]'))", 90)
            require(driver.script("return document.querySelectorAll('[data-review-question-id]').length === 10"), 'missing review rows')
            driver.script("document.querySelector('[data-study-transcript] input[type=checkbox]').click()")
            report['translations'] = driver.script("return document.querySelectorAll('.listening-transcript__translation').length")
            require(report['translations'] == 51, 'missing translations')
            driver.script("document.querySelector('[data-locate-answer=q1]').click()")
            wait_for_value(driver, "return document.querySelectorAll('[data-study-sentence].is-located').length > 0", 10)
            wait_for_value(driver, """
                const body=document.querySelector('#left .listening-exam__pane-body').getBoundingClientRect();
                const sentence=document.querySelector('[data-study-sentence].is-located').getBoundingClientRect();
                return sentence.top >= body.top && sentence.bottom <= body.bottom;
            """, 10)
            report['answerLocation'] = 'visible in transcript pane'
            material = invoke(driver, 'jiufen_study_material', {'assetId': case['assetId'], 'channel': 'listening', 'attemptId': case['attemptId']})
            sentences = [s for part in material['parts'] for paragraph in part['paragraphs'] for s in paragraph['sentences']]
            sentence = next(s for s in sentences if s['id'] in material['questions']['q1']['sentenceIds'])
            wait_for_value(driver, "return document.querySelector('audio')?.readyState >= 1", 60)
            driver.script("document.querySelector('audio').muted=true; document.querySelector('[data-play-sentence=\"'+arguments[0]+'\"]').click()", [sentence['id']])
            wait_for_value(driver, "return !document.querySelector('audio').paused && Boolean(document.querySelector('.listening-transcript__sentence.is-playing'))", 10)
            report['sentenceStop'] = wait_for_value(driver, "const a=document.querySelector('audio'); return a.paused && a.currentTime >= arguments[0] ? a.currentTime : null", 15, args=[sentence['endSeconds']])
            require(report['sentenceStop'] - sentence['endSeconds'] < 0.3, 'sentence boundary exceeded')
            require(not driver.script("return Boolean(document.querySelector('.listening-transcript__sentence.is-playing'))"), 'paused sentence still marked playing')

            before = driver.script("return document.querySelector('#left').getBoundingClientRect().width")
            driver.script("document.querySelector('#divider').dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight',bubbles:true}))")
            after = driver.script("return document.querySelector('#left').getBoundingClientRect().width")
            require(after > before, 'keyboard splitter failed')
            report['splitter'] = {'before': before, 'after': after}
            handle = driver.script("const r=document.querySelector('#divider').getBoundingClientRect(); return {x:Math.round(r.x+r.width/2),y:Math.round(r.y+r.height/2)}")
            driver.call('POST', f'/session/{driver.sid}/actions', {'actions': [{
                'type': 'pointer', 'id': 'splitter-mouse', 'parameters': {'pointerType': 'mouse'},
                'actions': [
                    {'type': 'pointerMove', 'duration': 0, 'x': handle['x'], 'y': handle['y']},
                    {'type': 'pointerDown', 'button': 0},
                    {'type': 'pointerMove', 'duration': 200, 'x': handle['x'] - 40, 'y': handle['y']},
                    {'type': 'pointerUp', 'button': 0},
                ],
            }]})
            require(driver.script("return document.querySelector('#left').getBoundingClientRect().width") < after,
                    'pointer splitter failed')
            report['pointerSplitter'] = 'passed'
            padding = driver.script("return parseFloat(getComputedStyle(document.querySelector('#right .listening-exam__pane-body')).paddingLeft)")
            require(padding >= 16, 'shared exam reset removed listening pane padding')
            driver.script("document.querySelector('[data-review-question-id=q1] .listening-review__question').click()")
            wait_for_value(driver, "return document.querySelector('#listening-question-content').getBoundingClientRect().height > 0", 10)
            require(driver.script("return [...document.querySelectorAll('#question-groups input')].every(i => i.matches(':disabled') || i.readOnly)"), 'review answer controls are editable')
            driver.screenshot(reports / 'listening-layout-review-questions.png')
            driver.script("document.querySelector('[data-listening-review-view=answers]').click()")
            driver.script("document.querySelectorAll('.q-item')[1].click()")
            wait_for_value(driver, "return document.querySelector('[data-review-question-id=q2]').classList.contains('is-active')", 10)
            driver.script("document.querySelectorAll('.q-item')[0].click()")
            wait_for_value(driver, "return document.querySelector('[data-review-question-id=q1]').classList.contains('is-active')", 10)
            driver.script("document.querySelector('#right .listening-exam__pane-body').scrollTo({top:0,behavior:'instant'})")
            driver.screenshot(reports / 'listening-layout-review.png')
            for width in (900, 640):
                driver.call('POST', f'/session/{driver.sid}/window/rect', {'width': width, 'height': 900})
                geometry = driver.script("""
                    const rect=id=>{const r=document.getElementById(id).getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height}};
                    return {left:rect('left'),right:rect('right'),width:innerWidth,overflow:document.documentElement.scrollWidth > innerWidth+1};
                """)
                require(not geometry['overflow'], f'horizontal overflow at {width}: {geometry}')
                require(geometry['left']['h'] > 100 and geometry['right']['h'] > 100, f'collapsed panes: {geometry}')
                if geometry['width'] <= 700:
                    require(geometry['right']['y'] > geometry['left']['y'], 'compact panes must stack')
                else:
                    require(geometry['right']['x'] > geometry['left']['x'], 'desktop panes must sit side by side')
                    require(geometry['left']['w'] >= 280 and geometry['right']['w'] >= 300,
                            f'desktop pane widths must remain usable: {geometry}')
                require(geometry['right']['x'] + geometry['right']['w'] <= geometry['width'] + 1,
                        f'right pane exceeds viewport: {geometry}')
                report[f'window{width}'] = geometry
                driver.screenshot(reports / f'listening-layout-{width}.png')
            (reports / 'listening-layout-live.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
            print(json.dumps(report))
        finally:
            driver.close()
            stop_process(proc)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', nargs='?', type=Path)
    parser.add_argument('--fixture-base-url', help='Run isolated listening review fixtures against a running Vue server')
    args = parser.parse_args()
    if args.fixture_base_url:
        blind_fixture(args.fixture_base_url)
    elif args.binary:
        main(args.binary.resolve())
    else:
        parser.error('provide a Tauri binary or --fixture-base-url')
