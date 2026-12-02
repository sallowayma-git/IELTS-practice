import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { test } from 'node:test';

const source = (file) => fs.readFileSync(new URL(`../../../js/${file}`, import.meta.url), 'utf8');
function harness(extra = {}) {
    const window = { ...extra };
    const context = vm.createContext({ window, console, document: { getElementById: () => null } });
    vm.runInContext(source('data/practiceRecordSource.js'), context);
    vm.runInContext(source('services/browseLearningState.js'), context);
    return { window, context, state: window.BrowseLearningState };
}
const exam = (id = 'p1', library = null) => ({ id, type: 'reading', libraryConfigurationId: library });
const record = (id = 'old', overrides = {}) => ({
    id, examId: 'p1', type: 'reading', metadata: { libraryConfigurationId: null },
    completedAt: '2026-09-01T10:00:00Z', correctAnswers: 5, totalQuestions: 10, ...overrides
});

test('exact catalog IDs avoid legacy title normalization while mismatches retain alias fallback', () => {
    const { state } = harness();
    let titleReads = 0;
    const catalog = [{ ...exam(), get title() { titleReads += 1; return 'Legacy passage'; } }];
    const rows = Array.from({ length: 1000 }, (_, i) => record(`r${i}`));
    assert.equal(state.buildIndex(rows, { exams: catalog }).size, 1);
    assert.equal(titleReads, 0, 'normal history must not build unused title/path aliases');
    assert.equal(state.buildIndex([record('old', { examId: 'retired', title: 'Legacy passage' })],
        { exams: catalog }).get(state.completionIdentity(exam(), true)).percentage, 50);
    assert.ok(titleReads > 0);
});

test('latest valid graded retake clears red status; fractional scores use the exact 60% boundary', () => {
    const { state } = harness();
    const key = state.identity(exam(), true);
    assert.equal(state.buildIndex([record()]).get(key).wrong, true);
    const retake = record('retake', { completedAt: '2026-09-02', correctAnswers: 10 });
    const result = state.buildIndex([retake, record()]).get(key);
    assert.equal(result.percentage, 100);
    assert.equal(result.wrong, false);
    assert.equal(state.percentage(record('partial', { correctAnswers: 5.99 })), 59.9);
    assert.equal(state.buildIndex([record('partial', { correctAnswers: 5.99 })]).get(key).wrong, true);
    assert.equal(state.buildIndex([record('boundary', { correctAnswers: 6 })]).get(key).wrong, false);
});

test('draft, interruption, demo, ungradable and missing-score records cannot replace a graded result', () => {
    const { state } = harness();
    const invalid = [
        { status: 'draft' }, { status: 'interrupted' }, { status: 'started' },
        { graded: false }, { gradable: false }, { totalQuestions: 0 },
        { correctAnswers: null }, { correctAnswers: 11 }, { dataSource: 'demo' },
        { browseScore: { earned: null, possible: 10 }, correctAnswers: 0 }
    ].map((fields, index) => record(`invalid-${index}`, { completedAt: '2026-09-03', ...fields }));
    const index = state.buildIndex([record(), ...invalid]);
    assert.equal(index.size, 1);
    assert.equal(index.get(state.identity(exam(), true)).tieBreak, 'old');
    assert.equal(state.buildIndex(invalid).size, 0);
});

test('completion uses exam ID regardless of missing, default or custom provenance', () => {
    const { state } = harness();
    const index = state.buildIndex([
        record('default'), record('custom', { metadata: { libraryConfigurationId: 'custom' }, correctAnswers: 9 }),
        record('legacy', { metadata: {}, completedAt: '2026-09-09', correctAnswers: 10 })
    ]);
    assert.equal(index.size, 1);
    assert.equal(index.get(state.completionIdentity(exam(), true)).percentage, 100);
    assert.equal(state.completionIdentity(exam('p1', 'custom'), true), state.completionIdentity(exam(), true));
    assert.equal(state.buildIndex([record('legacy', { metadata: {} })]).size, 1);
    assert.equal(state.completionIdentity({ type: 'reading' }, true), null);
});

