"""Synthetic listening history: real host/storage, native reset and readonly replay."""
from __future__ import annotations

import json
import threading
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[3]


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, *_args):
        pass


def fixture(bundle: str) -> str:
    return """<!doctype html><meta charset="utf-8"><title>Synthetic listening review</title>
<button id="finish-btn">Finish</button><button id="clear-btn">Reset</button>
<button id="toggle-notes-btn">Notes</button><textarea id="notes-textarea"></textarea>
<main class="shell"><section id="questionsPage">
<div class="question-block" id="q-anchor-1"><input type="text" name="q1"><span data-feedback-for="1"></span></div>
<div class="question-block" id="q-anchor-2"><input type="radio" name="q2" value="A"><input type="radio" name="q2" value="B"><span data-feedback-for="2"></span></div>
<div class="question-block" id="q-anchor-3"><input type="checkbox" name="q3_4" value="A"><input type="checkbox" name="q3_4" value="B"><input type="checkbox" name="q3_4" value="C"><input type="checkbox" name="q3_4" value="D"><span data-feedback-for="3_4"></span></div>
<div id="results-card"><div id="results-table-host"></div></div>
</section></main><div id="transcript-panel"></div>
<script>
window.CONFIG_DATA = {part:1,questionList:[1,2,3,4],answerKey:{text:{q1:'original'},single:{q2:'A'},multiple:{q3_4:['A','B']}}};
window.finishCount=0; window.resetCount=0;
function resetTest() {
  window.resetCount++; App.state.isReviewing=false;
  document.querySelector('[name=q1]').value='';
  document.querySelectorAll('input:checked').forEach(el=>el.checked=false);
  document.getElementById('results-card').classList.remove('show');
  document.getElementById('results-table-host').textContent='';
}
window.App = {config:CONFIG_DATA,state:{isReviewing:false},resetTest,
 finishTest() {
  finishCount++; this.state.isReviewing=true;
  const selected=Array.from(document.querySelectorAll('[name=q3_4]:checked')).map(el=>el.value);
  const answers=[document.querySelector('[name=q1]').value,document.querySelector('[name=q2]:checked')?.value||'',selected[0]||'',selected[1]||''];
  const correct=['original','A','A','B'];
  const rows=answers.map((answer,i)=>({q:i+1,userAnswer:answer,correctAnswer:correct[i],isCorrect:answer===correct[i]}));
  document.getElementById('results-table-host').innerHTML='<table class="results-table"><tbody>'+rows.map(r=>'<tr><td>'+r.q+'</td><td>'+r.userAnswer+'</td><td>'+r.correctAnswer+'</td><td>'+(r.isCorrect?'✓':'✗')+'</td></tr>').join('')+'</tbody></table>';
  document.getElementById('results-card').classList.add('show');
  return {rows};
 }};
// The reset listener deliberately captures the original function.
document.getElementById('clear-btn').addEventListener('click',resetTest);
document.getElementById('finish-btn').addEventListener('click',()=>App.finishTest());
</script><script src="BUNDLE"></script>""".replace("BUNDLE", bundle)


def snapshot(host):
    host.bring_to_front()
    return host.evaluate("async()=>await AppData.practice.list({projection:'full'})")


