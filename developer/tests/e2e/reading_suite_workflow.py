"""Real WebView2 UI -> Tauri -> SQLite suite acceptance (no mock commands)."""
from pathlib import Path
import json
import time


def check_reading_suites(driver, invoke, wait, require, report_dir: Path, database_connection, app_data, coach_provider):
    def click(selector):
        wait(driver, "const e=document.querySelector(arguments[0]); return e && !e.disabled", args=[selector], label=selector)
        driver.script("document.querySelector(arguments[0]).click(); return true", [selector])

    def library():
        driver.script("location.hash='#/'; return true")
        wait(driver, "return !!document.querySelector('[data-start-reading-suite]')")

    # Exercise the shipping projection in WebView2's real HTML parser. Native
    # names/IDs stay untouched even when one logical checkbox spans 3 marks.
    projection = (Path(__file__).resolve().parents[3] / 'apps/writing-vue/src/modules/practice-reading/suiteNumbering.js').read_text(encoding='utf-8').replace('export function', 'function')
    projected = driver.script(projection + '''
        const html = '<h4>Questions 11–13 and 14</h4><span class="matching-num">14.</span><li>15 <input id="q15" name="q15" placeholder="Answer for 15"></li><div class="flowchart-box">16 <input name="q12_40"></div><p>The year was 1907 and the population 14.</p>';
        const result = projectSuiteHtml(html, {q11:'11',q14:'14',q15:'15',q16:'16'}, {q11:'24–26',q14:'27',q15:'28',q16:'29'}, true);
        return result;
    ''')
    require('Questions 24–26 and 27' in projected and '>27.</span>' in projected and '>28 <input' in projected and '>29 <input' in projected, f'numbering incomplete: {projected}')
    require('name="q12_40"' in projected and 'id="q15"' in projected and 'Answer for 28' in projected and '1907 and the population 14' in projected, 'numbering changed original identities or prose')

    results = []
    for mode in ("simulation", "classic", "stationary"):
        library()
        click('[data-start-reading-suite]')
        if mode == 'stationary':
            click('[data-suite-custom]')
            # Fill out of order, remove P1 without losing P2/P3, then replace it.
            assets = invoke(driver, 'reading_list_assets', {})
            chosen = [next(a for a in assets if a['id']=='p3-low-219'), next(a for a in assets if a['id']=='p1-medium-57'), next(a for a in assets if a.get('category')=='P2' and not a.get('pdfOnly') and a.get('sourceKind')=='builtin')]
            for asset in chosen:
                click(f'[data-reading-asset-id="{asset["id"]}"] [data-action="start"]')
            click('[aria-label="删除 P1 已选题"]')
            require(driver.script("return document.querySelector('[data-custom-suite-category=P2]').textContent.includes('删除') && document.querySelector('[data-custom-suite-category=P3]').textContent.includes('删除')"), 'removing P1 erased other slots')
            click(f'[data-reading-asset-id="{chosen[1]["id"]}"] [data-action="start"]')
            click('[data-custom-suite-confirm]')
        else:
            click('[data-suite-random]')
            click('[data-suite-prepare]')
        click(f'[data-suite-flow-mode="{mode}"]')
        driver.screenshot(report_dir / f'suite-{mode}-preview.png')
        click('[data-suite-start]')
        wait(driver, "return !!document.querySelector('[data-practice-reading-page]') && document.querySelector('.suite-navigation')?.textContent.includes('P3')", timeout_seconds=30)
        wait(driver, "return document.querySelector('#submit-btn') && !document.querySelector('#submit-btn').disabled")
        suite_id = driver.script("return new URLSearchParams(location.hash.split('?')[1]).get('suiteSessionId')")
        session = invoke(driver, 'suite_get', {'suiteId': suite_id})
        require(session['workflow']['version'] == 2, 'UI opened legacy suite')
        if mode == 'simulation':
            saved_answer = driver.script('''
                const e = document.querySelector('#question-groups input[type=text], #question-groups textarea, #question-groups input[type=radio]');
                if (!e || e.disabled || e.readOnly || e.closest('[inert]')) return null;
                if (e.type === 'radio') e.click();
                else { e.value='SUITE-CHECKPOINT'; e.dispatchEvent(new Event('input',{bubbles:true})); e.dispatchEvent(new Event('change',{bubbles:true})); }
                return {name:e.name, value:e.value, type:e.type};
            ''')
            require(saved_answer, 'no editable answer control in simulation')
            click('.suite-navigation button:nth-of-type(3)')
            wait(driver, "return document.querySelector('.suite-navigation [aria-current=page]')?.textContent.includes('P3')")
            require(driver.script("return document.querySelector('#submit-btn').getAttribute('aria-label') === '整套交卷'"), 'simulation is not whole-paper submission')
            click('.suite-navigation button:nth-of-type(1)')
            wait(driver, "return document.querySelector('.suite-navigation [aria-current=page]')?.textContent.includes('P1')")
            wait(driver, "const a=arguments[0]; const e=[...document.querySelectorAll('#question-groups input, #question-groups textarea')].find(e=>e.name===a.name && (a.type!=='radio'||e.value===a.value)); return e && (a.type==='radio'?e.checked:e.value===a.value)", args=[saved_answer], label='cross-part answer restoration')
            # Leaving and re-opening a saved session must show the pause screen.
            click('.suite-navigation a')
            wait(driver, "return !!document.querySelector('[data-reading-suite-page]')")
            checkpoint = invoke(driver, 'suite_get', {'suiteId':suite_id})
            driver.script('location.reload(); return true')
            wait(driver, "return !!document.querySelector('[data-reading-suite-start-current]')")
            recovered = invoke(driver, 'suite_get', {'suiteId':suite_id})
            require(recovered['workflow']['elapsedMs'] == checkpoint['workflow']['elapsedMs'] and not recovered['timer']['running'], 'reload charged offline time')
            click('[data-reading-suite-start-current]')
            wait(driver, "return !!document.querySelector('.suite-pause-cover')")
            click('.suite-pause-cover button')
            click('#submit-btn')
        else:
            for index in range(3):
                wait(driver, "return document.querySelector('.suite-navigation [aria-current=page]')?.textContent.includes(arguments[0])", args=[f'P{index+1}'])
                if mode == 'stationary' and index in (0,2):
                    native_name, letters = ('q11',['C','E','G']) if index==0 else ('q12_40',['A','D','E'])
                    wait(driver, "return document.querySelector('#submit-btn') && !document.querySelector('#submit-btn').disabled")
                    for letter in letters:
                        click(f'#question-groups input[name="{native_name}"][value="{letter}"]')
                click('#submit-btn')
                if mode == 'stationary':
                    wait(driver, "return !!document.querySelector('[data-suite-review-workspace]') && !!document.querySelector('[data-reading-review-panel]')")
                    if index == 0:
                        click('.practice-nav .part-nav-section:nth-of-type(2) .part-nav-info')
                        wait(driver,"return !!document.querySelector('.suite-navigation') && !document.querySelector('#submit-btn')?.disabled")
                    elif index < 2:
                        click('[data-suite-review-continue]')
                        wait(driver,"return !!document.querySelector('.suite-pause-cover')")
                        click('.suite-pause-cover button')
                    else:
                        click('.suite-review-actions a')
                elif index == 0:
                    wait(driver, "return document.querySelector('.suite-navigation [aria-current=page]')?.textContent.includes('P2')")
                    driver.script("history.back(); return true")
                    wait(driver, "return !!document.querySelector('[data-suite-review-workspace]') && document.querySelector('[data-practice-reading-page]')?.classList.contains('review-mode')", label='submitted back link opens whole-suite review')
                    click('[data-suite-review-continue]')
                    wait(driver, "return !!document.querySelector('.suite-pause-cover')")
                    click('.suite-pause-cover button')
        wait(driver, "return document.querySelector('[data-reading-suite-page] h1')?.textContent === '套题结果'", timeout_seconds=30)
        completed = invoke(driver, 'suite_get', {'suiteId': suite_id})
        require(completed['status'] == 'completed' and completed['aggregate']['submittedPassages'] == 3, f'{mode}: incomplete paper')
        require(completed['aggregate']['duration'] <= completed['workflow']['elapsedMs']/1000, 'suite duration counted more than once')
        history = invoke(driver, 'list_history', {'query': {'limit': 200, 'offset': 0, 'activity':'reading'}})
        require(sum(item['id'] == suite_id for item in history['items']) == 1, 'suite history must have exactly one row')
        require(not any(item.get('suiteId') == suite_id and item['id'] != suite_id for item in history['items']), 'child history duplicates suite')
        if mode == 'stationary':
            require(completed['sequence'][0]['scoreInfo']['totalQuestions']==13 and completed['sequence'][2]['scoreInfo']['totalQuestions']==14, 'checkbox range lost scored positions')
            require(completed['sequence'][0]['scoreInfo']['correct']==3 and completed['sequence'][2]['scoreInfo']['correct']==3, 'native checkbox alias did not reach canonical weighted scorer')
        driver.screenshot(report_dir / f'suite-{mode}-result.png')
        click('[data-suite-review-open]')
        wait(driver,"return !!document.querySelector('[data-suite-review-workspace]') && !!document.querySelector('[data-reading-review-panel]')",label='whole-suite review loaded')
        visible=driver.script("const h=document.querySelector('.suite-review-header');const r=h.getBoundingClientRect();return r.top>=0 && r.bottom<innerHeight && h.contains(document.elementFromPoint(r.left+8,r.top+8))")
        require(visible,'embedded passage obscured the whole-suite header')
        click('.suite-review-parts button:nth-of-type(3)')
        wait(driver,"return document.querySelector('.suite-review-parts [aria-current=page]')?.textContent.includes('P3') && !!document.querySelector('[data-reading-review-panel]')")
        require(driver.script("return document.querySelector('#runified-root').textContent.includes(arguments[0])", [f"questions {sum(p['scoreInfo']['totalQuestions'] for p in completed['sequence'][:2])+1}-{completed['aggregate']['totalQuestions']}"]), 'review instruction omitted weighted checkbox positions')
        driver.screenshot(report_dir / f'suite-{mode}-review.png')
        invoke(driver,'suite_run_ai_review',{'suiteId':suite_id})
        wait(driver,"return window.__TAURI_INTERNALS__.invoke('suite_get_ai_review',{suiteId:arguments[0]}).then(r=>r.ok && r.data.messages.some(m=>m.role==='assistant'&&m.status==='completed'))",args=[suite_id],timeout_seconds=30,label='suite AI terminal result')
        ai = invoke(driver,'suite_get_ai_review',{'suiteId':suite_id})
        require(any(m['role']=='assistant' and m['status']=='completed' for m in ai['messages']), 'whole-suite AI not persisted')
        again=invoke(driver,'suite_run_ai_review',{'suiteId':suite_id})
        require(len(again['messages'])==len(ai['messages']), 'reopening whole-suite AI created duplicate messages')
        grounded=[request for request in coach_provider.requests if suite_id in json.dumps(request)]
        require(len(grounded)==1,'concurrent/repeated suite review paid for duplicate provider requests')
        require(any('passages' in json.dumps(request) and all(p['attemptId'] in json.dumps(request) for p in completed['sequence']) for request in grounded),'provider did not receive all three canonical passage scopes')
        driver.screenshot(report_dir / f'suite-{mode}-review.png')
        if mode=='stationary':
            driver.script("document.querySelector('.suite-review-actions select').value='simulation';document.querySelector('.suite-review-actions select').dispatchEvent(new Event('change',{bubbles:true}));return true")
            click('[data-suite-redo]')
            wait(driver,"return !!document.querySelector('.suite-navigation') && !!document.querySelector('#submit-btn') && !document.querySelector('#submit-btn').disabled")
            redo_id=driver.script("return new URLSearchParams(location.hash.split('?')[1]).get('suiteSessionId')")
            require(redo_id!=suite_id, 'redo reused completed suite')
            click('#submit-btn')
            wait(driver,"return document.querySelector('[data-reading-suite-page] h1')?.textContent==='套题结果'")
            compare=invoke(driver,'suite_compare',{'suiteId':suite_id})
            require(len(compare['attempts'])==2,'same-suite comparison lost redo')
            original=invoke(driver,'suite_get',{'suiteId':suite_id})
            require(original['aggregate']==completed['aggregate'],'redo changed original score')
        results.append({'mode': mode, 'suiteId': suite_id, 'total': completed['aggregate']['totalQuestions'], 'status':'passed'})

    # Seed only the clock near expiry in the isolated test database, then use
    # the real resume button and timer IPC to trigger whole-paper submission.
    library(); click('[data-start-reading-suite]'); click('[data-suite-random]'); click('[data-suite-prepare]')
    click('[data-suite-flow-mode="simulation"]'); click('[data-suite-start]')
    wait(driver, "return document.querySelector('#submit-btn') && !document.querySelector('#submit-btn').disabled")
    timeout_id = driver.script("return new URLSearchParams(location.hash.split('?')[1]).get('suiteSessionId')")
    click('.suite-navigation a')
    wait(driver, "return !!document.querySelector('[data-reading-suite-start-current]')")
    with database_connection(app_data, writable=True) as conn:
        row = conn.execute('SELECT timer_state_json,workflow_json FROM reading_suites WHERE id=?', [timeout_id]).fetchone()
        timer, workflow = json.loads(row[0]), json.loads(row[1])
        now_ms = int(time.time()*1000)
        timer.update(anchorMs=now_ms-3599000, effectiveStartTimeMs=now_ms-3599000, pausedOffsetMs=0, pausedAtMs=now_ms, running=False)
        workflow['elapsedMs']=3599000; workflow['passages'][0]['durationMs']=3599000
        conn.execute('UPDATE reading_suites SET timer_state_json=?,workflow_json=? WHERE id=?', [json.dumps(timer),json.dumps(workflow),timeout_id])
    driver.script('location.reload(); return true')
    click('[data-reading-suite-start-current]')
    wait(driver, "return !!document.querySelector('.suite-pause-cover')")
    click('.suite-pause-cover button')
    wait(driver, "return document.querySelector('[data-reading-suite-page] h1')?.textContent === '套题结果'", timeout_seconds=15, label='timeout submits all three passages')
    expired = invoke(driver, 'suite_get', {'suiteId':timeout_id})
    require(expired['aggregate']['submittedPassages']==3 and expired['status']=='completed', 'timeout only submitted one passage')
    coach_provider.invalid_answer=True
    failed_ai=driver.script("return window.__TAURI_INTERNALS__.invoke('suite_run_ai_review',{suiteId:arguments[0]})",[timeout_id])
    require(not failed_ai.get('ok'),'invalid AI output was cached as a valid suite diagnosis')
    coach_provider.invalid_answer=False
    retried_ai=invoke(driver,'suite_run_ai_review',{'suiteId':timeout_id})
    require(any(m['role']=='assistant' and m['status']=='completed' for m in retried_ai['messages']),'failed suite AI could not be retried')
    require(invoke(driver,'suite_get',{'suiteId':timeout_id})['aggregate']==expired['aggregate'],'AI failure changed canonical suite score')
    results.append({'mode':'timeout','suiteId':timeout_id,'status':'passed'})
    # Leave an unfinished paper for the harness's actual process restart.
    library(); click('[data-start-reading-suite]'); click('[data-suite-random]'); click('[data-suite-prepare]')
    click('[data-suite-flow-mode="simulation"]'); click('[data-suite-start]')
    wait(driver, "return document.querySelector('#submit-btn') && !document.querySelector('#submit-btn').disabled")
    restart_id = driver.script("return new URLSearchParams(location.hash.split('?')[1]).get('suiteSessionId')")
    restart_answer = driver.script('''
        const e=document.querySelector('#question-groups input[type=text],#question-groups textarea,#question-groups input[type=radio]');
        if (!e) return null;
        if (e.type==='radio') e.click();
        else {e.value='RESTART-SUITE';e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}));}
        return {name:e.name,value:e.value,type:e.type};
    ''')
    require(restart_answer, 'restart fixture has no answer control')
    click('.suite-navigation a'); wait(driver, "return !!document.querySelector('[data-reading-suite-page]')")
    restart_session = invoke(driver,'suite_get',{'suiteId':restart_id})
    results.append({'mode':'restart','suiteId':restart_id,'elapsedMs':restart_session['workflow']['elapsedMs'], 'assetId':restart_session['sequence'][0]['assetId'],'answer':restart_answer,'status':'pending'})
    return results


def check_suite_restart(driver, invoke, wait, require, receipts):
    receipt = next(item for item in receipts if item['mode']=='restart')
    session = invoke(driver,'suite_get',{'suiteId':receipt['suiteId']})
    require(session['status']=='active' and not session['timer']['running'] and session['workflow']['elapsedMs']==receipt['elapsedMs'], 'native restart changed suite checkpoint')
    driver.script("location.hash=arguments[0];return true",[f"#/reading/{receipt['assetId']}?suiteSessionId={receipt['suiteId']}"])
    wait(driver,"return !!document.querySelector('.suite-pause-cover')",label='restart remains paused')
    wait(driver,"const a=arguments[0];const e=[...document.querySelectorAll('#question-groups input,#question-groups textarea')].find(e=>e.name===a.name&&(a.type!=='radio'||e.value===a.value));return e&&(a.type==='radio'?e.checked:e.value===a.value)",args=[receipt['answer']],label='restart restores native answer')
    receipt['status']='passed'