test('suite entries keep their own exam ID, score and completion time without copying parent totals', () => {
    const { state } = harness();
    const suite = record('suite', {
        examId: 'p1', completedAt: '2026-09-05', correctAnswers: 30, totalQuestions: 30,
        suiteEntrySummaries: [
            record('child', { completedAt: '2026-09-02', correctAnswers: 3 }),
            record('other-library', { examId: 'p3', metadata: { libraryConfigurationId: 'other' }, correctAnswers: 8 }),
            record('unknown-score', { examId: 'p2', browseScore: { earned: null, possible: 10 } })
        ]
    });
    const index = state.buildIndex([suite, record('child', { completedAt: '2026-09-02', correctAnswers: 3 })]);
    assert.equal(index.size, 2);
    assert.equal(index.get(state.identity(exam(), true)).percentage, 30);
    assert.equal(index.get(state.identity(exam(), true)).timestamp, Date.parse('2026-09-02'));
    assert.equal(index.get(state.completionIdentity(exam('p3', 'other'), true)).percentage, 80);
    assert.equal(index.has(state.identity(exam('p2'), true)), false);
});

test('catalog restores legacy IDs, titles and suite children without changing history', () => {
    const { window, context, state } = harness();
    vm.runInContext(source('views/legacyViewBundle.js'), context);
    const exams = [{ ...exam(), title: 'Termite Mounds 白蚁丘' }, exam('p2')];
    const legacy = record('legacy', { metadata: {}, examId: 'old-id',
        title: exams[0].title, type: undefined });
    const before = JSON.stringify(legacy);
    const options = { exams };
    const prepared = window.prepareBrowseCompletionIndex([legacy], options);
    window.commitBrowseCompletionIndex(prepared);
    assert.equal(window.getBrowseLearningStatus(exams[0]).percentage, 50);
    assert.equal(window.LegacyExamListView.prototype._getCompletionStatus(exams[0]).wrong, true);
    assert.deepEqual(state.filter(exams, { learningState: 'completed' }, new Set(),
        window.getBrowseLearningStatus), [exams[0]]);
    assert.equal(JSON.stringify(legacy), before);
    const suite = record('suite', { metadata: {}, type: 'reading-suite', suiteEntrySummaries: [
        record('child', { metadata: {}, examId: 'p2', correctAnswers: 8 })
    ] });
    assert.equal(state.buildIndex([suite], options).get(state.identity(exam('p2'), true)).percentage, 80);
    const retake = record('retake', { completedAt: '2026-09-03', correctAnswers: 10 });
    assert.equal(state.buildIndex([legacy, retake], options).get(state.identity(exam(), true)).wrong, false);
});

test('compatibility accepts any source but rejects ambiguous aliases and invalid grades', () => {
    const { state } = harness();
    const legacy = record('legacy', { metadata: {}, examId: 'obsolete', title: 'Shared' });
    const exams = [{ ...exam(), title: 'Shared' }, { ...exam('p2'), title: 'Shared' }];
    const index = state.buildIndex([legacy], { exams });
    assert.equal(index.has(state.completionIdentity(exam(), true)), false);
    assert.equal(index.has(state.completionIdentity(exam('p2'), true)), false);
    assert.equal(state.buildIndex([legacy], { exams: [exams[0]] })
        .get(state.completionIdentity(exam(), true)).percentage, 50);
    assert.equal(state.buildIndex([record('legacy', { metadata: {} })], {
        exams: [exam('p1', 'custom')]
    }).get(state.completionIdentity(exam('p1', 'custom'), true)).percentage, 50);
    assert.equal(state.buildIndex([record('legacy', { metadata: {}, status: 'interrupted' })], {
        exams: [exam()]
    }).size, 0);
});

test('a re-imported passage with an unknown ID matches a title differing only in case or spacing', () => {
    const { state } = harness();
    const exams = [{ ...exam(), title: 'Marketing and Mind Control 营销心理学' }];
    const reimported = record('reimported', { examId: 'never-listed', title: 'Marketing  and mind control 营销心理学' });
    assert.equal(state.buildIndex([reimported], { exams }).get(state.completionIdentity(exam(), true)).percentage, 50);
});

test('untyped records count only through a catalog match on every rebuild path', () => {
    const { window, context, state } = harness();
    vm.runInContext(source('views/legacyViewBundle.js'), context);
    const untyped = record('untyped', { type: undefined, metadata: {} });
    const unknown = record('unknown', { type: undefined, metadata: {}, examId: 'not-in-catalog' });
    assert.equal(state.buildIndex([untyped]).size, 0);
    assert.equal(state.buildIndex([unknown], { exams: [exam()] }).size, 0);
    const getCardStatus = window.LegacyExamListView.prototype._getCompletionStatus;
    window.rebuildBrowseCompletionIndex([untyped]);
    assert.equal(getCardStatus(exam()), null);
    window.rebuildBrowseCompletionIndex([untyped], { exams: [exam()] });
    assert.equal(getCardStatus(exam()).percentage, 50);
});

