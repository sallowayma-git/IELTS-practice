#!/usr/bin/env python3
"""Exercise answer entry, submission and full-score replay for updated passages."""
import asyncio
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reading_question_audit as audit

ROOT = Path(__file__).resolve().parents[3]


async def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--exam-id')
    parser.add_argument('--audit-report', type=Path, default=ROOT / 'developer/docs/evidence/passage-2026-12-01-r2-sync.json')
    parser.add_argument('--output-dir', type=Path, default=ROOT / 'developer/tests/e2e/reports/passage-release-sync')
    args = parser.parse_args()
    report = json.loads(args.audit_report.read_text(encoding='utf8'))
    changed = [row['examId'] for row in report['matches'] if row['contentStatus'] == 'aligned' and (row['changedGroups'] or row['passageChanged'] or row['answerChanges'])]
    if args.exam_id:
        changed = [exam_id for exam_id in changed if exam_id == args.exam_id]
        if not changed:
            raise ValueError('exam_not_in_changed_release')
    output = args.output_dir
    output.mkdir(parents=True, exist_ok=True)
    results = []
    async with audit.async_playwright() as playwright:
        browser = await audit._launch_browser(playwright)
        context = await browser.new_context()
        host = await context.new_page()
        await host.goto(audit.INDEX_URL, wait_until='load')
        await host.wait_for_function('() => window.app?.isInitialized === true', timeout=60000)
        await host.evaluate('async () => { await AppData.ready; await LicenseModal.accept(); await window.ensureBrowseGroup(); await AppEntry.ensureSessionSuiteReady(); }')
        await host.evaluate("""() => {
            window.__passageReady = new Set();
            addEventListener('message', event => {
                if (event.data?.type === 'SESSION_READY') window.__passageReady.add(event.data.data?.examId);
            });
        }""")
        for exam_id in changed:
            text = (ROOT / 'assets/generated/reading-exams' / (exam_id + '.js')).read_text(encoding='utf8')
            start = text.index('{', text.index('.register('))
            dataset, _ = json.JSONDecoder().raw_decode(text[start:])
            result = {'examId': exam_id, 'status': 'pass', 'fillFailures': []}
            popup = None
            try:
                async with host.expect_popup(timeout=30000) as pending:
                    await host.evaluate('(examId) => window.app.openExam(examId)', exam_id)
                popup = await pending.value
                await popup.wait_for_selector('#question-groups .unified-group', timeout=30000)
                await host.wait_for_function('(examId) => window.__passageReady.has(examId)', arg=exam_id, timeout=30000)
                await popup.evaluate("""() => {
                    const original = ReadingTimingController.prototype.freezeAll;
                    ReadingTimingController.prototype.freezeAll = async function(...args) {
                        try { return await original.apply(this, args); }
                        catch(error) { window.__passageTimingFailure = {message: error.message, code: error.code, contexts: args[0]?.map(p => ({...p.context, dataset: !!p.context.dataset})), stack: error.stack}; throw error; }
                    };
                }""")
                for qid in dataset['questionOrder']:
                    filled = await popup.evaluate(audit.JS_APPLY_ANSWER, {'questionId': qid, 'displayId': dataset.get('questionDisplayMap', {}).get(qid, ''), 'answer': dataset['answerKey'][qid]})
                    if not filled.get('ok'):
                        result['fillFailures'].append({'questionId': qid, 'detail': filled})
                await popup.click('#submit-btn')
                await popup.wait_for_function("() => document.querySelectorAll('#results tbody tr').length > 0", timeout=15000)
                actual = await popup.evaluate(audit.JS_READ_RESULTS)
                result['uiResult'] = actual
                if next(row for row in report['matches'] if row['examId'] == exam_id).get('created'):
                    text = (ROOT / 'assets/generated/reading-explanations' / (exam_id + '.js')).read_text(encoding='utf8')
                    explanation, _ = json.JSONDecoder().raw_decode(text[text.index('{', text.index('.register(')):])
                    await popup.wait_for_function('(count) => document.querySelectorAll(".reading-passage-explanation").length === count', arg=len(explanation['passageNotes']))
                    rendered = await popup.evaluate('() => ({notes: [...document.querySelectorAll(".reading-passage-explanation")].map(card => ({text:card.textContent, source:card.previousElementSibling.textContent})), questions: document.getElementById("question-groups").textContent})')
                    compact = lambda value: ''.join(c for c in value.casefold() if c.isalnum())
                    for note, card in zip(explanation['passageNotes'], rendered['notes']):
                        assert note['text'] in card['text'] and compact(note['sourceText']) in compact(card['source']), 'paragraph translation must match its source paragraph'
                    for section in explanation['questionExplanations']:
                        for item in section['items']:
                            assert item['text'] in rendered['questions'], 'every answer explanation must be visible'
                    assert await host.evaluate('(id) => !ResourceCore.isPdfAvailable(__READING_EXAM_MANIFEST__[id])', exam_id)
                    result['translatedParagraphs'] = len(rendered['notes'])
                    result['explanationItems'] = sum(len(s['items']) for s in explanation['questionExplanations'])
                    result['pdfAvailable'] = False
                    await popup.screenshot(path=str(output / (exam_id + '-review.png')), full_page=True)
                if result['fillFailures'] or actual['incorrectRows'] or actual['unansweredRows'] or actual['scoreCorrect'] != actual['scoreTotal']:
                    result.update(status='fail', error='answer_entry_or_scoring')
            except Exception as exc:
                result.update(status='fail', error=str(exc), failureType='browser')
                if popup and not popup.is_closed():
                    result['diagnostics'] = await popup.evaluate('async () => { try { return await AppDiagnosticStore.snapshot({limit:10}); } catch(error) { return String(error); } }')
                    result['timingFailure'] = await popup.evaluate('() => window.__passageTimingFailure')
            finally:
                if popup and not popup.is_closed():
                    if result['status'] == 'fail':
                        await popup.screenshot(path=str(output / (exam_id + '.png')), full_page=True)
                    await popup.close()
            results.append(result)
            print(json.dumps({'examId': exam_id, 'status': result.get('status'), 'error': result.get('error'), 'fills': result.get('fillFailures', [])}), flush=True)
            (output / 'report.json').write_text(json.dumps({'audited': len(results), 'results': results}, ensure_ascii=False, indent=2), encoding='utf8')
            if result.get('failureType') == 'browser':
                break
        await browser.close()
    summary = {'expected': len(changed), 'audited': len(results), 'results': results}
    (output / 'report.json').write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding='utf8')
    return 0 if len(results) == len(changed) and all(row.get('status') == 'pass' for row in results) else 1


if __name__ == '__main__':
    raise SystemExit(asyncio.run(main()))
