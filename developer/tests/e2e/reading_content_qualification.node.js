import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { createHash } from 'node:crypto';
import { checkout, environment, openHost, root, mode, saveReport } from './helpers/readingQualification.mjs';

// #353 inherits #351's content-only scope. Observe reader visibility; do not
// inject a display control or claim acceptance of the deferred shared toggle.
const ids = ['p3-low-240', 'p1-medium-247'];
const output = process.env.READING_CONTENT_REPORT_DIR
    || path.join(checkout, 'developer/tests/e2e/reports/issue-353');
fs.mkdirSync(output, { recursive: true });
const sha256 = value => createHash('sha256').update(value).digest('hex');
function payload(directory, id) {
    let result;
    const registry = { register(key, data) { assert.equal(key, id); result = JSON.parse(JSON.stringify(data)); } };
    vm.runInNewContext(fs.readFileSync(path.join(root, `assets/generated/${directory}/${id}.js`), 'utf8'), {
        window: { __READING_EXAM_DATA__: registry, __READING_EXPLANATION_DATA__: registry }
    });
    assert.ok(result, `${id}: registered payload`);
    return result;
}
const exams = Object.fromEntries(ids.map(id => [id, payload('reading-exams', id)]));
const explanations = Object.fromEntries(ids.map(id => [id, payload('reading-explanations', id)]));
const paragraphs = JSON.parse(fs.readFileSync(path.join(checkout,
    'developer/data/reading-passage-translations/p1-medium-247.json'), 'utf8')).units
    .filter(unit => unit.unitType === 'paragraph');
const env = await environment();
const report = { ...env.provenance, scope: 'Integrated content; shared intensive-reader visibility control deferred',
    cases: [], resourceFailures: [], optionalListeningAbsences: [], pageErrors: [], loadedResources: [] };
const loaded = new Set();
function resourceFailure(failure) {
    // The redistributable reading package intentionally excludes local listening
    // content. Keep its known optional probe visible, separate from load failures.
    if (failure.path === 'assets/generated/listening-exams/manifest.js'
        && !fs.existsSync(path.join(root, failure.path))) report.optionalListeningAbsences.push(failure);
    else report.resourceFailures.push(failure);
}
function resourcePath(url) {
    const pathname = decodeURIComponent(new URL(url).pathname).replaceAll('\\', '/');
    return pathname.match(/(?:^|\/)((?:assets|js|css)\/.*)$/)?.[1] || '';
}

async function readyAfterReload(host) {
    await host.waitForFunction(() => window.app?.isInitialized === true, null, { timeout: 60000 });
    await host.evaluate(async () => {
        await AppData.ready; await LicenseModal.accept();
        await window.ensureBrowseGroup(); await AppEntry.ensureSessionSuiteReady();
    });
}

async function records(host) {
    return host.evaluate(async () => (await AppData.practice.list({ projection: 'full' })).map(record => {
        // Closing a practice window can materialize an empty annotation envelope.
        // Ignore only that default shape; retain every nonempty saved annotation.
        if (record.annotations && Object.values(record.annotations).every(annotation =>
            Object.entries(annotation).every(([key, value]) =>
                ['highlights', 'markedQuestions', 'noteOutlines', 'notes'].includes(key)
                    ? Array.isArray(value) && value.length === 0
                    : key === 'noteText' ? value === '' : key === 'scrollY' && value === 0))) {
            delete record.annotations;
        }
        return record;
    }));
}

async function review(page, id) {
    const exam = exams[id];
    const expected = explanations[id].questionExplanations.flatMap(section => section.items);
    await page.waitForFunction(count => document.querySelectorAll(
        '.reading-question-explanation,.reading-question-explanation-item').length === count,
    expected.length, { timeout: 30000 });
    const actual = await page.evaluate(() => [...document.querySelectorAll(
        '.reading-question-explanation,.reading-question-explanation-item')].map(card => ({
        label: card.querySelector('.reading-explanation-card__label').textContent.trim(),
        text: card.querySelector('.reading-explanation-card__text').textContent.trim(),
        groupId: card.closest('.unified-group')?.dataset.groupId,
        visible: !!card.getClientRects().length
    })));
    assert.equal(actual.length, exam.questionOrder.length);
    assert.equal(new Set(actual.map(row => row.label)).size, expected.length, 'unique explanation cards');
    for (const item of expected) {
        const number = Number(exam.questionDisplayMap[item.questionId]);
        assert.equal(item.questionNumber, number);
        const row = actual.find(row => new RegExp(`^Q${number}(?:\\s|$)`).test(row.label));
        assert.ok(row?.visible, `${id}: visible Q${number}`);
        assert.equal(row.text, item.text.trim(), `${id}: exact Q${number} answer/evidence/rationale`);
        assert.equal(row.groupId, exam.questionGroups.find(group => group.questionIds.includes(item.questionId)).groupId);
    }
    assert.match(await page.locator('#results').textContent(),
        new RegExp(`得分\\s*${expected.length}\\s*/\\s*${expected.length}`));
    if (id === 'p1-medium-247') {
        const notes = await page.evaluate(() => [...document.querySelectorAll('.reading-passage-explanation')].map(card => ({
            source: card.previousElementSibling.textContent.trim(),
            translation: card.querySelector('.reading-explanation-card__text').textContent.trim(),
            visible: !!card.getClientRects().length
        })));
        assert.equal(notes.length, 9);
        notes.forEach((note, index) => {
            assert.equal(note.source, paragraphs[index].sourceText);
            assert.equal(note.translation, paragraphs[index].translationZh);
            assert.equal(note.visible, true);
        });
    }
    return { score: `${expected.length}/${expected.length}`, questionIds: expected.map(item => item.questionId),
        displayNumbers: expected.map(item => item.questionNumber), exactExplanationMapping: true,
        visiblePassageTranslations: id === 'p1-medium-247' ? 9 : 0 };
}