def verify_suite_navigation(context, host, base, source, mode):
    legacy = source.with_name("legacy.html")
    legacy.write_text('''<!doctype html><meta charset="utf-8"><title>Legacy data-q listening</title>
<input data-q="31"><input type="text" id="unrelated" data-q="q32">
<input name="q33"><input type="text" name="unrelated" data-q="34">
<textarea id="notes-textarea"></textarea><input id="unrelated-search" value="keep">
<script>window.CONFIG_DATA={answerKey:{text:{q31:'changed',q32:'changed',q33:'changed',q34:'changed'}}};</script>
<script src="''' + base + 'js/bundles/listening-record-bridge.bundle.js"></script>', encoding="utf-8")
    suite_id = host.evaluate("""async ({url,path})=>{
      window.__legacyExam={...__fixtureExam,id:'listening-legacy-fixture',filename:'legacy.html',path};
      const originalPath=window.buildResourcePath;
      window.buildResourcePath=(exam)=>exam.id===__legacyExam.id?url:originalPath(exam);
      window.resolveExamForPracticeRecord=async(entry)=>entry.examId===__legacyExam.id?__legacyExam:__fixtureExam;
      const entry=(examId,values,noteText)=>({examId,answers:values,noteText,duration:70,
        answerComparison:Object.fromEntries(Object.entries(values).map(([q,userAnswer])=>[q,{userAnswer,correctAnswer:userAnswer,isCorrect:true}])),
        scoreInfo:{correct:4,total:4},type:'listening'});
      const record={id:'listening-suite-review',examId:__fixtureExam.id,type:'listening',status:'completed',
        startTime:'2026-11-29T10:00:00Z',scoreInfo:{correct:12,total:12},suiteEntries:[
          entry(__fixtureExam.id,{q1:'first',q2:'A',q3:'A',q4:'B'},'studio note'),
          entry(__legacyExam.id,{q31:'accommodation',q32:'saved',q33:'named',q34:'fallback'},'second note'),
          entry(__legacyExam.id,{q31:'',q32:'last',q33:'',q34:'final'},'third note')]};
      await AppData.practice.completeAttempt({record,operationId:'fixture-suite-review'});
      return record.id;
    }""", {"url": base + legacy.relative_to(ROOT).as_posix(), "path": legacy.parent.relative_to(ROOT).as_posix() + "/"})
    before = snapshot(host)
    with context.expect_page() as reopened:
        host.evaluate("async id=>window.app.openPracticeRecordReplay(await AppData.practice.get(id,{projection:'full'}))", suite_id)
    page = reopened.value

    def current_frame():
        page.wait_for_load_state()
        if mode == "http":
            page.wait_for_selector("#listening-practice-frame")
            return page.query_selector("#listening-practice-frame").content_frame()
        return page

    frame = current_frame()
    frame.wait_for_function("()=>document.getElementById('listening-review-nav')?.textContent.includes('1 / 3')")
    assert frame.locator('[data-review-nav="prev"]').is_disabled()
    frame.locator('[data-review-nav="next"]').click()
    # Different exams reuse the popup and reload its frame/document.
    page.wait_for_function("()=>window.__listeningBridgeGetState?.().examId==='listening-legacy-fixture'")
    frame = current_frame()
    frame.wait_for_function("()=>document.getElementById('listening-review-nav')?.textContent.includes('2 / 3')")
    assert frame.evaluate("()=>!window.__listeningReviewStudio"), "exercise basic fallback, not Studio"
    for selector, value in [('[data-q="31"]', 'accommodation'), ('[data-q="q32"]', 'saved'), ('[name="q33"]', 'named'), ('[data-q="34"]', 'fallback')]:
        assert frame.locator(selector).input_value() == value
        assert frame.locator(selector).evaluate("el=>el.readOnly")
    assert frame.locator('#unrelated-search').input_value() == 'keep'
    assert not frame.locator('#unrelated-search').evaluate("el=>el.readOnly")
    frame.evaluate("""()=>{
      const s=__listeningBridgeGetState();
      window.dispatchEvent(new MessageEvent('message',{source:window.opener||window.parent,
        origin:s.parentOrigin,data:{source:'exam_host',type:'REVIEW_CONTEXT',data:{
          examId:s.examId,windowSessionToken:'invalid',reviewSessionId:'forged',currentIndex:8,total:9,canNext:true}}}));
    }""")
    assert '2 / 3' in frame.locator('#listening-review-nav').inner_text()
    # Repeated clicks target the same absolute index; no skipped entries.
    frame.locator('[data-review-nav="next"]').evaluate("el=>{el.click();el.click();}")
    frame.wait_for_function("()=>document.getElementById('listening-review-nav')?.textContent.includes('3 / 3')")
    assert frame.locator('[data-review-nav="next"]').is_disabled()
    assert frame.locator('[data-q="31"]').input_value() == ''
    assert frame.locator('[name="q33"]').input_value() == ''
    assert frame.locator('#notes-textarea').input_value() == 'third note'
    frame.locator('[data-review-nav="prev"]').click()
    frame.wait_for_function("()=>document.getElementById('listening-review-nav')?.textContent.includes('2 / 3')")
    assert frame.locator('[data-q="31"]').input_value() == 'accommodation'
    frame.locator('[data-review-nav="prev"]').click()
    page.wait_for_function("()=>window.__listeningBridgeGetState?.().examId==='listening-review-fixture'")
    frame = current_frame()
    frame.wait_for_function("()=>document.getElementById('listening-review-nav')?.textContent.includes('1 / 3')")
    assert frame.locator('[name="q1"]').input_value() == 'first'
    assert snapshot(host) == before, "entry navigation must not save, alter or duplicate history"
    page.close()