test('latest ordering ignores migration updates, rejects missing time and deterministically resolves equal timestamps', () => {
    const { state } = harness();
    const rows = [record('z', { correctAnswers: 9 }), record('a', { correctAnswers: 1, updatedAt: '2030-01-01' })];
    const key = state.identity(exam(), true);
    assert.equal(state.buildIndex(rows).get(key).tieBreak, 'z');
    assert.equal(state.buildIndex(rows.reverse()).get(key).tieBreak, 'z');
    assert.equal(state.buildIndex([record('missing-time', { completedAt: null })]).size, 0);
    assert.equal(state.buildIndex([record('invalid-time', { completedAt: 1e20 })]).size, 0);
    const actualSubmission = record('imported', { completedAt: '2030-01-01', browseScore: {
        earned: 1, possible: 10, submittedAt: Date.parse('2026-08-01')
    } });
    assert.equal(state.buildIndex([actualSubmission, record('retake')]).get(key).tieBreak, 'retake');
});

test('favorite AND single learning state composes within the input scope and excludes listening when active', () => {
    const { state } = harness();
    const exams = [exam(), exam('p2'), exam('p3', 'other'), { ...exam('l1'), type: 'listening' }];
    const index = state.buildIndex([record()]);
    const getStatus = (item) => index.get(state.identity(item, true));
    const favorites = new Set([state.identity(exam('p2'), true), state.identity(exam(), true)]);
    const ids = (selection) => state.filter(exams, selection, favorites, getStatus).map(item => item.id);
    assert.deepEqual(ids({ learningState: 'unattempted', favoritesOnly: true }), ['p2']);
    assert.deepEqual(ids({ learningState: 'wrong' }), ['p1']);
    assert.deepEqual(ids({ learningState: 'completed' }), ['p1']);
    assert.equal(state.filter(exams, {}, favorites, getStatus), exams);
    assert.deepEqual(state.filter([], { favoritesOnly: true }, favorites, getStatus), []);
});

test('an explicit reset wins delayed preference hydration and retains favorites', async () => {
    let resolve;
    const gate = new Promise(done => { resolve = done; });
    const { window, context, state } = harness({
        AppData: { preferences: { getBrowse: () => gate } }, getBrowseLearningStatus: () => null
    });
    vm.runInContext(source('components/browseLearningControls.js'), context);
    const pending = window.BrowseLearningControls.ready();
    window.BrowseLearningControls.resetSelection();
    resolve({ learningState: 'completed', favoritesOnly: true, readingFavorites: { [state.identity(exam(), true)]: true } });
    await pending;
    assert.equal(window.BrowseLearningControls.filter([exam(), exam('p2')]).length, 2);
});

test('a reset before hydration preserves the persisted sort mode', async () => {
    let resolve;
    const gate = new Promise(done => { resolve = done; });
    const { window, context } = harness({
        AppData: { preferences: { getBrowse: () => gate } }
    });
    vm.runInContext(source('components/browseLearningControls.js'), context);
    const pending = window.BrowseLearningControls.ready();

    // Navigation may reset learning state before the first browse preference
    // read settles. That reset must not fence the independently persisted sort.
    window.BrowseLearningControls.resetSelection();
    resolve({ learningState: 'completed', favoritesOnly: true, sortMode: 'difficulty-desc' });
    await pending;

    assert.equal(window.__browseSortMode, 'difficulty-desc');
    assert.deepEqual(
        window.BrowseLearningControls.filter([exam(), exam('p2')]),
        [exam(), exam('p2')],
        'the reset still owns learning state and favorites'
    );
});

test('failed learning preference reads keep Browse usable and retry saved selections', async () => {
    let reads = 0;
    const { window, context, state } = harness({
        AppData: { preferences: { getBrowse: async () => {
            if (++reads === 1) throw new Error('Transient preference read failure');
            return { learningState: 'completed', favoritesOnly: true,
                readingFavorites: { [state.identity(exam(), true)]: true } };
        } } },
        getBrowseLearningStatus: (item) => item.id === 'p1' ? { percentage: 90 } : null
    });
    vm.runInContext(source('components/browseLearningControls.js'), context);
    await assert.doesNotReject(window.BrowseLearningControls.ready());
    const exams = [exam(), exam('p2')];
    assert.equal(window.BrowseLearningControls.filter(exams), exams, 'default results remain available');
    await window.BrowseLearningControls.ready();
    assert.equal(reads, 2);
    assert.deepEqual(window.BrowseLearningControls.filter(exams), [exams[0]]);
});

