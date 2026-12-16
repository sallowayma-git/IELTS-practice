import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { environment, openHost, root, mode, saveReport } from './helpers/readingQualification.mjs';

// Bounded Node B evidence; final integrated release qualification belongs to #353.
const env = await environment();
const output = path.join(root, 'developer/tests/e2e/reports/issue-351');
fs.mkdirSync(output, { recursive: true });
const source = JSON.parse(fs.readFileSync(path.join(root, 'developer/data/reading-passage-translations/p1-medium-247.json'), 'utf8'));
const expected = source.units.filter(unit => unit.unitType === 'paragraph');
const report = { ...env.provenance, expectedParagraphs: expected.length };

async function checkReader(host) {
    await host.evaluate(async () => launchBrowseReadingVocab('p1-medium-247'));
    await host.waitForFunction(() => document.querySelectorAll('.vocab-paragraph-card').length === 9
        && [...document.querySelectorAll('.vocab-trans-text')].every(node => node.textContent !== '加载中...'));
    const rows = await host.evaluate(() => [...document.querySelectorAll('.vocab-paragraph-card')].map(card => ({
        id: card.dataset.paragraphId, letter: card.dataset.letter,
        source: card.querySelector('.vocab-paragraph-text').textContent.trim(),
        translation: card.querySelector('.vocab-trans-text').textContent.trim(),
        visible: getComputedStyle(card.querySelector('.vocab-translation-card')).display !== 'none'
    })));
    for (let index = 0; index < 9; index++) {
        assert.equal(rows[index].id, `p-${index + 1}`);
        assert.equal(rows[index].letter, String.fromCharCode(65 + index));
        assert.equal(rows[index].source, expected[index].sourceText);
        assert.equal(rows[index].translation, expected[index].translationZh);
    }
    return rows;
}

try {
    const context = await env.browser.newContext();
    const host = await openHost(context, env);
    report.reader = await checkReader(host);
    await host.screenshot({ path: path.join(output, `${mode}-reader.png`), fullPage: true });
    await host.locator('#vocab-reader-back-btn').click();
    assert.deepEqual(await checkReader(host), report.reader, 'reopening retains the paragraph mapping');
    await host.reload();
    await host.waitForFunction(() => window.app?.isInitialized === true, null, { timeout: 60000 });
    await host.evaluate(async () => {
        await AppData.ready; await LicenseModal.accept();
        await window.ensureBrowseGroup(); await AppEntry.ensureSessionSuiteReady();
    });
    assert.deepEqual(await checkReader(host), report.reader, 'reload retains the paragraph mapping');
    report.readerReopenAndReload = 'pass';
    // Visibility is reported, not overridden: the shared reader currently hides
    // translations without a UI toggle. That general behavior is outside #351.
    report.readerVisibility = 'Existing shared hidden state retained; no translation toggle in this scope.';
    await host.locator('#vocab-reader-back-btn').click();
    await host.evaluate(() => {
        window.__castleReady = false;
        addEventListener('message', event => {
            if (event.data?.type === 'SESSION_READY' && event.data.data?.examId === 'p1-medium-247') window.__castleReady = true;
        });
    });
    const [popup] = await Promise.all([
        host.waitForEvent('popup'),
        host.evaluate(() => window.app.openExam('p1-medium-247'))
    ]);
    await popup.waitForSelector('#question-groups .unified-group');
    await host.waitForFunction(() => window.__castleReady);
    for (const [id, answer] of Object.entries({ q1: 'TRUE', q2: 'NOT GIVEN', q3: 'FALSE', q4: 'TRUE' })) {
        await popup.locator(`input[name="${id}"][value="${answer}"]`).check();
    }
    for (const answer of ['C', 'E', 'F']) await popup.locator(`input[name="q5-q6-q7"][value="${answer}"]`).check();
    for (const [id, answer] of Object.entries({ q8: 'masons', q9: 'holes', q10: 'metal wedges', q11: 'splits', q12: 'bricks', q13: 'heating' })) {
        await popup.locator(`input[name="${id}"]`).fill(answer);
    }
    await popup.locator('#submit-btn').click();
    await popup.waitForFunction(() => document.querySelectorAll('.reading-passage-explanation').length === 9);
    report.review = await popup.evaluate(() => [...document.querySelectorAll('.reading-passage-explanation')].map(card => ({
        source: card.previousElementSibling.textContent.trim(),
        translation: card.querySelector('.reading-explanation-card__text').textContent.trim()
    })));
    for (let index = 0; index < 9; index++) {
        assert.equal(report.review[index].source, expected[index].sourceText);
        assert.equal(report.review[index].translation, expected[index].translationZh);
    }
    report.score = await popup.locator('#results').textContent();
    assert.match(report.score, /得分\s*13\s*\/\s*13/);
    report.questionExplanations = await popup.evaluate(() => {
        const explanation = __READING_EXPLANATION_DATA__.get('p1-medium-247');
        const text = document.querySelector('#question-groups').textContent;
        return explanation.questionExplanations.flatMap(section => section.items)
            .map(item => ({ id: item.questionId, present: text.includes(item.text) }));
    });
    assert.equal(report.questionExplanations.length, 13);
    assert.ok(report.questionExplanations.every(item => item.present), 'all 13 complete explanations are rendered');
    await popup.screenshot({ path: path.join(output, `${mode}-review.png`), fullPage: true });
    report.status = 'mapped';
} catch (error) {
    report.error = error.stack;
    report.status = 'fail';
    process.exitCode = 1;
} finally {
    saveReport(`issue-351/${mode}-browser.json`, report);
    await env.close();
}
console.log(JSON.stringify({ status: report.status, reader: report.reader?.length,
    visible: report.reader?.filter(row => row.visible).length, review: report.review?.length, error: report.error }));