async function fillCurrentAnswers(page, exam) {
    for (const group of exam.questionGroups) {
        for (const id of group.questionIds) {
            const answer = exam.answerKey[id];
            if (group.kind === 'multi_choice') {
                await page.locator(`input[name="${group.questionIds.join('-')}"][value="${answer}"]`).check();
            } else if (['yes_no_not_given', 'true_false_not_given', 'single_choice'].includes(group.kind)) {
                await page.locator(`input[name="${id}"][value="${answer}"]`).check();
            } else {
                await page.locator(`#question-groups input[name="${id}"]`).fill(answer);
            }
        }
    }
}

async function qualifyExam(host, id) {
    const before = await records(host);
    const [practice] = await Promise.all([
        host.waitForEvent('popup'), host.evaluate(id => window.app.openExam(id), id)
    ]);
    await practice.waitForSelector('#question-groups .unified-group');
    await host.waitForFunction(id => window.app.examWindows.get(id)?.dataCollectorReady, id);
    assert.deepEqual(await practice.evaluate(id => window.__READING_EXAM_DATA__.get(id), id), exams[id]);
    await fillCurrentAnswers(practice, exams[id]);
    await practice.locator('#submit-btn').click();
    const submitted = await review(practice, id);
    await host.waitForFunction(async id => (await AppData.practice.list()).some(record => record.examId === id), id);
    const after = await records(host);
    assert.equal(after.length, before.length + 1, 'one persisted record per submission');
    for (const old of before) assert.deepEqual(after.find(row => row.id === old.id), old, 'prior records preserved');
    const record = after.find(row => !before.some(old => old.id === row.id));
    assert.equal(record.examId, id);
    assert.equal(Number(record.correctAnswers), exams[id].questionOrder.length);
    assert.equal(Number(record.totalQuestions), exams[id].questionOrder.length);
    for (const qid of exams[id].questionOrder) {
        assert.equal(record.answerComparison[qid].isCorrect, true, `${id}: persisted ${qid} grading`);
        assert.equal(record.answerComparison[qid].correctAnswer, exams[id].answerKey[qid]);
    }
    await practice.screenshot({ path: path.join(output, `${mode}-${id}-submitted.png`), fullPage: true });
    await practice.close();
    await host.reload();
    await readyAfterReload(host);
    assert.deepEqual(await records(host), after, 'records survive host reload');
    for (let attempt = 0; attempt < 2; attempt++) {
        const [replay] = await Promise.all([
            host.waitForEvent('popup'),
            host.evaluate(async recordId => window.app.openPracticeRecordReplay(
                await AppData.practice.get(recordId, { projection: 'full' })), record.id)
        ]);
        assert.deepEqual(await review(replay, id), submitted, 'reopened review keeps exact mapping');
        await replay.reload();
        assert.deepEqual(await review(replay, id), submitted, 'reloaded review keeps exact mapping');
        await replay.close();
    }
    assert.deepEqual(await records(host), after, 'replay/reload does not duplicate or alter saved records');
    return { examId: id, ...submitted, savedRecordPreserved: true, reopenAttempts: 2, reviewReloads: 2,
        hostReload: true, duplicateCards: 0 };
}

