import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { suiteExportFixture, assertSuiteExport, suiteReviewFixtures, assertSuiteReviewExport } from '../fixtures/suiteExportFixtures.mjs';
import { fixtures, record, grade } from '../fixtures/historyCountFixtures.mjs';

const root = process.env.MARKDOWN_SOURCE_ROOT || path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
function exporter() {
    const context = vm.createContext({ console });
    context.window = context;
    for (const file of ['js/utils/answerMatchCore.js', 'js/core/practiceCore.js',
        'js/utils/answerComparisonUtils.js', 'js/utils/markdownExporter.js']) {
        vm.runInContext(fs.readFileSync(path.join(root, file), 'utf8'), context, { filename: file });
    }
    return new context.MarkdownExporter();
}

test('suite export retains canonical aggregate, per-passage metrics and grouped verdicts without mutation', () => {
    const input = suiteExportFixture();
    const before = structuredClone(input);
    assertSuiteExport(exporter().generateRecordMarkdown(input));
    assert.deepEqual(input, before);
});

test('legacy single attempts, summary records and nested answerDetails retain duration and answers', () => {
    const output = exporter();
    const input = fixtures().ordinary;
    input.duration = 0;
    assert.match(output.generateRecordMarkdown(input), /\*\*用时:\*\* 0秒/);
    assert.match(output.generateRecordMarkdown({ ...fixtures().summary, durationSeconds: '42' }), /42秒/);
    const nested = output.generateRecordMarkdown({ realData: {
        duration: 17, answerDetails: { q1: grade('A', 'A', true) }
    } });
    assert.match(nested, /17秒/);
    assert.match(nested, /\| 1 \| A \| A \| ✓ \|/);
    const placeholders = output.generateRecordMarkdown({ answers: {}, answerComparison: {}, scoreInfo: { details: {} },
        realData: { answers: { q1: 'A' }, answerComparison: { q1: grade('A', 'A', true) } } });
    assert.match(placeholders, /\| 1 \| A \| A \| ✓ \|/);
});

test('missing metrics stay unknown, explicit zero grades stay zero, incomplete children are not a full score', () => {
    const output = exporter();
    assert.match(output.generateRecordMarkdown({ title: 'Ungraded' }), /未知\/未知 \(未知\)/);
    assert.match(output.generateRecordMarkdown({ title: 'Ungraded' }), /未知（未保存）/);
    assert.match(output.generateRecordMarkdown({ correctAnswers: 0, totalQuestions: 0, duration: 0 }), /0\/0/);
    assert.match(output.generateRecordMarkdown(fixtures().incompleteSuite), /未知\/11 \(未知\)/);
});

test('nested suites deduplicate copies and keep separate sessions of the same exam', () => {
    const source = suiteExportFixture();
    const alpha = source.suiteEntries[0];
    source.suiteEntries = [{ id: 'nested', title: 'Nested', suiteEntries: [alpha, structuredClone(alpha),
        { ...alpha, sessionId: 'retake', duration: 50 }] }];
    const markdown = exporter().generateRecordMarkdown(source);
    assert.equal((markdown.match(/篇: Passage Alpha/g) || []).length, 2);
    assert.match(markdown, /50秒/);
});

test('legacy root-only scoped keys keep passage identity, range numbers and letter identifiers', () => {
    const input = record('legacy', {
        'p1-medium-183::q1': grade('A', 'A', true),
        'p3-medium-555::q1': grade('B', 'A', false),
        'p3-medium-555::q21-22': grade('C', 'C', true),
        'p3-medium-555::qa': grade('D', 'D', true)
    }, 3, 4);
    const markdown = exporter().generateRecordMarkdown(input);
    assert.match(markdown, /篇章: p1-medium-183/);
    assert.match(markdown, /篇章: p3-medium-555/);
    assert.match(markdown, /\| 21-22 \|/);
    assert.match(markdown, /\| A \| D \| D \| ✓ \|/);
    assert.doesNotMatch(markdown, /11831|35551/);
});

test('duration prefers root wall time, sums complete child durations and does not invent missing time', () => {
    const input = suiteExportFixture();
    const output = exporter();
    assert.match(output.generateRecordMarkdown(input).split('####')[0], /400秒/);
    delete input.duration;
    assert.match(output.generateRecordMarkdown(input).split('####')[0], /360秒/);
    input.suiteEntries[0].duration = null;
    assert.match(output.generateRecordMarkdown(input).split('####')[0], /未知（未保存）/);
    input.duration = -3;
    input.elapsedSeconds = '31';
    assert.match(output.generateRecordMarkdown(input).split('####')[0], /31秒/);
});

