#!/usr/bin/env node
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { chromium, webkit } from 'playwright';

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, '..', '..', '..');
const require = createRequire(import.meta.url);

require(path.join(repoRoot, 'js', 'core', 'practiceCore.js'));
require(path.join(repoRoot, 'js', 'utils', 'answerMatchCore.js'));
const AnswerComparisonUtils = require(path.join(repoRoot, 'js', 'utils', 'answerComparisonUtils.js'));

function read(relativePath) {
    return fs.readFileSync(path.join(repoRoot, relativePath), 'utf8');
}

function resolveBrowserExecutable() {
    const candidates = [
        'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
        'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
        path.join(repoRoot, 'developer', 'tests', 'e2e', '.pw-browsers', 'browsers', 'chromium_headless_shell-1194', 'chrome-win', 'headless_shell.exe')
    ];
    return candidates.find((candidate) => fs.existsSync(candidate));
}

function testAnswerDetailUnknownState() {
    const unknownEntries = AnswerComparisonUtils.getNormalizedEntries({
        answers: { q1: 'A' },
        correctAnswerMap: {}
    });
    assert.equal(unknownEntries.length, 1);
    assert.equal(unknownEntries[0].isCorrect, null, 'missing correct answers must remain unknown');
    assert.deepEqual(AnswerComparisonUtils.summariseEntries(unknownEntries), {
        total: 1,
        correct: 0,
        incorrect: 0,
        unanswered: 0,
        unknown: 1
    });

    const filteredEntries = AnswerComparisonUtils.getNormalizedEntries({
        answers: {
            q1: 'A',
            practiceSettings: 'timed',
            lastFocusElement: 'q1',
            nextExamId: 'reading-p2'
        },
        correctAnswerMap: { q1: 'A' }
    });
    assert.deepEqual(filteredEntries.map((entry) => entry.canonicalKey), ['q1']);
}