async function reader(host) {
    await host.evaluate(() => launchBrowseReadingVocab('p1-medium-247'));
    await host.waitForFunction(() => document.querySelectorAll('.vocab-paragraph-card').length === 9
        && [...document.querySelectorAll('.vocab-trans-text')].every(node => node.textContent !== '加载中...'));
    const rows = await host.evaluate(() => [...document.querySelectorAll('.vocab-paragraph-card')].map(card => ({
        id: card.dataset.paragraphId, letter: card.dataset.letter,
        source: card.querySelector('.vocab-paragraph-text').textContent.trim(),
        translation: card.querySelector('.vocab-trans-text').textContent.trim(),
        visible: !!card.querySelector('.vocab-translation-card').getClientRects().length
    })));
    rows.forEach((row, index) => {
        assert.equal(row.id, `p-${index + 1}`);
        assert.equal(row.letter, String.fromCharCode(65 + index));
        assert.equal(row.source, paragraphs[index].sourceText);
        assert.equal(row.translation, paragraphs[index].translationZh);
    });
    // Check every real paragraph navigation anchor without altering visibility.
    for (const row of rows) {
        await host.locator(`#vocab-reader-tabs [data-para="${row.id}"]`).click();
        await host.waitForFunction(id => document.querySelector(
            `#vocab-reader-tabs [data-para="${id}"]`)?.classList.contains('active'), row.id);
        assert.deepEqual(await host.evaluate(() => [...document.querySelectorAll('.vocab-paragraph-card')]
            .filter(card => card.getClientRects().length).map(card => card.dataset.paragraphId)), [row.id]);
    }
    await host.locator('#vocab-reader-tabs [data-para="all"]').click();
    assert.equal(await host.locator('.vocab-paragraph-card:visible').count(), 9);
    return rows.map(({ id, letter, source, translation, visible }) => ({ id, letter,
        sourceSha256: sha256(source), translationSha256: sha256(translation), visible }));
}

try {
    const manifest = JSON.parse(fs.readFileSync(path.join(root, 'assets/generated/diagnostics/build-manifest.json')));
    const resources = [...ids.flatMap(id => [`assets/generated/reading-exams/${id}.js`,
        `assets/generated/reading-explanations/${id}.js`]), 'assets/generated/reading-explanations/manifest.js'];
    report.assets = resources.map(resource => {
        if (!resource.endsWith('/manifest.js')) {
            assert.ok(manifest.readingResources.includes(resource), `diagnostic resource inventory: ${resource}`);
        } else {
            const input = manifest.inputs.find(input => input.path === resource);
            assert.equal(input?.sha256, sha256(fs.readFileSync(path.join(root, resource), 'utf8')
                .replace(/\r\n/g, '\n')), 'manifest input hash (normalized line endings)');
        }
        return { path: resource, sha256: sha256(fs.readFileSync(path.join(root, resource))) };
    });
    const context = await env.browser.newContext();
    context.on('page', page => {
        page.on('dialog', dialog => dialog.accept());
        page.on('pageerror', error => report.pageErrors.push(error.message));
        page.on('requestfailed', request => {
            const resource = resourcePath(request.url());
            if (resource) resourceFailure({ path: resource, error: request.failure()?.errorText });
        });
        page.on('response', response => {
            const resource = resourcePath(response.url());
            if (!resource) return;
            if (response.status() >= 400) resourceFailure({ path: resource, status: response.status() });
            else loaded.add(resource);
        });
    });
    const host = await openHost(context, env);
    for (const id of ids) report.cases.push(await qualifyExam(host, id));
    const beforeReader = await records(host);
    report.reader = await reader(host);
    await host.screenshot({ path: path.join(output, `${mode}-castle-reader.png`), fullPage: true });
    await host.locator('#vocab-reader-back-btn').click();
    assert.deepEqual(await reader(host), report.reader, 'reader reopen preserves mapping');
    await host.reload();
    await readyAfterReload(host);
    assert.deepEqual(await reader(host), report.reader, 'reader reload preserves mapping');
    await host.locator('#vocab-reader-back-btn').click();
    assert.deepEqual(await records(host), beforeReader, 'reader navigation leaves practice records intact');
    report.readerReopenAndReload = true;
    report.readerVisibleTranslations = report.reader.filter(row => row.visible).length;
    report.deferred = ['Shared intensive-reader translation visibility/toggle, inherited from #351'];
    report.loadedResources = [...loaded].sort();
    for (const resource of resources) assert.ok(loaded.has(resource), `browser loaded ${resource}`);
    assert.deepEqual(report.resourceFailures, [], 'runtime resources load successfully');
    assert.deepEqual(report.pageErrors, [], 'no uncaught browser errors');
    report.status = 'pass';
    await context.close();
} catch (error) {
    report.status = 'fail'; report.error = error.stack; process.exitCode = 1;
} finally {
    saveReport('issue-353/' + mode + '-browser.json', report);
    await env.close();
}
console.log(JSON.stringify({ status: report.status, mode, cases: report.cases,
    readerVisibleTranslations: report.readerVisibleTranslations, error: report.error }, null, 2));
