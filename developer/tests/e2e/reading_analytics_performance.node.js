// Run from the repository root. All records are synthetic.
import fs from 'node:fs';
import vm from 'node:vm';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';

const sourcePath = 'js/services/readingAnalytics.js';
const baseline = process.env.BASE_REF || '89eba2f9';
function load(source) {
    const sandbox = {};
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(source, sandbox);
    return sandbox.ReadingAnalytics.aggregate;
}
const before = load(execFileSync('git', ['show', `${baseline}:${sourcePath}`], { encoding: 'utf8' }));
const after = load(fs.readFileSync(sourcePath, 'utf8'));
const results = [];
for (const count of [1000, 4000]) {
    const records = [];
    for (let i = 0; i < count; i++) {
        const shared = {
            type: 'reading', status: 'completed', correctAnswers: 1, totalQuestions: 2,
            date: '2026-11-29T12:00:00Z', metadata: { libraryConfigurationId: null, category: 'P1' }
        };
        records.push({ ...shared, id: `suite-${i}`, sessionId: `suite-${i}`, suiteMode: true });
        records.push({ ...shared, id: `child-${i}`, sessionId: `child-${i}`,
            examId: `exam-${i}`, suiteSessionId: `suite-${i}` });
    }
    const row = { records: records.length, beforeMs: [], afterMs: [] };
    for (let run = 0; run < 3; run++) {
        let start = performance.now();
        const original = before(records);
        row.beforeMs.push(Math.round(performance.now() - start));
        start = performance.now();
        const optimized = after(records);
        row.afterMs.push(Math.round(performance.now() - start));
        assert.deepEqual(JSON.parse(JSON.stringify(optimized)), JSON.parse(JSON.stringify(original)));
    }
    results.push(row);
}
fs.mkdirSync('developer/tests/e2e/reports', { recursive: true });
const report = { baseline, results };
fs.writeFileSync('developer/tests/e2e/reports/reading-analytics-performance.json', JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
