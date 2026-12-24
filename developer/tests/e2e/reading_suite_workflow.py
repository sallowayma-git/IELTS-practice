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

    def choose_mode(mode, scope):
        click('[data-start-reading-suite]')
        click(f'[data-suite-method="{"custom" if scope == "custom" else "random"}"]')
        if scope != "custom":
            driver.script("""
                const scope = document.querySelector('#suite-frequency-scope');
                scope.value = arguments[0];
                scope.dispatchEvent(new Event('change', {bubbles: true}));
                return true;
            """, [scope])
        click(f'[data-suite-flow-mode="{mode}"]')
        click('[data-suite-confirm]')

    def wait_part(part):
        wait(driver, """
            return document.querySelector('[data-unified-practice-nav] .part-nav-section.active')
                ?.getAttribute('aria-label') === 'Part ' + arguments[0] + ' questions'
                && document.querySelector('#submit-btn') && !document.querySelector('#submit-btn').disabled;
        """, args=[part], label=f'Part {part} ready')

    def open_progress(suite_id):
        driver.script("location.hash='#/history'; return true")
        click(f'[data-history-id="{suite_id}"] .history-card__open')
        wait(driver, "return !!document.querySelector('[data-reading-suite-start-current]')")

    def leave_to_overview(suite_id):
        click('#exit-btn')
        wait(driver, "return !!document.querySelector('[data-reading-suite-start-current]') && location.hash.split('?')[0] === '#/reading-suite/' + arguments[0]",
             args=[suite_id], label='suite Exit returns to the suite overview')

    def wait_review():
        wait(driver, "return !!document.querySelector('[data-suite-review-workspace] [data-reading-review-panel]')",
             timeout_seconds=30, label='whole-suite review loaded')

    # Exercise the shipping projection in WebView2's real HTML parser. Native
    # names/IDs stay untouched even when one logical checkbox spans 3 marks.
    projection = (Path(__file__).resolve().parents[3] / 'apps/writing-vue/src/modules/practice-reading/suiteNumbering.js').read_text(encoding='utf-8').replace('export function', 'function')
    projected = driver.script(projection + '''
        const html = '<h4>Questions 11–13 and 14</h4><span class="matching-num">14.</span><li>15 <input id="q15" name="q15" placeholder="Answer for 15"></li><div class="flowchart-box">16 <input name="q12_40"></div><p>The year was 1907 and the population 14.</p>';
        const native = '<input name="q14" placeholder="14" aria-label="14"><select name="q16" aria-label="16"></select>';
        const result = projectSuiteHtml(html + native, {q11:'11',q14:'14',q15:'15',q16:'16'}, {q11:'24–26',q14:'27',q15:'28',q16:'29'}, true);
        return result;
    ''')
    require('Questions 24–26 and 27' in projected and '>27.</span>' in projected and '>28 <input' in projected and '>29 <input' in projected, f'numbering incomplete: {projected}')
    require('name="q12_40"' in projected and 'id="q15"' in projected and 'Answer for 28' in projected and '1907 and the population 14' in projected, 'numbering changed original identities or prose')
    require('name="q14" placeholder="27" aria-label="27"' in projected and 'name="q16" aria-label="29"' in projected, 'native controls retained old numbers')

    assets = invoke(driver, 'reading_list_assets', {})
    p2 = next(a['id'] for a in assets if a.get('category') == 'P2' and not a.get('pdfOnly') and a.get('sourceKind') == 'builtin')

    def start_custom(mode, p1):
        choose_mode(mode, 'custom')
        for asset_id in ('p3-low-219', p1, p2):
            click(f'[data-reading-asset-id="{asset_id}"] [data-action="start"]')
        if mode == 'stationary':
            # Remove P1 without losing P2/P3, then replace it.
            click('[aria-label="删除 P1 已选题"]')
            require(driver.script("return document.querySelector('[data-custom-suite-category=P2]').textContent.includes('删除') && document.querySelector('[data-custom-suite-category=P3]').textContent.includes('删除')"), 'removing P1 erased other slots')
            click(f'[data-reading-asset-id="{p1}"] [data-action="start"]')
        click('[data-custom-suite-confirm]')

    results = []
    for mode in ("simulation", "classic", "stationary"):
        library()
        if mode == 'classic':
            choose_mode(mode, 'all')
        else:
            # A random P1 can be entirely drag-and-drop. Use a known radio question
            # for restoration and a distinct paper for the two-attempt redo check.
            start_custom(mode, 'p1-high-05' if mode == 'simulation' else 'p1-medium-57')
        wait_part(1)
        wait(driver, """
            const timer = document.querySelector('#timer')?.textContent.trim();
            if (!/^[0-9]+:[0-9]{2}$/.test(timer)) return false;
            const [minutes, seconds] = timer.split(':').map(Number);
            const displayed = minutes * 60 + seconds;
            return arguments[0] === 'simulation' ? displayed <= 3598 : displayed >= 2;
        """, args=[mode], label='suite has at least two seconds of active practice')
        driver.screenshot(report_dir / f'suite-{mode}-start.png')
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
            click('[data-unified-practice-nav] [data-part="p3"] .q-item')
            wait_part(3)
            require(driver.script("return document.querySelector('#submit-btn').getAttribute('aria-label') === '整套交卷'"), 'simulation is not whole-paper submission')
            click('[data-unified-practice-nav] [data-part="p1"] .q-item')
            wait_part(1)
            wait(driver, "const a=arguments[0]; const e=[...document.querySelectorAll('#question-groups input, #question-groups textarea')].find(e=>e.name===a.name && (a.type!=='radio'||e.value===a.value)); return e && (a.type==='radio'?e.checked:e.value===a.value)", args=[saved_answer], label='cross-part answer restoration')
            # Leaving and re-opening a saved session must show the pause screen.
            leave_to_overview(suite_id)
            checkpoint = invoke(driver, 'suite_get', {'suiteId':suite_id})
            open_progress(suite_id)
            driver.script('location.reload(); return true')
            wait(driver, "return !!document.querySelector('[data-reading-suite-start-current]')")
            recovered = invoke(driver, 'suite_get', {'suiteId':suite_id})
            require(recovered['workflow']['elapsedMs'] == checkpoint['workflow']['elapsedMs'] and not recovered['timer']['running'], 'reload charged offline time')
            click('[data-reading-suite-start-current]')
            wait(driver, "return !!document.querySelector('.suite-pause-cover')")
            click('.suite-pause-cover button')
            # The set still has blank answers, so the whole-paper submission asks first.
            driver.script("window.confirm = message => { window.__suiteConfirm = message; return true }; return true")
            click('#submit-btn')
            wait(driver, "return /题未作答/.test(window.__suiteConfirm || '')", label='unanswered confirmation')
        else:
            for index in range(3):
                wait_part(index + 1)
                if index > 0:
                    prev_disabled = driver.script("return document.querySelector('#float-prev-btn')?.disabled")
                    if mode == 'classic':
                        require(prev_disabled is False, f'{mode}: classic suite must allow going back to a submitted passage')
                    else:
                        require(prev_disabled, f'{mode}: an unfinished suite can navigate back to a submitted passage')
                before_submit = driver.script("return location.hash")
                if mode == 'stationary' and index in (0,2):
                    native_name, letters = ('q11',['C','E','G']) if index==0 else ('q12_40',['A','D','E'])
                    wait(driver, "return document.querySelector('#submit-btn') && !document.querySelector('#submit-btn').disabled")
                    for letter in letters:
                        click(f'#question-groups input[name="{native_name}"][value="{letter}"]')
                click('#submit-btn')
                if mode == 'stationary' and index < 2:
                    wait(driver, "return !!document.querySelector('[data-practice-reading-page].review-mode [data-reading-review-panel]')")
                    require(driver.script("return location.hash") == before_submit, 'stationary submit left the current passage')
                    click('#float-next-btn')
                elif mode == 'classic' and index == 0:
                    wait_part(2)
                    driver.script("history.back(); return true")
                    wait(driver, "return !!document.querySelector('[data-practice-reading-home]')", label='suite Back returns to the library')
                    open_progress(suite_id)
                    click('[data-reading-suite-start-current]')
                    wait(driver, "return !!document.querySelector('.suite-pause-cover')")
                    click('.suite-pause-cover button')
                    wait_part(2)
        wait_review()
        completed = invoke(driver, 'suite_get', {'suiteId': suite_id})
        require(completed['status'] == 'completed' and completed['aggregate']['submittedPassages'] == 3, f'{mode}: incomplete paper')
        total_duration = completed['aggregate']['duration']
        passage_durations = [entry['scoreInfo']['duration'] for entry in completed['sequence']]
        require(0 < total_duration == sum(passage_durations) <= completed['workflow']['elapsedMs']/1000,
                f'{mode}: suite duration {total_duration} does not match passage durations {passage_durations}')
        total_label = f'{total_duration // 60}分{total_duration % 60}秒' if total_duration >= 60 else f'{total_duration}秒'
        require(driver.script("""
            return document.querySelector('#runified-root .header #timer')?.textContent.trim() === arguments[0];
        """, [total_label]), f'{mode}: review header lost suite duration')
        history = invoke(driver, 'list_history', {'query': {'limit': 200, 'offset': 0, 'activity':'reading'}})
        require(sum(item['id'] == suite_id for item in history['items']) == 1, 'suite history must have exactly one row')
        require(not any(item.get('suiteId') == suite_id and item['id'] != suite_id for item in history['items']), 'child history duplicates suite')
        if mode == 'stationary':
            require(completed['sequence'][0]['scoreInfo']['totalQuestions']==13 and completed['sequence'][2]['scoreInfo']['totalQuestions']==14, 'checkbox range lost scored positions')
            require(completed['sequence'][0]['scoreInfo']['correct']==3 and completed['sequence'][2]['scoreInfo']['correct']==3, 'native checkbox alias did not reach canonical weighted scorer')
        driver.screenshot(report_dir / f'suite-{mode}-result.png')
        visible=driver.script("const h=document.querySelector('#runified-root .header');const r=h.getBoundingClientRect();return r.top>=0 && r.bottom<innerHeight && h.contains(document.elementFromPoint(r.left+8,r.top+8))")
        require(visible,'embedded passage obscured the whole-suite header')
        wait(driver, """
            const nav = document.querySelector('[data-unified-practice-nav]');
            return ['p2', 'p3'].every(part => nav?.querySelector(
                `[data-part="${part}"] :is(.q-item.correct, .q-item.incorrect, .q-item.partial)`));
        """, label='off-part questions show review results')
        click('[data-unified-practice-nav] [data-part="p3"] .q-item')
        wait(driver, """
            return new URLSearchParams(location.hash.split('?')[1]).get('part') === '2'
                && document.querySelector('[data-unified-practice-nav] .part-nav-section.active')?.getAttribute('aria-label') === 'Part 3 questions'
                && !!document.querySelector('[data-reading-review-panel]');
        """)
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
            click('#reset-btn')
            wait_part(1)
            redo_id=driver.script("return new URLSearchParams(location.hash.split('?')[1]).get('suiteSessionId')")
            require(redo_id!=suite_id, 'redo reused completed suite')
            redo = invoke(driver, 'suite_get', {'suiteId':redo_id})
            require(redo['flowMode'] == mode, 'redo changed the original flow mode')
            for index in range(3):
                wait_part(index + 1)
                click('#submit-btn')
                if index < 2:
                    wait(driver, "return !!document.querySelector('[data-practice-reading-page].review-mode [data-reading-review-panel]')")
                    click('#float-next-btn')
            wait_review()
            compare=invoke(driver,'suite_compare',{'suiteId':suite_id})
            require(len(compare['attempts'])==2,'same-suite comparison lost redo')
            original=invoke(driver,'suite_get',{'suiteId':suite_id})
            require(original['aggregate']==completed['aggregate'],'redo changed original score')
        results.append({'mode': mode, 'suiteId': suite_id, 'total': completed['aggregate']['totalQuestions'], 'status':'passed'})

    # Seed only the clock near expiry in the isolated test database, then use
    # the real resume button and timer IPC to trigger whole-paper submission.
    library()
    choose_mode('simulation', 'all')
    wait(driver, "return document.querySelector('#submit-btn') && !document.querySelector('#submit-btn').disabled")
    timeout_id = driver.script("return new URLSearchParams(location.hash.split('?')[1]).get('suiteSessionId')")
    leave_to_overview(timeout_id)
    open_progress(timeout_id)
    with database_connection(app_data, writable=True) as conn:
        row = conn.execute('SELECT t.state_json,s.workflow_json FROM reading_suites s JOIN reading_timer_states t ON t.suite_id=s.id WHERE s.id=?', [timeout_id]).fetchone()
        timer, workflow = json.loads(row[0]), json.loads(row[1])
        now_ms = int(time.time()*1000)
        timer.update(anchorMs=now_ms-3599000, effectiveStartTimeMs=now_ms-3599000, pausedOffsetMs=0, pausedAtMs=now_ms, running=False)
        workflow['elapsedMs']=3599000; workflow['passages'][0]['durationMs']=3599000
        conn.execute('UPDATE reading_timer_states SET state_json=? WHERE suite_id=?', [json.dumps(timer),timeout_id])
        conn.execute('UPDATE reading_suites SET workflow_json=? WHERE id=?', [json.dumps(workflow),timeout_id])
    driver.script('location.reload(); return true')
    click('[data-reading-suite-start-current]')
    wait(driver, "return !!document.querySelector('.suite-pause-cover')")
    # Opening a completed review starts diagnosis automatically. Configure the
    # fake provider before resuming the clock so the first request fails.
    coach_provider.invalid_answer = True
    try:
        click('.suite-pause-cover button')
        wait_review()
        expired = invoke(driver, 'suite_get', {'suiteId':timeout_id})
        require(expired['aggregate']['submittedPassages']==3 and expired['status']=='completed', 'timeout only submitted one passage')
        wait(driver, """
            return window.__TAURI_INTERNALS__.invoke('suite_get_ai_review', {suiteId: arguments[0]})
              .then(r => r.ok && r.data.thread?.lastError != null
                && !r.data.messages.some(m => m.role === 'assistant' && m.status === 'completed'));
        """, args=[timeout_id], label='invalid automatic suite diagnosis stays failed')
    finally:
        coach_provider.invalid_answer = False
    retried_ai=invoke(driver,'suite_run_ai_review',{'suiteId':timeout_id})
    require(any(m['role']=='assistant' and m['status']=='completed' for m in retried_ai['messages']),'failed suite AI could not be retried')
    require(invoke(driver,'suite_get',{'suiteId':timeout_id})['aggregate']==expired['aggregate'],'AI failure changed canonical suite score')
    results.append({'mode':'timeout','suiteId':timeout_id,'status':'passed'})
    # Leave an unfinished paper for the harness's actual process restart.
    library()
    start_custom('simulation', 'p1-medium-57')
    wait_part(1)
    restart_id = driver.script("return new URLSearchParams(location.hash.split('?')[1]).get('suiteSessionId')")
    filled = driver.script('''
        const text = document.querySelector('#question-groups input[type=text][name=q5]');
        const choice = document.querySelector('#question-groups input[type=radio][name=q1][value=A]');
        if (!text || !choice || text.disabled || choice.disabled || text.closest('[inert]')) return false;
        text.value = 'RESTART-SUITE';
        text.dispatchEvent(new Event('input', {bubbles:true}));
        choice.click();
        return true;
    ''')
    require(filled, 'restart fixture lost its editable fill-in or choice')
    leave_to_overview(restart_id)
    restart_session = invoke(driver,'suite_get',{'suiteId':restart_id})
    restart_asset = restart_session['sequence'][0]['assetId']
    require(restart_asset == 'p1-medium-57', 'restart fixture opened the wrong passage')
    draft = invoke(driver, 'reading_get_open_draft', {'assetId': restart_asset, 'suiteId': restart_id})
    answers = {row['questionId']: row['answer'] for row in draft['attempt']['answers']}
    require(answers.get('q5') == 'RESTART-SUITE' and answers.get('q1') == 'A',
            'restart fixture failed to persist the fill-in and the choice')
    results.append({'mode':'restart','suiteId':restart_id,'elapsedMs':restart_session['workflow']['elapsedMs'], 'assetId':restart_asset,'status':'pending'})
    return results


