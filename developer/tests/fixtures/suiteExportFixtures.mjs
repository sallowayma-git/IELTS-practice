import assert from 'node:assert/strict';
import { grade, record } from './historyCountFixtures.mjs';

export function suiteExportFixture() {
    const first = record('passage-alpha', {
        q1: grade('A', 'A', true), q7: grade('C', 'C, E', true), q8: grade('E', 'C, E', true)
    }, 3, 3, { title: 'Passage Alpha', duration: 120 });
    const second = record('passage-beta', { q1: grade('B', 'A', false) }, 0, 1,
        { title: 'Passage Beta', duration: 240 });
    return record('suite-export-309', {
        ...Object.fromEntries(Object.entries(first.answerComparison).map(([key, row]) => [`passage-alpha::${key}`, row])),
        ...Object.fromEntries(Object.entries(second.answerComparison).map(([key, row]) => [`passage-beta::${key}`, row]))
    }, 3, 4, { title: 'Suite export 309', duration: 400, suiteEntries: [first, second] });
}

export function assertSuiteExport(markdown) {
    const heading = markdown.match(/^### .*Suite export 309.*$/m);
    assert.ok(heading, 'suite record is present');
    const offset = markdown.indexOf(heading[0]);
    const nextRecord = markdown.indexOf('\n### ', offset + heading[0].length);
    markdown = markdown.slice(offset, nextRecord < 0 ? undefined : nextRecord);
    assert.match(markdown, /3\/4 \(75%\)/);
    assert.match(markdown, /\*\*用时:\*\* 400秒/);
    const alpha = markdown.indexOf('#### 第1篇: Passage Alpha 3/3 (100%)');
    const beta = markdown.indexOf('#### 第2篇: Passage Beta 0/1 (0%)');
    assert.ok(alpha >= 0 && beta > alpha, 'passage headings retain order, title and scores');
    assert.match(markdown.slice(alpha, beta), /\*\*用时:\*\* 120秒/);
    assert.match(markdown.slice(beta), /\*\*用时:\*\* 240秒/);
    assert.match(markdown.slice(alpha, beta), /\| 1 \| A \| A \| ✓ \|/);
    assert.match(markdown.slice(alpha, beta), /\| 7 \| C \| C, E \| ✓ \|/);
    assert.match(markdown.slice(alpha, beta), /\| 8 \| E \| C, E \| ✓ \|/);
    assert.match(markdown.slice(beta), /\| 1 \| B \| A \| ✗ \|/);
    assert.equal((markdown.match(/\| Question \|/g) || []).length, 2, 'root aggregate copies are not repeated');
}

export function suiteReviewFixtures() {
    const missing = suiteExportFixture();
    missing.id = missing.examId = 'suite-missing-duration-309';
    missing.title = missing.id;
    delete missing.duration;
    const zero = structuredClone(missing);
    zero.id = zero.examId = zero.title = 'suite-zero-duration-309';
    zero.duration = 0;
    const allZero = structuredClone(zero);
    allZero.id = allZero.examId = allZero.title = 'suite-all-zero-duration-309';
    allZero.suiteEntries.forEach(entry => { entry.duration = 0; });
    const nested = suiteExportFixture();
    nested.id = nested.examId = nested.title = 'suite-raw-real-data-309';
    delete nested.answerComparison;
    delete nested.answers;
    delete nested.correctAnswerMap;
    delete nested.scoreInfo.details;
    nested.suiteEntries = nested.suiteEntries.map(entry => ({
        examId: entry.examId, title: entry.title, duration: entry.duration,
        rawData: { realData: entry }
    }));
    return [missing, zero, allZero, nested];
}

export function assertSuiteReviewExport(id, markdown) {
    const heading = markdown.split('\n').find(line => line.startsWith('### ') && line.includes(id));
    assert.ok(heading, `${id} record exists`);
    const offset = markdown.indexOf(heading);
    const end = markdown.indexOf('\n### ', offset + heading.length);
    const section = markdown.slice(offset, end < 0 ? undefined : end);
    const summary = section.split('####')[0];
    if (id === 'suite-missing-duration-309' || id === 'suite-zero-duration-309') {
        assert.match(summary, /\*\*用时:\*\* 360秒（各篇合计）/);
    } else if (id === 'suite-all-zero-duration-309') {
        assert.match(summary, /\*\*用时:\*\* 0秒/);
    } else if (id === 'suite-raw-real-data-309') {
        assert.match(section, /\| 7 \| C \| C, E \| ✓ \|/);
        assert.match(section, /\| 8 \| E \| C, E \| ✓ \|/);
        assert.match(section, /\| 1 \| B \| A \| ✗ \|/);
        assert.equal((section.match(/\| Question \|/g) || []).length, 2);
        assert.ok(!section.includes('未保存逐题答案明细'));
    }
}
