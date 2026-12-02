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
