import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import test from 'node:test';

const root = new URL('../../../', import.meta.url);
const read = file => fs.readFileSync(new URL(file, root), 'utf8');

for (const examId of ['p3-low-240', 'p1-medium-247']) {
    test(`issue #352 loads ${examId} through the shipped manifests and real registries`, () => {
        const window = {};
        const context = vm.createContext({ window, globalThis: window });
        for (const file of ['js/runtime/readingExamRegistry.js', 'js/runtime/readingExplanationRegistry.js',
            'assets/generated/reading-exams/manifest.js', 'assets/generated/reading-explanations/manifest.js']) {
            vm.runInContext(read(file), context, { filename: file });
        }
        const payloads = [];
        for (const [manifest, registry, directory] of [
            [window.__READING_EXAM_MANIFEST__, window.__READING_EXAM_DATA__, 'reading-exams'],
            [window.__READING_EXPLANATION_MANIFEST__, window.__READING_EXPLANATION_DATA__, 'reading-explanations'],
        ]) {
            // Iterate required exam IDs, not the surviving explanation entries:
            // losing both the module and entry must still fail on a clean tree.
            const entry = manifest[examId];
            assert.ok(entry, `${examId}: missing ${directory} manifest entry`);
            assert.equal(entry.examId, examId);
            assert.equal(entry.dataKey, examId);
            const script = new URL(entry.script, new URL(`assets/generated/${directory}/`, root));
            vm.runInContext(fs.readFileSync(script, 'utf8'), context, { filename: script.pathname });
            assert.deepEqual(Array.from(registry.keys()), [examId], `${examId}: registry identity`);
            const payload = registry.get(entry.dataKey);
            assert.equal(payload.examId, examId);
            payloads.push(JSON.parse(JSON.stringify(payload)));
        }
        const [exam, explanation] = payloads;
        assert.equal(explanation.schemaVersion, 'ReadingExplanationV1');
        const items = explanation.questionExplanations.flatMap((section) => section.items || []);
        assert.deepEqual(items.map((item) => item.questionId), exam.questionOrder);
        assert.equal(items.length, examId === 'p3-low-240' ? 14 : 13);
        for (const item of items) {
            assert.equal(String(item.questionNumber), exam.questionDisplayMap[item.questionId]);
            assert.ok(item.text.trim(), `${examId}/${item.questionId}: empty explanation`);
        }
        if (examId === 'p1-medium-247') {
            assert.equal(explanation.passageNotes.length, 9);
            assert.deepEqual(explanation.passageNotes.map((note) => note.sourceUnitId),
                Array.from({ length: 9 }, (_, index) => `block:p-${index + 1}`));
            assert.ok(explanation.passageNotes.every((note) => note.text.trim()));
        }
    });
}