test('retrying failed preference hydration cannot overwrite an explicit reset', async () => {
    let reads = 0;
    const { window, context } = harness({
        AppData: { preferences: { getBrowse: async () => {
            if (++reads === 1) throw new Error('Transient preference read failure');
            return { learningState: 'completed', favoritesOnly: true };
        } } }, getBrowseLearningStatus: () => null
    });
    vm.runInContext(source('components/browseLearningControls.js'), context);
    await window.BrowseLearningControls.ready();
    window.BrowseLearningControls.resetSelection();
    await window.BrowseLearningControls.ready();
    const exams = [exam(), exam('p2')];
    assert.equal(window.BrowseLearningControls.filter(exams), exams);
});

test('cards and filters share the accepted exam-ID completion projection', () => {
    const { window, context } = harness();
    vm.runInContext(source('views/legacyViewBundle.js'), context);
    const prepared = window.prepareBrowseCompletionIndex([record(), record('ungradable', {
        completedAt: '2026-09-09', browseScore: { earned: null, possible: 10 }
    })]);
    assert.equal(window.getBrowseLearningStatus(exam()), null, 'preparing does not publish unfinished state');
    window.commitBrowseCompletionIndex(prepared);
    const getCardStatus = window.LegacyExamListView.prototype._getCompletionStatus;
    assert.equal(getCardStatus(exam()).percentage, 50);
    assert.equal(getCardStatus(exam('p1', 'other')).percentage, 50);
    assert.equal(window.getBrowseLearningStatus(exam()).wrong, true);
    window.rebuildBrowseCompletionIndex([record('retake', { correctAnswers: 10 })]);
    assert.equal(getCardStatus(exam()).percentage, 100);
    assert.equal(window.getBrowseLearningStatus(exam()).wrong, false);
});

test('committed restored preferences reload favorites without a page reload', async () => {
    let listener;
    let reads = 0;
    const favorite = id => ({ learningState: 'all', favoritesOnly: true,
        readingFavorites: { [JSON.stringify([null, 'reading', id])]: true } });
    let saved = favorite('p1');
    const { window, context } = harness({
        AppData: {
            preferences: { getBrowse: async () => { reads += 1; return saved; } },
            backups: { onDataCommitted: callback => { listener = callback; } }
        }, getBrowseLearningStatus: () => null
    });
    vm.runInContext(source('components/browseLearningControls.js'), context);
    const controls = window.BrowseLearningControls;
    const exams = [exam(), exam('p2')];
    await controls.ready();
    assert.deepEqual(controls.filter(exams), [exams[0]]);
    await listener({ targets: [{ logicalKey: 'backups.entries' }] });
    assert.equal(reads, 1, 'unrelated commits retain the cached projection');
    saved = favorite('p2');
    await listener({ targets: [{ logicalKey: 'preferences.values' }] });
    assert.deepEqual(controls.filter(exams), [exams[1]], 'restored stars and Favorites-only use the new map');
    saved = { ...saved, readingFavorites: {} };
    await listener({ targets: [{ logicalKey: 'preferences.values' }] });
    assert.deepEqual(controls.filter(exams), [], 'restoring an empty map clears all favorite results');
});

test('a stale preference read cannot overwrite a committed restore or a user reset', async () => {
    let listener;
    let finishOld;
    let reads = 0;
    const oldRead = new Promise(resolve => { finishOld = resolve; });
    const restored = { favoritesOnly: true, readingFavorites: { [JSON.stringify([null, 'reading', 'p2'])]: true } };
    const { window, context } = harness({
        AppData: {
            preferences: { getBrowse: () => ++reads === 1 ? oldRead : Promise.resolve(restored) },
            backups: { onDataCommitted: callback => { listener = callback; } }
        }, getBrowseLearningStatus: () => null
    });
    vm.runInContext(source('components/browseLearningControls.js'), context);
    const controls = window.BrowseLearningControls;
    const pending = controls.ready();
    await listener({ targets: [{ logicalKey: 'preferences.values' }] });
    finishOld({ favoritesOnly: true, readingFavorites: { [JSON.stringify([null, 'reading', 'p1'])]: true } });
    await pending;
    const exams = [exam(), exam('p2')];
    assert.deepEqual(controls.filter(exams), [exams[1]]);
    controls.resetSelection();
    await listener({ targets: [{ logicalKey: 'preferences.values' }] });
    assert.equal(controls.filter(exams), exams, 'the committed refresh preserves the explicit reset');
});