test('metadata/realData suite containers and rawData child answers remain exportable', () => {
    const input = suiteExportFixture();
    const before = structuredClone(input);
    for (const container of ['metadata', 'realData']) {
        const legacy = { ...input, [container]: { suiteEntries: input.suiteEntries } };
        delete legacy.suiteEntries;
        assertSuiteExport(exporter().generateRecordMarkdown(legacy));
    }
    const child = input.suiteEntries[0];
    input.suiteEntries[0] = { examId: child.examId, title: child.title, duration: child.duration, rawData: child };
    assertSuiteExport(exporter().generateRecordMarkdown(input));
    assert.equal(before.suiteEntries[0].answerComparison.q1.userAnswer, 'A');
});

test('uncovered root aggregate answers remain visible alongside incomplete child details', () => {
    const input = suiteExportFixture();
    input.suiteEntries[1] = { examId: 'passage-beta', title: 'Passage Beta', duration: 240, scoreInfo: { correct: 0, total: 1 } };
    const markdown = exporter().generateRecordMarkdown(input);
    assert.match(markdown, /历史聚合答案明细/);
    assert.match(markdown, /篇章: passage-beta/);
    assert.match(markdown, /\| 1 \| B \| A \| ✗ \|/);
    assert.equal((markdown.match(/\| 7 \|/g) || []).length, 1);
});

test('export preserves more than 50 questions and long answers, escapes title line breaks and table delimiters', () => {
    const comparison = Object.fromEntries(Array.from({ length: 60 }, (_, index) => [`q${index + 1}`, grade('A', 'A', true)]));
    comparison.q60 = grade('long|' + 'x'.repeat(150), 'long|' + 'x'.repeat(150), true);
    const input = record('long', comparison, 60, 60, { title: 'Title\n# Injected', duration: 1 });
    const markdown = exporter().generateRecordMarkdown(input);
    assert.match(markdown, /\| 60 \|/);
    assert.ok(markdown.includes('long\\|' + 'x'.repeat(150)));
    assert.ok(!markdown.includes('\n# Injected'));
});

test('partial child details cannot hide additional root questions or unscoped legacy answers', () => {
    const input = suiteExportFixture();
    input.answerComparison['passage-alpha::q2'] = grade('extra', 'extra', true);
    input.answerComparison.q3 = grade('unscoped', 'unscoped', true);
    const markdown = exporter().generateRecordMarkdown(input);
    assert.match(markdown, /\| 2 \| extra \| extra \| ✓ \|/);
    assert.match(markdown, /\| 3 \| unscoped \| unscoped \| ✓ \|/);
    assert.equal((markdown.match(/\| 7 \| C \|/g) || []).length, 1);
});

test('nested scoped root copies are emitted once while uncovered nested questions survive', () => {
    const row = grade('A', 'A', true);
    const input = { answerComparison: { 'outer::inner::q1': row, 'outer::inner::q2': grade('B', 'B', true) },
        suiteEntries: [{ id: 'outer', suiteEntries: [{ examId: 'inner', answerComparison: { q1: row } }] }] };
    const markdown = exporter().generateRecordMarkdown(input);
    assert.equal((markdown.match(/\| 1 \| A \|/g) || []).length, 1);
    assert.equal((markdown.match(/\| 2 \| B \|/g) || []).length, 1);
});

for (const input of suiteReviewFixtures()) {
    test(`PR326 compatibility: ${input.id} preserves evidence without changing saved inputs`, () => {
        const before = structuredClone(input);
        assertSuiteReviewExport(input.id, exporter().generateRecordMarkdown(input));
        assert.deepEqual(input, before);
    });
}

test('saved zero leaf duration still takes precedence over a conflicting positive score alias', () => {
    const markdown = exporter().generateRecordMarkdown({ duration: 0, scoreInfo: { timeSpent: 1200 } });
    assert.match(markdown, /\*\*用时:\*\* 0秒/);
    assert.doesNotMatch(markdown, /1200秒/);
});

test('direct legacy export uses the same authored/real/raw/nested precedence as persisted input', () => {
    const fact = (answer, duration) => ({ duration, answers: { q1: answer }, correctAnswerMap: { q1: answer },
        answerComparison: { q1: grade(answer, answer, true) } });
    const input = { title: 'Precedence', rawData: { ...fact('raw-wins', 20), realData: fact('nested-stale', 10) } };
    const output = exporter();
    const raw = output.generateRecordMarkdown(input);
    assert.match(raw, /20秒/);
    assert.match(raw, /\| 1 \| raw-wins \| raw-wins \| ✓ \|/);
    assert.doesNotMatch(raw, /nested-stale/);
    input.realData = fact('real-wins', 30);
    assert.match(output.generateRecordMarkdown(input), /\| 1 \| real-wins \| real-wins \| ✓ \|/);
    Object.assign(input, fact('authored-wins', 0));
    const authored = output.generateRecordMarkdown(input);
    assert.match(authored, /0秒/);
    assert.match(authored, /\| 1 \| authored-wins \| authored-wins \| ✓ \|/);
});