async function testBrowserInteractions() {
    const browserType = process.env.READING_TEST_BROWSER === 'webkit' ? webkit : chromium;
    const executablePath = browserType === chromium ? resolveBrowserExecutable() : undefined;
    const browser = await browserType.launch(executablePath ? { headless: true, executablePath } : { headless: true });
    const page = await browser.newPage();
    try {
        if (process.env.READING_TEST_BUNDLE === '1') {
            await page.route('http://reading.test/**', (route) => route.fulfill({
                contentType: 'text/html', body: '<!doctype html><html><body></body></html>'
            }));
            await page.goto('http://reading.test/');
        }
        await page.setContent(`<!doctype html>
            <html><head></head><body>
                <header><div class="header-right"></div></header>
                <div id="highlight-root">alpha <span class="hl" data-note-id="note-1">repeat</span><span class="hl" data-note-id="note-2" data-hl-level="secondary">repeat</span> omega</div>
                <div id="inline-highlight-root"><span class="hl" data-hl-level="secondary"><em>AB</em>C<strong>DE</strong></span></div>
                <div class="shell"><div id="left"></div><div id="divider"></div><div id="right"><div id="question-groups">
                    <input type="checkbox" name="q8-9" value="A">
                    <input type="checkbox" name="q8-9" value="B">
                    <input type="checkbox" name="q8-9" value="C">
                    <input type="checkbox" name="q12_40" value="A">
                    <input type="checkbox" name="q12_40" value="B">
                    <input type="checkbox" name="q12_40" value="C">
                    <input type="radio" name="q1" value="A" checked>
                </div></div></div>
                <div id="results"></div>
                <div id="question-nav"></div>
                <button id="submit-btn" type="button">Submit</button>
                <button id="reset-btn" type="button">Reset</button>
                <button id="exit-btn" type="button">Exit</button>
                <div id="selbar" style="display: none">
                    <button id="btnHL" type="button">Highlight</button>
                    <button id="btnNote" type="button">Note</button>
                    <button id="btnUH" type="button">Remove</button>
                </div>
            </body></html>`);

        await page.addScriptTag({ content: read('js/runtime/readingHighlightShared.js') });
        const highlightSnapshot = await page.evaluate(() => {
            const root = document.getElementById('highlight-root');
            const shared = window.__READING_HIGHLIGHT_SHARED__;
            const first = shared.snapshotHighlights({ left: root });
            const restored = shared.restoreHighlights({ left: root }, first);
            const second = shared.snapshotHighlights({ left: root });
            const inlineRoot = document.getElementById('inline-highlight-root');
            const inlineFirst = shared.snapshotHighlights({ left: inlineRoot });
            const inlineRestored = shared.restoreHighlights({ left: inlineRoot }, inlineFirst);
            const inlineSecond = shared.snapshotHighlights({ left: inlineRoot });
            return {
                first,
                restored,
                second,
                inline: {
                    first: inlineFirst,
                    restored: inlineRestored,
                    second: inlineSecond,
                    html: inlineRoot.innerHTML
                }
            };
        });
        assert.equal(highlightSnapshot.first.length, 2, 'duplicate highlight text must snapshot both DOM ranges');
        assert.deepEqual(highlightSnapshot.first.map((entry) => entry.start), [6, 12]);
        assert.deepEqual(highlightSnapshot.first.map((entry) => entry.end), [12, 18]);
        assert.deepEqual(highlightSnapshot.first.map((entry) => entry.noteId), ['note-1', 'note-2']);
        assert.deepEqual(highlightSnapshot.first.map((entry) => entry.level), ['primary', 'secondary']);
        assert.equal(highlightSnapshot.restored, 2, 'adjacent primary and secondary highlights must both restore');
        assert.deepEqual(highlightSnapshot.second.map((entry) => entry.start), [6, 12]);
        assert.deepEqual(highlightSnapshot.second.map((entry) => entry.end), [12, 18]);
        assert.deepEqual(highlightSnapshot.second.map((entry) => entry.noteId), ['note-1', 'note-2']);
        assert.deepEqual(highlightSnapshot.second.map((entry) => entry.level), ['primary', 'secondary']);
        assert.equal(highlightSnapshot.inline.restored, 1, 'a highlight spanning inline markup must restore');
        assert.deepEqual(highlightSnapshot.inline.first.map((entry) => [entry.start, entry.end, entry.level]), [[0, 5, 'secondary']]);
        assert.deepEqual(highlightSnapshot.inline.second.map((entry) => [entry.start, entry.end, entry.level]), [[0, 5, 'secondary']]);
        assert.equal(
            highlightSnapshot.inline.html,
            '<span class="hl" data-hl-level="secondary"><em>AB</em>C<strong>DE</strong></span>'
        );

        await page.evaluate(() => {
            window.__IELTS_READING_PAGE_TEST_HOOKS__ = true;
        });
        await page.addScriptTag({ content: read('js/utils/answerSanitizer.js') });
        await page.addScriptTag({ content: read('js/utils/answerMatchCore.js') });
        await page.addScriptTag({ content: read(process.env.READING_TEST_BUNDLE === '1'
            ? 'js/bundles/reading-page.bundle.js' : 'js/runtime/unifiedReadingPage.js') });

        const highlightSelectionChecks = await page.evaluate(() => {
            const hooks = window.__IELTS_UNIFIED_READING_PAGE_TEST__;
            const left = document.getElementById('left');
            hooks.setTestState({
                readOnly: false,
                timerLocked: false,
                submitted: false,
                reviewMode: false,
                memorizeMode: false
            });
            hooks.captureDom();

            const runSelection = (html, configureRange) => {
                left.innerHTML = html;
                const highlights = Array.from(left.querySelectorAll('.hl'));
                const range = document.createRange();
                configureRange(range, highlights);
                const selection = window.getSelection();
                selection.removeAllRanges();
                selection.addRange(range);
                hooks.updateSelectionToolbar();
                hooks.applySelectionHighlight('highlight');
                const selectionState = hooks.getSelectionHighlightTestState();
                const selectionRangeCount = selection.rangeCount;
                const toolbarDisplay = document.getElementById('selbar').style.display;
                selection.removeAllRanges();
                const nestedCount = left.querySelectorAll('.hl .hl').length;
                const records = window.__READING_HIGHLIGHT_SHARED__.snapshotHighlights({ left });
                const highlightedHtml = left.innerHTML;
                const highlightedText = Array.from(left.querySelectorAll('.hl')).map((node) => ({
                    text: node.textContent,
                    level: node.dataset.hlLevel || 'primary',
                    noteId: node.dataset.noteId || ''
                }));
                window.__READING_HIGHLIGHT_SHARED__.unwrapHighlights(left);
                window.__READING_HIGHLIGHT_SHARED__.restoreHighlights({ left }, records);
                const restored = window.__READING_HIGHLIGHT_SHARED__.snapshotHighlights({ left });
                return {
                    html: highlightedHtml,
                    highlightedText,
                    nestedCount,
                    records,
                    restored,
                    text: left.textContent,
                    highlightCount: left.querySelectorAll('.hl').length,
                    levels: Array.from(left.querySelectorAll('.hl')).map((node) => node.dataset.hlLevel || 'primary'),
                    selectionState,
                    selectionRangeCount,
                    toolbarDisplay
                };
            };

            const single = 'plain <span class="hl">ABCDE</span> tail';
            const partial = runSelection(single, (range, [highlight]) => {
                range.setStart(highlight.firstChild, 1);
                range.setEnd(highlight.firstChild, 4);
            });
            const mixedPartial = runSelection(single, (range, [highlight]) => {
                range.setStart(left.firstChild, 2);
                range.setEnd(highlight.firstChild, 3);
            });
            const mixedFull = runSelection(single, (range, [highlight]) => {
                range.setStart(left.firstChild, 2);
                range.setEnd(highlight.firstChild, highlight.firstChild.data.length);
            });
            const multiple = runSelection(
                '<span class="hl">ABC</span> gap <span class="hl">DEF</span>',
                (range, highlights) => {
                    range.setStart(highlights[0].firstChild, 0);
                    range.setEnd(highlights[1].firstChild, highlights[1].firstChild.data.length);
                }
            );
            const secondary = runSelection(
                '<span class="hl" data-hl-level="secondary">ABCDE</span>',
                (range, [highlight]) => range.selectNodeContents(highlight)
            );
            const adjacentBoundary = runSelection(
                '<span class="hl">A</span><span class="hl">B</span>',
                (range, highlights) => {
                    range.setStart(highlights[0].firstChild, 0);
                    range.setEnd(highlights[1].firstChild, 0);
                }
            );
            const exactTextRange = runSelection(single, (range, [highlight]) => {
                range.setStart(highlight.firstChild, 0);
                range.setEnd(highlight.firstChild, highlight.firstChild.data.length);
            });
            const exactNodeContents = runSelection(
                'plain <span class="hl"><em>AB</em>C<strong>DE</strong></span> tail',
                (range, [highlight]) => range.selectNodeContents(highlight)
            );

            const outwardRight = runSelection(single, (range, [highlight]) => {
                range.setStart(highlight.firstChild, 2);
                range.setEnd(left.lastChild, 3);
            });
            const inlinePartial = runSelection(
                '<span class="hl"><em>AB</em>C<strong>DE</strong></span>',
                (range, [highlight]) => {
                    range.setStart(highlight.querySelector('em').firstChild, 1);
                    range.setEnd(highlight.querySelector('strong').firstChild, 1);
                }
            );
            const notePartial = runSelection(
                '<span class="hl" data-hl-type="note" data-note-id="note-overlap"><em>ABCDE</em></span>',
                (range, [highlight]) => {
                    range.setStart(highlight.firstChild.firstChild, 1);
                    range.setEnd(highlight.firstChild.firstChild, 4);
                }
            );
            const mixedLevels = runSelection(
                '<span class="hl">AB</span>gap<span class="hl" data-hl-level="secondary">CD</span>',
                (range) => range.selectNodeContents(left)
            );
            const freshInline = runSelection('<p>A<em>BC</em></p><p>DE</p>', (range) => {
                range.setStart(left.firstChild.firstChild, 0);
                range.setEnd(left.lastChild.firstChild, 1);
            });
            const repeated = runSelection('plain ABCDE tail', (range) => {
                range.setStart(left.firstChild, 6);
                range.setEnd(left.firstChild, 11);
                const selection = window.getSelection();
                selection.removeAllRanges();
                selection.addRange(range);
                hooks.updateSelectionToolbar();
                hooks.applySelectionHighlight('highlight');
                const highlight = left.querySelector('.hl');
                range.setStart(highlight.firstChild, 1);
                range.setEnd(highlight.firstChild, 4);
            });

            return {
                outwardRight,
                inlinePartial,
                notePartial,
                mixedLevels,
                freshInline,
                repeated,
                single,
                partial,
                mixedPartial,
                mixedFull,
                multiple,
                secondary,
                adjacentBoundary,
                exactTextRange,
                exactNodeContents
            };
        });
        for (const result of Object.values(highlightSelectionChecks).filter((value) => value?.records)) {
            assert.equal(result.nestedCount, 0, 'applying overlapping highlights must not nest wrappers');
            assert.deepEqual(result.restored, result.records, 'highlight offsets, levels and notes must survive restoration');
            assert.equal(result.selectionRangeCount, 0);
            assert.equal(result.toolbarDisplay, 'none');
            assert.deepEqual(result.selectionState, { hasLastRange: false, hasCurrentHighlightNode: false });
        }
        assert.deepEqual(highlightSelectionChecks.partial.highlightedText, [
            { text: 'A', level: 'primary', noteId: '' },
            { text: 'BCD', level: 'secondary', noteId: '' },
            { text: 'E', level: 'primary', noteId: '' }
        ]);
        assert.deepEqual(highlightSelectionChecks.mixedPartial.highlightedText, [
            { text: 'ain ', level: 'primary', noteId: '' },
            { text: 'ABC', level: 'secondary', noteId: '' },
            { text: 'DE', level: 'primary', noteId: '' }
        ]);
        assert.deepEqual(highlightSelectionChecks.mixedFull.levels, ['primary', 'secondary']);
        assert.deepEqual(highlightSelectionChecks.multiple.levels, ['secondary', 'primary', 'secondary']);
        assert.equal(highlightSelectionChecks.multiple.text, 'ABC gap DEF');
        assert.deepEqual(highlightSelectionChecks.outwardRight.highlightedText, [
            { text: 'AB', level: 'primary', noteId: '' },
            { text: 'CDE', level: 'secondary', noteId: '' },
            { text: ' ta', level: 'primary', noteId: '' }
        ]);
        assert.deepEqual(highlightSelectionChecks.inlinePartial.highlightedText.map(({ text, level }) => [text, level]),
            [['A', 'primary'], ['BCD', 'secondary'], ['E', 'primary']]);
        assert.match(highlightSelectionChecks.inlinePartial.html, /<em>B<\/em>C<strong>D<\/strong>/,
            'splitting an existing highlight must preserve inline formatting');
        assert.deepEqual(highlightSelectionChecks.notePartial.highlightedText.map(({ noteId }) => noteId),
            ['note-overlap', 'note-overlap', 'note-overlap']);
        assert.deepEqual(highlightSelectionChecks.notePartial.levels, ['primary', 'secondary', 'primary']);
        assert.deepEqual(highlightSelectionChecks.mixedLevels.levels, ['secondary', 'primary', 'secondary']);
        assert.equal(highlightSelectionChecks.freshInline.text, 'ABCDE');
        assert.deepEqual(highlightSelectionChecks.freshInline.highlightedText.map(({ text }) => text), ['A', 'BC', 'D']);
        assert.deepEqual(highlightSelectionChecks.repeated.highlightedText, highlightSelectionChecks.partial.highlightedText,
            'a second action on the live DOM must promote only the newly selected word');
        assert.equal(highlightSelectionChecks.secondary.highlightCount, 1);
        assert.deepEqual(highlightSelectionChecks.secondary.levels, ['secondary'], 'an already-secondary highlight must remain unchanged');
        assert.equal(highlightSelectionChecks.secondary.selectionRangeCount, 0);
        assert.deepEqual(highlightSelectionChecks.secondary.selectionState, {
            hasLastRange: false,
            hasCurrentHighlightNode: false
        });
        assert.equal(highlightSelectionChecks.adjacentBoundary.highlightCount, 2);
        assert.deepEqual(
            highlightSelectionChecks.adjacentBoundary.levels,
            ['secondary', 'primary'],
            'boundary-only contact with an adjacent highlight must not block an exact promotion'
        );
        assert.equal(highlightSelectionChecks.exactTextRange.highlightCount, 1);
        assert.deepEqual(highlightSelectionChecks.exactTextRange.levels, ['secondary'], 'an exact text-boundary selection must become secondary');
        assert.equal(highlightSelectionChecks.exactTextRange.text, 'plain ABCDE tail');
        assert.equal(highlightSelectionChecks.exactNodeContents.highlightCount, 1);
        assert.deepEqual(highlightSelectionChecks.exactNodeContents.levels, ['secondary'], 'a full selection across nested inline markup must become secondary');
        assert.equal(highlightSelectionChecks.exactNodeContents.text, 'plain ABCDE tail');

        const replayChecks = await page.evaluate(() => {
            const hooks = window.__IELTS_UNIFIED_READING_PAGE_TEST__;
            hooks.setTestState({
                dataset: {
                    questionOrder: ['q8', 'q9', 'q12'],
                    answerKey: { q8: 'A', q9: 'C', q12: ['A', 'C'] },
                    questionGroups: [
                        { groupId: 'split', kind: 'multi_choice', questionIds: ['q8', 'q9'] },
                        { groupId: 'single', kind: 'multi_choice', questionIds: ['q12'] }
                    ]
                }
            });
            hooks.applyReplayAnswersToDom({
                q8: ['A', 'C'],
                q9: ['A', 'C'],
                q12: ['A', 'C']
            });
            return {
                split: Array.from(document.querySelectorAll('input[name="q8-9"]')).map((input) => input.checked),
                single: Array.from(document.querySelectorAll('input[name="q12_40"]')).map((input) => input.checked)
            };
        });
        assert.deepEqual(replayChecks.split, [true, false, true]);
        assert.deepEqual(replayChecks.single, [true, false, true]);

        await page.evaluate(() => {
            window.__READING_EXAM_DATA__ = {
                register(_examId, dataset) { window.__PASSAGE_DROPZONE_FIXTURE__ = dataset; }
            };
        });
        await page.addScriptTag({ content: read('assets/generated/reading-exams/p1-high-01.js') });
        const passageAnswerChecks = await page.evaluate(() => {
            const hooks = window.__IELTS_UNIFIED_READING_PAGE_TEST__;
            const dataset = window.__PASSAGE_DROPZONE_FIXTURE__;
            document.getElementById('left').innerHTML = dataset.passage.blocks.map((block) => block.html).join('');
            document.getElementById('question-groups').innerHTML = dataset.questionGroups.map((group) => group.bodyHtml).join('');
            hooks.setTestState({ dataset });
            const foreign = document.createElement('div');
            foreign.innerHTML = '<div class="paragraph-dropzone" data-question="q1" data-answer-value="foreign"></div>';
            document.body.prepend(foreign);
            hooks.applyReplayAnswersToDom({ q1: 'iv', q9: 'B' });
            const answers = hooks.collectAnswers();
            const result = {
                passageAnswer: answers.q1.toLowerCase(),
                questionAnswer: answers.q9,
                renderedPassageAnswer: document.querySelector('#left [data-question="q1"]').dataset.answerValue.toLowerCase(),
                foreignAnswer: foreign.firstElementChild.dataset.answerValue
            };
            foreign.remove();
            document.getElementById('left').innerHTML = '';
            return result;
        });
        assert.deepEqual(passageAnswerChecks, {
            passageAnswer: 'iv',
            questionAnswer: 'B',
            renderedPassageAnswer: 'iv',
            foreignAnswer: 'foreign'
        }, 'production matching-headings answers in the passage pane must collect and replay without using foreign dropzones');

        const cardPoolChecks = await page.evaluate(() => {
            const groups = document.getElementById('question-groups');
            groups.innerHTML = `
                <section class="unified-group" data-question-ids="q6,q7" data-allow-option-reuse="false">
                    <div id="test-cardpool" class="cardpool">
                        <div id="cardpool-A" class="card" data-value="A" draggable="true">A Alpha</div>
                        <div id="cardpool-B" class="card" data-value="B" draggable="true">B Beta</div>
                    </div>
                    <div class="match-dropzone" data-question="q6"></div>
                    <div class="match-dropzone" data-question="q7"></div>
                </section>
                <section class="unified-group" data-question-ids="q20,q21" data-allow-option-reuse="false">
                    <div id="test-option-pool" class="option-pool">
                        <div id="optionpool-C" class="card" data-value="C" draggable="true">C Gamma</div>
                        <div id="optionpool-D" class="card" data-value="D" draggable="true">D Delta</div>
                    </div>
                    <div class="match-dropzone" data-question="q20"></div>
                    <div class="match-dropzone" data-question="q21"></div>
                </section>
                <section class="unified-group" data-question-ids="q30" data-allow-option-reuse="true">
                    <div id="test-reusable-option-pool" class="option-pool">
                        <div id="optionpool-E" class="card" data-value="E" draggable="true">E Reusable</div>
                    </div>
                    <div class="match-dropzone" data-question="q30"></div>
                </section>`;

            const hooks = window.__IELTS_UNIFIED_READING_PAGE_TEST__;
            hooks.setTestState({ readOnly: false, timerLocked: false });
            const snapshot = (id) => {
                const item = document.getElementById(id);
                return {
                    consumed: item.dataset.consumed || '',
                    consumedClass: item.classList.contains('option-consumed'),
                    draggable: item.getAttribute('draggable')
                };
            };

            hooks.applyReplayAnswersToDom({ q6: 'A', q20: 'C', q30: 'E' });
            const first = {
                cardA: snapshot('cardpool-A'),
                cardB: snapshot('cardpool-B'),
                optionC: snapshot('optionpool-C'),
                optionD: snapshot('optionpool-D'),
                reusableE: snapshot('optionpool-E')
            };

            hooks.applyReplayAnswersToDom({ q6: 'B', q20: 'D', q30: 'E' });
            const second = {
                cardA: snapshot('cardpool-A'),
                cardB: snapshot('cardpool-B'),
                optionC: snapshot('optionpool-C'),
                optionD: snapshot('optionpool-D'),
                reusableE: snapshot('optionpool-E')
            };
            return { first, second };
        });
        assert.deepEqual(cardPoolChecks, {
            first: {
                cardA: { consumed: '1', consumedClass: true, draggable: 'false' },
                cardB: { consumed: '', consumedClass: false, draggable: 'true' },
                optionC: { consumed: '1', consumedClass: true, draggable: 'false' },
                optionD: { consumed: '', consumedClass: false, draggable: 'true' },
                reusableE: { consumed: '', consumedClass: false, draggable: 'true' }
            },
            second: {
                cardA: { consumed: '', consumedClass: false, draggable: 'true' },
                cardB: { consumed: '1', consumedClass: true, draggable: 'false' },
                optionC: { consumed: '', consumedClass: false, draggable: 'true' },
                optionD: { consumed: '1', consumedClass: true, draggable: 'false' },
                reusableE: { consumed: '', consumedClass: false, draggable: 'true' }
            }
        });

        const unknownPresentation = await page.evaluate(() => {
            const hooks = window.__IELTS_UNIFIED_READING_PAGE_TEST__;
            document.getElementById('question-groups').innerHTML = '<input type="radio" name="q1" value="A" checked>';
            hooks.captureDom();
            hooks.setTestState({
                dataset: {
                    meta: { category: 'P1' },
                    questionOrder: ['q1'],
                    answerKey: {},
                    questionGroups: []
                }
            });
            const results = {
                answers: { q1: 'A' },
                answerComparison: {
                    q1: { questionId: 'q1', userAnswer: 'A', correctAnswer: '', isCorrect: null }
                },
                scoreInfo: { correct: 0, total: 1, totalQuestions: 1, percentage: 0 }
            };
            hooks.renderResults(results);
            hooks.updateNavStatuses(results);
            return {
                unknownCount: document.querySelectorAll('#results .result-unknown').length,
                incorrectCount: document.querySelectorAll('#results .result-incorrect').length,
                navStatus: Object.fromEntries(hooks.getTestState().navStatus).q1
            };
        });
        assert.deepEqual(unknownPresentation, {
            unknownCount: 1,
            incorrectCount: 0,
            navStatus: 'answered'
        });

        const suiteActivation = await page.evaluate(async () => {
            const hooks = window.__IELTS_UNIFIED_READING_PAGE_TEST__;
            const makeDataset = (category, label) => ({
                meta: { category, title: label },
                passage: { blocks: [{ html: `<p>${label} passage</p>` }] },
                questionOrder: ['q1'],
                questionDisplayMap: { q1: category === 'P2' ? '14' : '1' },
                answerKey: { q1: 'A' },
                questionGroups: [{
                    groupId: `${category}-group`,
                    kind: 'multiple_choice',
                    questionIds: ['q1'],
                    bodyHtml: `<div class="group"><label><input id="slot-input" type="radio" name="q1" value="A"> A</label><div class="pool-items"><div class="drag-item" draggable="true">Choice</div></div></div>`
                }]
            });
            const p1 = makeDataset('P1', 'Part 1');
            const p2 = makeDataset('P2', 'Part 2');
            const p2Results = {
                answers: { q1: 'A' },
                answerComparison: {
                    q1: { questionId: 'q1', userAnswer: 'A', correctAnswer: 'A', isCorrect: true }
                },
                scoreInfo: { correct: 1, total: 1, totalQuestions: 1, percentage: 100 }
            };
            const emptyDraft = (answer) => ({
                answers: { q1: answer },
                highlights: [],
                notes: [],
                noteOutlines: [],
                markedQuestions: [],
                noteText: '',
                scrollY: 0,
                updatedAt: Date.now()
            });
            hooks.captureDom();
            hooks.setTestOverride('renderExplanations', () => {
                const marker = document.createElement('div');
                marker.className = 'reading-explanation-card test-explanation';
                document.getElementById('question-groups')?.appendChild(marker);
                return Promise.resolve();
            });
            hooks.setTestState({
                examId: 'p1',
                dataKey: 'p1',
                dataset: p1,
                suiteSessionId: 'suite-reading',
                simulationMode: true,
                simulationContextReady: true,
                reviewMode: true,
                submitted: true,
                readOnly: true,
                readOnlyReason: 'stationary-review',
                timerLocked: false,
                suite: {
                    inline: true,
                    activeExamId: 'p1',
                    currentIndex: 0,
                    sequence: [
                        { examId: 'p1', category: 'P1' },
                        { examId: 'p2', category: 'P2' }
                    ],
                    slotsByExamId: new Map([
                        ['p1', { examId: 'p1', dataKey: 'p1', dataset: p1, draft: emptyDraft('A'), navStatus: new Map(), lastResults: null }],
                        ['p2', { examId: 'p2', dataKey: 'p2', dataset: p2, draft: emptyDraft('A'), navStatus: new Map(), lastResults: p2Results }]
                    ])
                }
            });
            await hooks.activateSuiteSlot('p2', { skipSave: true, skipDraftSync: true, silent: true });
            const review = {
                disabled: document.getElementById('slot-input')?.disabled,
                draggable: document.querySelector('#question-groups .drag-item')?.getAttribute('draggable'),
                resultCorrect: document.querySelectorAll('#results .result-correct').length,
                explanationCount: document.querySelectorAll('#question-groups .test-explanation').length
            };

            hooks.setTestState({
                reviewMode: false,
                submitted: false,
                readOnly: false,
                readOnlyReason: '',
                timerLocked: true
            });
            await hooks.activateSuiteSlot('p1', { skipSave: true, skipDraftSync: true, silent: true });
            const timerLock = {
                disabled: document.getElementById('slot-input')?.disabled,
                draggable: document.querySelector('#question-groups .drag-item')?.getAttribute('draggable'),
                resultsHtml: document.getElementById('results')?.innerHTML
            };
            return { review, timerLock };
        });
        assert.deepEqual(suiteActivation.review, {
            disabled: true,
            draggable: 'false',
            resultCorrect: 1,
            explanationCount: 1
        });
        assert.equal(suiteActivation.timerLock.disabled, true);
        assert.equal(suiteActivation.timerLock.draggable, 'false');
        assert.equal(suiteActivation.timerLock.resultsHtml, '');

        const suiteActivationRace = await page.evaluate(async () => {
            const hooks = window.__IELTS_UNIFIED_READING_PAGE_TEST__;
            const makeDataset = (examId, category, label) => ({
                meta: { category, title: label },
                passage: { blocks: [{ html: `<p>shared ${label} passage</p>` }] },
                questionOrder: ['q1'],
                questionDisplayMap: { q1: category === 'P2' ? '14' : '27' },
                answerKey: { q1: 'A' },
                questionGroups: [{
                    groupId: `${examId}-group`,
                    kind: 'multiple_choice',
                    questionIds: ['q1'],
                    bodyHtml: `<div class="group"><label><input id="${examId}-input" type="radio" name="q1" value="A"> A</label><label><input type="radio" name="q1" value="B"> B</label><div class="pool-items"><div class="drag-item" draggable="true">${label} choice</div></div></div>`
                }]
            });
            const makeResults = (answer, isCorrect) => ({
                answers: { q1: answer },
                answerComparison: {
                    q1: { questionId: 'q1', userAnswer: answer, correctAnswer: 'A', isCorrect }
                },
                scoreInfo: {
                    correct: isCorrect ? 1 : 0,
                    total: 1,
                    totalQuestions: 1,
                    percentage: isCorrect ? 100 : 0
                }
            });
            const makeDraft = (answer, noteId, scrollY) => ({
                answers: { q1: answer },
                highlights: [{ scope: 'left', text: 'shared', kind: 'note', noteId, occurrence: 0 }],
                notes: [],
                noteOutlines: [],
                markedQuestions: [],
                noteText: '',
                scrollY,
                updatedAt: Date.now()
            });
            const p2 = makeDataset('race-p2', 'P2', 'Race Part 2');
            const p3 = makeDataset('race-p3', 'P3', 'Race Part 3');
            const releases = {};
            const committedExplanations = [];

            window.__lastReadingScrollY = null;
            window.scrollTo = (_x, y) => {
                window.__lastReadingScrollY = Number(y);
            };
            hooks.setTestOverride('renderExplanations', ({ examId } = {}) => new Promise((resolve) => {
                releases[examId] = () => resolve(() => {
                    const marker = document.createElement('div');
                    marker.className = 'reading-explanation-card race-explanation';
                    marker.dataset.examId = examId;
                    marker.textContent = `${examId} explanation`;
                    document.getElementById('question-groups')?.appendChild(marker);
                    committedExplanations.push(examId);
                });
            }));
            hooks.captureDom();
            hooks.setTestState({
                examId: 'race-p2',
                dataKey: 'race-p2',
                dataset: p2,
                simulationMode: true,
                simulationContextReady: true,
                reviewMode: true,
                submitted: true,
                readOnly: true,
                readOnlyReason: 'stationary-review',
                timerLocked: false,
                suite: {
                    inline: true,
                    activating: false,
                    activationGeneration: 0,
                    activeExamId: 'race-p2',
                    currentIndex: 0,
                    sequence: [
                        { examId: 'race-p2', category: 'P2' },
                        { examId: 'race-p3', category: 'P3' }
                    ],
                    slotsByExamId: new Map([
                        ['race-p2', {
                            examId: 'race-p2',
                            dataKey: 'race-p2',
                            dataset: p2,
                            draft: makeDraft('A', 'race-note-p2', 202),
                            navStatus: new Map(),
                            lastResults: makeResults('A', true)
                        }],
                        ['race-p3', {
                            examId: 'race-p3',
                            dataKey: 'race-p3',
                            dataset: p3,
                            draft: makeDraft('B', 'race-note-p3', 303),
                            navStatus: new Map(),
                            lastResults: makeResults('B', false)
                        }]
                    ])
                }
            });

            const p2Activation = hooks.activateSuiteSlot('race-p2', {
                skipSave: true,
                skipDraftSync: true,
                silent: true
            });
            const p3Activation = hooks.activateSuiteSlot('race-p3', {
                skipSave: true,
                skipDraftSync: true,
                silent: true
            });
            if (typeof releases['race-p2'] !== 'function' || typeof releases['race-p3'] !== 'function') {
                throw new Error('controlled explanation promises were not registered');
            }

            releases['race-p3']();
            const p3Activated = await p3Activation;
            releases['race-p2']();
            const p2Activated = await p2Activation;
            const testState = hooks.getTestState();

            return {
                p2Activated,
                p3Activated,
                activeExamId: testState.activeExamId,
                suiteActivating: testState.suiteActivating,
                activationGeneration: testState.activationGeneration,
                title: document.title,
                checkedValue: document.querySelector('input[name="q1"]:checked')?.value || '',
                disabled: document.querySelector('input[name="q1"]')?.disabled,
                explanationExamIds: Array.from(document.querySelectorAll('.race-explanation')).map((node) => node.dataset.examId),
                committedExplanations,
                highlightNoteId: document.querySelector('#left .hl')?.dataset.noteId || '',
                resultCorrect: document.querySelectorAll('#results .result-correct').length,
                resultIncorrect: document.querySelectorAll('#results .result-incorrect').length,
                lastScrollY: window.__lastReadingScrollY
            };
        });
        assert.deepEqual(suiteActivationRace, {
            p2Activated: false,
            p3Activated: true,
            activeExamId: 'race-p3',
            suiteActivating: false,
            activationGeneration: 2,
            title: 'Race Part 3',
            checkedValue: 'B',
            disabled: true,
            explanationExamIds: ['race-p3'],
            committedExplanations: ['race-p3'],
            highlightNoteId: 'race-note-p3',
            resultCorrect: 0,
            resultIncorrect: 1,
            lastScrollY: 303
        });
    } finally {
        await page.close();
        await browser.close();
    }
}

async function main() {
    testAnswerDetailUnknownState();
    await testBrowserInteractions();
    console.log(JSON.stringify({
        status: 'pass',
        detail: 'reading overlapping highlights and persistence, grouped/card-pool replay, unknown results and inline-suite locks covered'
    }));
}

main().catch((error) => {
    console.error(JSON.stringify({ status: 'fail', detail: error.stack || error.message }));
    process.exitCode = 1;
});
