import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import test from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { chromium } from 'playwright';
import { fixtures, record } from '../fixtures/historyCountFixtures.mjs';
import { productionReadingResults } from '../fixtures/productionReadingResults.mjs';
import { suiteExportFixture, assertSuiteExport, suiteReviewFixtures, assertSuiteReviewExport } from '../fixtures/suiteExportFixtures.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const mime = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml' };

test('shipped history counts and Markdown outcomes survive IndexedDB projections, export, reopen and reload', { timeout: 120000 }, async () => {
    const server = http.createServer((request, response) => {
        const filename = path.resolve(root, `.${decodeURIComponent(new URL(request.url, 'http://localhost').pathname)}`);
        if (!filename.startsWith(root + path.sep)) return response.writeHead(403).end();
        try {
            const body = fs.readFileSync(filename);
            response.writeHead(200, { 'Content-Type': mime[path.extname(filename)] || 'application/octet-stream' }).end(body);
        }
        catch { response.writeHead(404).end(); }
    });
    await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
    let browser;
    let phase = 'startup';
    const browserErrors = [];
    try {
        browser = await chromium.launch({ headless: true, ...(process.env.HISTORY_BROWSER_CHANNEL ? { channel: process.env.HISTORY_BROWSER_CHANNEL } : {}) });
        const page = await browser.newPage();
        page.on('console', message => {
            if (message.type() === 'error') browserErrors.push(message.text());
        });
        page.on('pageerror', error => browserErrors.push(error.stack || error.message));
        const ready = async (loadHistory = true) => {
            await page.waitForFunction(() => window.app?.isInitialized === true);
            await page.evaluate(async loadHistory => {
                await AppData.ready;
                await LicenseModal.accept();
                if (loadHistory) {
                    await AppLazyLoader.ensureGroup('browse-runtime');
                    await AppLazyLoader.ensureGroup('practice-suite');
                }
            }, loadHistory);
        };
        const url = process.env.HISTORY_ACCESS_MODE === 'file'
            ? pathToFileURL(path.join(root, 'index.html')).href : `http://127.0.0.1:${server.address().port}/index.html`;
        await page.goto(url);
        await ready(false);
        const source = fixtures();
        source.suiteExport309 = suiteExportFixture();
        for (const input of suiteReviewFixtures()) source[input.id] = input;
        source.detailOnly = record('detail-only', {}, undefined, undefined, { answerDetails: {
            q1: { answer: ['D', 'E'], correctAnswer: 'D', isCorrect: true, weight: 1 },
            q2: { userAnswer: 'A', correctAnswer: '', isCorrect: null }
        } });
        for (const name of ['split', 'partial', 'unknown']) {
            const fallback = structuredClone(source[name]);
            fallback.id = fallback.examId = `fallback-${name}`;
            fallback.scoreInfo ||= {};
            fallback.scoreInfo.details = fallback.answerComparison;
            delete fallback.answerComparison;
            source[fallback.id] = fallback;
        }
        source.noGrade = { id: 'no-grade', examId: 'no-grade', type: 'reading', totalQuestions: 10 };
        source.emptyUngraded = record('empty-ungraded', {});
        source.emptyZero = record('empty-zero', {}, 0, 0);
        source.emptyDenominator = record('empty-denominator', {}, undefined, 0);
        source.normalized = structuredClone(source.partial);
        source.normalized.id = source.normalized.examId = 'normalized';
        delete source.normalized.scoreInfo.details;
        const submitted = productionReadingResults('p2-medium-245', { q9: ['C'], q10: ['C'] });
        const legacy = structuredClone(submitted);
        for (const row of Object.values(legacy.answerComparison)) delete row.answeredCount;
        for (const row of Object.values(legacy.scoreInfo.details)) delete row.answeredCount;
        const before = await page.evaluate(async ({ inputs, submitted, legacy }) => {
            inputs.normalized.answerComparison = PracticeCore.contracts.normalizeAnswerComparison(inputs.normalized.answerComparison);
            for (const [id, result] of [['production-split', submitted], ['legacy-split', legacy]]) {
                const input = PracticeCore.ingestor.fromCompletion({ ...result, id, examId: 'p2-medium-245' });
                input.id = id;
                // Exercise comparison metadata without a redundant details copy.
                delete input.scoreInfo.details;
                delete input.realData.scoreInfo.details;
                inputs[id] = input;
            }
            for (const record of Object.values(inputs)) await AppData.practice.completeAttempt({ record, operationId: `history-count-${record.id}` });
            const records = {};
            for (const input of Object.values(inputs)) records[input.id] = await AppData.practice.get(input.id, { projection: 'full' });
            return records;
        }, { inputs: source, submitted, legacy });
        phase = 'cold overview export';
        assert.equal(await page.evaluate(() => typeof window.AnswerComparisonUtils), 'undefined');
        const [coldDownload] = await Promise.all([
            page.waitForEvent('download'),
            page.evaluate(() => AppActions.exportPracticeMarkdown())
        ]);
        assert.equal(await coldDownload.failure(), null);
        const coldMarkdown = fs.readFileSync(await coldDownload.path(), 'utf8');
        assertSuiteExport(coldMarkdown);
        for (const input of suiteReviewFixtures()) assertSuiteReviewExport(input.id, coldMarkdown);
        assert.ok(!coldMarkdown.includes('答题详情生成失败'), 'cold export must load the validated resolver');
        assert.match(coldMarkdown, /\| 7 \| C \| C, E \| ✓ \|/);
        assert.match(coldMarkdown, /\| 1 \| A \| N\/A \| Unknown \|/);
        assert.ok(coldMarkdown.includes('Partial 1/4'));
        assert.equal(await page.evaluate(() => Boolean(document.querySelector('script[src*="browse.bundle.js"]'))), false,
            'export must not require visiting or loading Browse');
        await ready();
        const expected = { 'all-wrong': 3, partial: 3, split: 3, suite: 6, summary: 3, ordinary: 2, unknown: '未知', duplicate: 1,
            'no-grade': '未知', normalized: 3, 'empty-ungraded': '未知', 'empty-zero': 0, 'empty-denominator': 0,
            'incomplete-suite': '未知', 'nested-incomplete-suite': '未知', 'production-split': 12, 'legacy-split': 12,
            'fallback-split': 3, 'fallback-partial': 3, 'fallback-unknown': '未知', 'detail-only': '未知', 'suite-export-309': 1,
            'suite-missing-duration-309': 1, 'suite-zero-duration-309': 1, 'suite-all-zero-duration-309': 1, 'suite-raw-real-data-309': 1 };
        const splitOutcomes = { 1: '✗', 2: '✗', 3: '✗', 7: '✓', 8: '✓', 9: '✓', 10: '✓' };
        const expectedOutcomes = {
            split: splitOutcomes, 'fallback-split': splitOutcomes,
            partial: { 11: 'Partial 1/4' }, normalized: { 11: 'Partial 1/4' }, 'fallback-partial': { 11: 'Partial 1/4' },
            unknown: { 1: 'Unknown' }, 'fallback-unknown': { 1: 'Unknown' },
            'all-wrong': { 11: '✗' }, duplicate: { 7: '✓', 8: '✗' }, ordinary: { 1: '✓', 2: '✗', 3: 'No Answer' },
            'production-split': { 9: '✓', 10: '✗' }, 'legacy-split': { 9: '✓', 10: '✗' },
            'detail-only': { 1: '✓', 2: 'Unknown' }
        };
        const checkMarkdown = (id, markdown) => {
            assert.ok(markdown.length > 0);
            if (id === 'suite-export-309') assertSuiteExport(markdown);
            if (suiteReviewFixtures().some(input => input.id === id)) assertSuiteReviewExport(id, markdown);
            for (const [question, result] of Object.entries(expectedOutcomes[id] || {})) {
                const line = markdown.split('\n').find(line => line.startsWith(`| ${question} |`));
                assert.ok(line?.endsWith(`| ${result} |`), `${id}/q${question}: expected ${result}, got ${line}`);
            }
            if (id === 'split' || id === 'fallback-split') assert.match(markdown, /4\/7/);
        };
        const expectedScores = { 'empty-ungraded': '未知', 'empty-zero': '0/0', 'empty-denominator': '0/0',
            'incomplete-suite': '未知/11', 'nested-incomplete-suite': '未知/3', 'production-split': '1/13', 'legacy-split': '1/13' };
        const expectedDetails = {
            'incomplete-suite': { total: 11, correct: null, incorrect: 0, unanswered: 0, unknown: 10, detailStatus: 'partial' },
            'nested-incomplete-suite': { total: 3, correct: null, missed: null, incorrect: 1, unanswered: 0, unknown: 2, detailStatus: 'partial' },
            'production-split': { total: 13, correct: 1, incorrect: 0, unanswered: 12, unknown: 0, detailStatus: 'complete' },
            'legacy-split': { total: 13, correct: 1, incorrect: 0, unanswered: 11, unknown: 1, detailStatus: 'partial' }
        };
        const checkDetailCounts = (id, counts) => {
            for (const [field, expected] of Object.entries(expectedDetails[id] || {})) {
                assert.equal(counts[field], expected, `${id}/${field}`);
            }
        };
        let downloadCount = 1;
        for (const [id, missed] of Object.entries(expected)) {
            for (const projection of ['detail', 'full']) {
                phase = `${id}/${projection}`;
                const result = await page.evaluate(async ({ id, projection }) => {
                    const record = await AppData.practice.get(id, { projection });
                    const snapshot = JSON.stringify(record);
                    practiceRecordModal.show(record);
                    const markdown = new MarkdownExporter().generateRecordMarkdown(record);
                    return {
                        count: document.querySelector('.error-count')?.textContent,
                        replayUnchanged: JSON.stringify(practiceRecordModal.currentRecord) === snapshot,
                        unchanged: JSON.stringify(record) === snapshot,
                        counts: AnswerComparisonUtils.resolveRecordCounts(record),
                        annotationsPresent: Boolean(record.highlights),
                        markdown
                    };
                }, { id, projection });
                assert.equal(result.count, String(missed), `${id}/${projection}`);
                if (id in expectedScores) assert.equal(await page.locator('.score-highlight').textContent(), expectedScores[id]);
                if (id in expectedDetails) assert.equal(await page.locator('.unknown-count').textContent(), String(expectedDetails[id].unknown));
                checkDetailCounts(id, result.counts);
                assert.equal(result.replayUnchanged, true);
                assert.equal(result.unchanged, true);
                checkMarkdown(id, result.markdown);
                if (id === 'partial' || id === 'normalized') {
                    assert.equal(result.counts.unanswered, 3);
                    assert.equal(result.annotationsPresent, projection === 'full');
                    assert.equal(await page.locator('.answer-row.partial').textContent().then(text => text.includes('1/4')), true);
                }
            }
            phase = `${id}/export`;
            // Blink silently drops downloads beyond ten per one-second burst.
            // Allow its window to reset without skipping any real exports.
            // https://source.chromium.org/chromium/chromium/src/+/main:third_party/blink/renderer/core/frame/local_frame.cc
            if (downloadCount > 0 && downloadCount % 10 === 0) await delay(1100);
            const [download] = await Promise.all([
                page.waitForEvent('download'),
                page.evaluate(id => practiceRecordModal.exportSingle(id), id)
            ]);
            assert.equal(await download.failure(), null, `${id}: Markdown download failed`);
            checkMarkdown(id, fs.readFileSync(await download.path(), 'utf8'));
            downloadCount++;
            await page.evaluate(id => practiceRecordModal.showById(id), id);
            assert.equal(await page.locator('.error-count').textContent(), String(missed));
            if (id in expectedScores) assert.equal(await page.locator('.score-highlight').textContent(), expectedScores[id]);
            if (id in expectedDetails) assert.equal(await page.locator('.unknown-count').textContent(), String(expectedDetails[id].unknown));
        }
        if (process.env.HISTORY_SCREENSHOT) {
            await page.evaluate(() => practiceRecordModal.showById('partial'));
            await page.screenshot({ path: process.env.HISTORY_SCREENSHOT });
        }
        await page.reload();
        await ready();
        for (const [id, missed] of Object.entries(expected)) {
            phase = `${id}/reload`;
            await page.evaluate(id => practiceRecordModal.showById(id), id);
            assert.equal(await page.locator('.error-count').textContent(), String(missed), `reload/${id}`);
            if (id in expectedScores) assert.equal(await page.locator('.score-highlight').textContent(), expectedScores[id]);
            if (id in expectedDetails) assert.equal(await page.locator('.unknown-count').textContent(), String(expectedDetails[id].unknown));
            const after = await page.evaluate(id => AppData.practice.get(id, { projection: 'full' }), id);
            checkMarkdown(id, await page.evaluate(record => new MarkdownExporter().generateRecordMarkdown(record), after));
            checkDetailCounts(id, await page.evaluate(record => AnswerComparisonUtils.resolveRecordCounts(record), after));
            assert.deepEqual(after, before[id], `stored grade, snapshot and annotations changed for ${id}`);
        }
        console.log(JSON.stringify({ browser: browser.version(), channel: process.env.HISTORY_BROWSER_CHANNEL || 'chromium',
            mode: process.env.HISTORY_ACCESS_MODE || 'http', records: Object.keys(expected).length,
            coldOverviewExport: true, projections: ['detail', 'full'] }));
    } catch (error) {
        console.error(JSON.stringify({ phase, browserErrors: browserErrors.slice(-20) }));
        console.error(error);
        throw error;
    } finally {
        await browser?.close();
        server.closeAllConnections();
        await new Promise(resolve => server.close(resolve));
    }
});