def edit_before_forced_exit(driver, invoke, wait, receipts):
    receipt = next(item for item in receipts if item['mode'] == 'restart')
    driver.script("location.hash=arguments[0]", [
        f"#/reading/{receipt['assetId']}?suiteSessionId={receipt['suiteId']}&suiteContinue=1"
    ])
    latest = 'AUTOSAVED-BEFORE-FORCED-EXIT'
    wait(driver, """
        const text = document.querySelector('#question-groups input[type=text][name=q5]');
        if (!text || text.disabled || text.closest('[inert]')) return false;
        text.value = arguments[0];
        text.dispatchEvent(new Event('input', {bubbles: true}));
        return true;
    """, args=[latest], label='editing the unfinished suite before forced exit')
    wait(driver, """
        return window.__TAURI_INTERNALS__.invoke('reading_get_open_draft', {
            assetId: arguments[0], suiteId: arguments[1]
        }).then(reply => reply.ok && reply.data.attempt?.answers.some(answer =>
            answer.questionId === 'q5' && answer.answer === arguments[2]));
    """, args=[receipt['assetId'], receipt['suiteId'], latest], label='active suite autosave acknowledged by Rust')
    session = invoke(driver, 'suite_get', {'suiteId': receipt['suiteId']})
    receipt['elapsedBeforeForcedExitMs'] = session['workflow']['elapsedMs']
    receipt['autosavedFillIn'] = latest