def main():
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietHandler, directory=str(ROOT)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    results = []
    try:
        with TemporaryDirectory(prefix="listening-replay-", dir=ROOT / "developer/tests") as temp, sync_playwright() as pw:
            source = Path(temp) / "fixture.html"
            browser = pw.chromium.launch(headless=True)
            for mode in ("http", "file"):
                base = f"http://127.0.0.1:{server.server_port}/" if mode == "http" else ROOT.as_uri() + "/"
                source.write_text(fixture(base + "js/bundles/listening-record-bridge.bundle.js"), encoding="utf-8")
                context = browser.new_context()
                messages = []
                context.on("console", lambda msg: messages.append(msg.text))
                context.on("page", lambda page: page.on("pageerror", lambda error: messages.append(str(error))))
                host = context.new_page()
                host.goto(base + "index.html?view=practice")
                host.wait_for_function("()=>window.app?.isInitialized && window.AppData")
                host.evaluate("async()=>{await AppData.ready;await window.ensureBrowseGroup();await window.app._practiceRecorderRebindPromise;if(window.LicenseModal)await LicenseModal.accept();}")
                relative = source.relative_to(ROOT).as_posix()
                with context.expect_page() as opened:
                    host.evaluate("""async ({url,path})=>{
                      window.__fixtureExam={id:'listening-review-fixture',type:'listening',title:'Synthetic listening review',category:'P1',path,filename:'fixture.html',hasHtml:true};
                      window.buildResourcePath=()=>url;
                      window.resolveExamForPracticeRecord=async()=>__fixtureExam;
                      window.resolveActiveLibraryIndex=async()=>[__fixtureExam];
                      await window.app.openExam(__fixtureExam.id,{examDefinition:__fixtureExam});
                    }""", {"url": base + relative, "path": relative.rsplit("/", 1)[0] + "/"})
                child = opened.value
                child.wait_for_load_state()
                practice = child
                if mode == "http":
                    child.wait_for_selector("#listening-practice-frame")
                    practice = child.query_selector("#listening-practice-frame").content_frame()
                practice.wait_for_function("()=>window.__listeningBridgeGetState?.().initialized && window.__listeningReviewStudio")
                practice.evaluate("""()=>{
                  document.querySelector('[name=q1]').value='original';
                  document.querySelector('[name=q2][value=A]').checked=true;
                  document.querySelector('[name=q3_4][value=A]').checked=true;
                  document.querySelector('[name=q3_4][value=B]').checked=true;
                  document.getElementById('notes-textarea').value='saved notes';
                  document.getElementById('finish-btn').click();
                  document.getElementById('clear-btn').click();
                  document.getElementById('clear-btn').click();
                }""")
                try:
                    practice.wait_for_function("()=>window.resetCount===1", timeout=15000)
                except Exception:
                    print(json.dumps(messages[-35:], ensure_ascii=True))
                    print(practice.evaluate("()=>({reset:resetCount,complete:__listeningBridgeGetState().completed,session:__listeningBridgeGetState().sessionId})"))
                    raise
                first = snapshot(host)
                assert len(first) == 1, first
                assert first[0]["answers"]["q1"] == "original"
                practice.evaluate("""()=>{document.querySelector('[name=q1]').value='second';App.finishTest();}""")
                practice.wait_for_function("()=>__listeningBridgeGetState().completed", timeout=30000)
                records = snapshot(host)
                assert len(records) == 2
                assert next(r for r in records if r["id"] == first[0]["id"]) == first[0]
                child.close()

                with context.expect_page() as reopened:
                    host.evaluate("""async id=>{
                      const record=await AppData.practice.get(id,{projection:'full'});
                      window.__expectedReplay=window.app._buildReviewReplayEntriesFromRecord(record)[0];
                      await window.app.openPracticeRecordReplay(record);
                    }""", first[0]["id"])
                replay = reopened.value
                replay.wait_for_load_state()
                replay_frame = replay
                if mode == "http":
                    replay.wait_for_selector("#listening-practice-frame")
                    replay_frame = replay.query_selector("#listening-practice-frame").content_frame()
                replay_frame.wait_for_function("()=>window.__listeningReviewStudio?.state.isHistoricalReplay", timeout=20000)
                assert replay_frame.evaluate("()=>finishCount") == 0, "history must not invoke native submit"
                assert replay_frame.locator("[name=q1]").input_value() == "original"
                assert replay_frame.locator("#notes-textarea").input_value() == "saved notes"
                assert replay_frame.locator("[name=q1]").evaluate("el=>el.readOnly")
                assert replay_frame.locator("#notes-textarea").evaluate("el=>el.readOnly")
                assert replay_frame.locator("[name=q2][value=A]").is_disabled()
                replay_frame.wait_for_function("()=>!!document.querySelector('link[data-listening-review-studio]')?.sheet")
                expected = host.evaluate("()=>__expectedReplay")
                assert replay_frame.evaluate("()=>__listeningReviewStudio.state.grading.correctCount") == expected["scoreInfo"]["correct"]
                # Source answer changes and conflicting aliases cannot rewrite historical results.
                replay_frame.evaluate("()=>{CONFIG_DATA.answerKey.text.q1='changed';CONFIG_DATA.answerKey.multiple.q3_4=['C','D'];}")
                host.evaluate("""entry=>{
                  entry.answers.q1=''; entry.answerComparison.q1.userAnswer='stale';
                  entry.answers.q3_4=['A','B']; entry.answerComparison.q3.userAnswer='C';entry.answerComparison.q4.userAnswer='D';
                  window.app._postExamMessage(entry.examId,window.app.examWindows.get(entry.examId).window,'REPLAY_PRACTICE_RECORD',
                    {recordId:'alias-regression',reviewSessionId:'synthetic-review',entry});
                }""", expected)
                replay_frame.wait_for_function("()=>document.querySelector('[name=q1]').value===''")
                assert replay_frame.locator("[name=q3_4]:checked").evaluate_all("els=>els.map(el=>el.value)") == ["A", "B"]
                assert replay_frame.evaluate("()=>__listeningReviewStudio.state.grading.byQ[3].status") == "correct"
                assert replay_frame.evaluate("()=>__listeningReviewStudio.state.grading.rows.length") == 4
                replay_frame.evaluate("()=>{App.finishTest();App.resetTest();document.getElementById('clear-btn').click();}")
                assert replay_frame.evaluate("()=>finishCount+resetCount") == 0
                assert snapshot(host) == records, "replay must not change completed records"
                replay.screenshot(path=str(ROOT / "developer/tests/e2e/reports" / f"listening-history-{mode}.png"), full_page=True)
                host.evaluate("""async id=>{
                  await window.syncPracticeRecords({forceRender:true});
                  window.__replayLaunches=0;
                  window.__originalReplay=window.app.openPracticeRecordReplay;
                  window.__originalOpen=window.open;
                  window.app.openPracticeRecordReplay=async()=>{window.__replayLaunches++;};
                  window.open=()=>({closed:false,close(){this.closed=true;}});
                  const row=document.querySelector('.history-item[data-record-id="'+id+'"]');
                  if(!row) throw new Error('history row missing');
                  const button=row.querySelector('[data-record-action="replay"]');
                  button.dispatchEvent(new MouseEvent('click',{bubbles:true,detail:1}));
                  button.dispatchEvent(new MouseEvent('click',{bubbles:true,detail:2}));
                  button.dispatchEvent(new MouseEvent('dblclick',{bubbles:true,detail:2}));
                }""", first[0]["id"])
                host.wait_for_function("()=>window.__replayLaunches===1")
                host.evaluate("""id=>{
                  const row=document.querySelector('.history-item[data-record-id="'+id+'"]');
                  row.dispatchEvent(new MouseEvent('dblclick',{bubbles:true,detail:2}));
                }""", first[0]["id"])
                host.wait_for_function("()=>window.__replayLaunches===2")
                host.evaluate("()=>{window.open=__originalOpen;window.app.openPracticeRecordReplay=__originalReplay;}")
                replay.close()
                verify_suite_navigation(context, host, base, source, mode)
                results.append({"mode": mode, "records": 2, "suiteEntries": 3, "replayWrites": 0, "status": "passed"})
                context.close()
            browser.close()
    finally:
        server.shutdown()
    print(json.dumps(results))


if __name__ == "__main__":
    main()