def read_forced_exit_checkpoint(conn, require, receipts):
    receipt = next(item for item in receipts if item['mode'] == 'restart')
    row = conn.execute('SELECT workflow_json FROM reading_suites WHERE id=?', [receipt['suiteId']]).fetchone()
    require(row is not None, 'forced exit lost the durable suite')
    elapsed = json.loads(row[0])['elapsedMs']
    require(elapsed >= receipt['elapsedBeforeForcedExitMs'], 'suite clock went backwards during forced exit')
    receipt['elapsedMs'] = elapsed


def check_suite_restart(driver, invoke, wait, require, receipts):
    receipt = next(item for item in receipts if item['mode']=='restart')
    session = invoke(driver,'suite_get',{'suiteId':receipt['suiteId']})
    require(session['status']=='active' and not session['timer']['running'] and session['workflow']['elapsedMs']==receipt['elapsedMs'], 'native restart changed suite checkpoint')
    if 'autosavedFillIn' in receipt:
        draft = invoke(driver, 'reading_get_open_draft', {'assetId': receipt['assetId'], 'suiteId': receipt['suiteId']})
        answers = {row['questionId']: row['answer'] for row in draft['attempt']['answers']}
        require(answers.get('q5') == receipt['autosavedFillIn'] and answers.get('q1') == 'A',
                'forced exit lost an acknowledged fill-in or choice')
    driver.script("location.hash=arguments[0];return true",[f"#/reading/{receipt['assetId']}?suiteSessionId={receipt['suiteId']}"])
    wait(driver,"return !!document.querySelector('.suite-pause-cover')",label='restart remains paused')
    wait(driver, """
        const text = document.querySelector('#question-groups input[type=text][name=q5]');
        const choice = document.querySelector('#question-groups input[type=radio][name=q1][value=A]');
        return text?.value === arguments[0] && choice?.checked === true;
    """, args=[receipt.get('autosavedFillIn', 'RESTART-SUITE')],
         label='restart restores both the acknowledged fill-in and the choice')
    receipt['status']='passed'
