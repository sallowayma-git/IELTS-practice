#!/usr/bin/env node
import fs from 'fs';
import path from 'path';
import vm from 'vm';
import assert from 'assert';
import { fileURLToPath } from 'url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const repoRoot = path.resolve(__dirname, '..', '..', '..');

function loadScript(relativePath, context) {
    const source = fs.readFileSync(path.join(repoRoot, relativePath), 'utf8');
    vm.runInContext(source, context, { filename: relativePath });
}

function deferred() {
    let resolve;
    let reject;
    const promise = new Promise((res, rej) => {
        resolve = res;
        reject = rej;
    });
    return { promise, resolve, reject };
}

function createHarness({
    examIndex = [],
    records = [],
    initialBrowse = null,
    browseReadGate = null,
    browseWriteHook = null,
    deferAppData = false
} = {}) {
    let persistedBrowse = initialBrowse ? structuredClone(initialBrowse) : null;
    let failNextWrite = false;
    const commitListeners = new Set();
    function commitBrowsePatch(value, options = {}) {
        persistedBrowse = Object.assign({}, persistedBrowse, structuredClone(value));
        const receipt = { committed: true, operationId: options.operationId || 'external-preference-write' };
        for (const listener of commitListeners) {
            listener({ targets: [{ logicalKey: 'preferences.values' }], receipt });
        }
        return receipt;
    }
    const documentStub = {
        addEventListener() {},
        getElementById() { return null; },
        querySelector() { return null; }
    };
    const appData = {
        ready: Promise.resolve(),
        preferences: {
            async getBrowse() {
                if (browseReadGate) await browseReadGate;
                return persistedBrowse ? structuredClone(persistedBrowse) : null;
            },
            async patchBrowse(value, options) {
                if (failNextWrite) {
                    failNextWrite = false;
                    throw new Error('injected preference commit failure');
                }
                if (typeof browseWriteHook === 'function') {
                    await browseWriteHook(structuredClone(value));
                }
                return commitBrowsePatch(value, options);
            }
        },
        backups: { onDataCommitted(listener) { commitListeners.add(listener); } }
    };
    const windowStub = {
        AppData: deferAppData ? null : appData,
        enableAppData() {
            windowStub.AppData = appData;
        },
        addEventListener() {},
        failNextBrowsePreferenceWrite() { failNextWrite = true; }
    };

    const sandbox = {
        window: windowStub,
        globalThis: windowStub,
        document: documentStub,
        console: { log() {}, warn() {}, error() {}, info() {} },
        Date,
        Math,
        JSON,
        Map,
        Set,
        Array,
        Object,
        String,
        Number,
        RegExp,
        requestAnimationFrame(fn) {
            return fn();
        }
    };
    const context = vm.createContext(sandbox);
    loadScript('js/utils/BrowsePreferencesUtils.js', context);
    return {
        window: windowStub,
        examIndex,
        records,
        commitBrowsePatch,
        readPersistedBrowse() {
            return persistedBrowse ? structuredClone(persistedBrowse) : null;
        }
    };
}

const results = [];
function recordResult(name, detail) {
    results.push({ name, passed: true, detail, timestamp: new Date().toISOString() });
}

function readPreferences(windowStub) {
    return windowStub.getBrowseViewPreferences();
}

async function testRecordMetadataBuildsAnchorWithoutCurrentExamIndex() {
    const { window, examIndex } = createHarness({
        examIndex: [{
            id: 'unrelated-current-config-exam',
            title: 'Unrelated Current Config',
            category: 'P4',
            type: 'listening'
        }],
        records: []
    });
    const record = {
        id: 'old-reading-record',
        examId: 'old-reading-p1',
        title: 'P1 Reading From Previous Library',
        metadata: {
            examType: 'reading'
        },
        endTime: '2026-05-22T08:00:00.000Z'
    };

    window.updateBrowseAnchorsFromRecords([record], examIndex);
    await window.flushBrowsePreferenceWrites();
    const prefs = readPreferences(window);
    assert(prefs.listAnchors, '应写入浏览锚点');
    assert(prefs.listAnchors['P1|reading'], '历史阅读记录应在当前题库不含该题时仍产生 P1|reading 锚点');
    assert.strictEqual(prefs.listAnchors['P1|reading'].examId, 'old-reading-p1');
    assert.strictEqual(prefs.listAnchors['P1|reading'].title, 'P1 Reading From Previous Library');

    recordResult('历史记录不依赖当前题库也能生成浏览锚点', prefs.listAnchors['P1|reading']);
}

async function testExplicitMetadataOutranksCurrentExamIndex() {
    const { window, examIndex } = createHarness({
        examIndex: [{
            id: 'recorded-exam',
            title: 'Wrong Current Index Match',
            category: 'P4',
            type: 'listening'
        }],
        records: []
    });
    const record = {
        id: 'recorded-history',
        examId: 'recorded-exam',
        title: 'P2 Reading Historical Title',
        metadata: {
            category: 'P2',
            examType: 'reading'
        },
        timestamp: 1770000000000
    };

    const info = window.resolveRecordExamInfo(record, examIndex);
    assert.strictEqual(info.category, 'P2', '记录自身 metadata.category 必须优先于当前题库索引');
    assert.strictEqual(info.type, 'reading', '记录自身 metadata.examType 必须优先于当前题库索引');

    window.updateBrowseAnchorsFromRecords([record], examIndex);
    await window.flushBrowsePreferenceWrites();
    const prefs = readPreferences(window);
    assert(prefs.listAnchors['P2|reading'], '锚点 key 应来自历史记录自身 metadata');
    assert(!prefs.listAnchors['P4|listening'], '当前活动题库的同 id 元数据不能污染历史记录锚点');

    recordResult('历史记录 metadata 优先于当前题库索引', info);
}

async function testLatestTimestampWinsPerFilter() {
    const { window, examIndex } = createHarness();
    window.updateBrowseAnchorsFromRecords([
        {
            id: 'old',
            examId: 'old-p3',
            title: 'P3 Reading Old',
            metadata: { category: 'P3', examType: 'reading' },
            timestamp: 1700000000000
        },
        {
            id: 'new',
            examId: 'new-p3',
            title: 'P3 Reading New',
            metadata: { category: 'P3', examType: 'reading' },
            timestamp: 1800000000000
        }
    ], examIndex);
    await window.flushBrowsePreferenceWrites();

    const prefs = readPreferences(window);
    assert.strictEqual(prefs.listAnchors['P3|reading'].examId, 'new-p3', '同一筛选下应保留最新练习记录锚点');

    recordResult('浏览锚点按时间保留最新记录', prefs.listAnchors['P3|reading']);
}

async function testDelayedAnchorProjectionPublishesBeforePersistence() {
    const writeGate = deferred();
    const { window, readPersistedBrowse } = createHarness({
        browseWriteHook: async () => writeGate.promise
    });
    await window.whenBrowseViewPreferencesReady();
    const updates = window.prepareBrowseAnchorUpdates([{
        id: 'staged-anchor-record',
        examId: 'staged-anchor-exam',
        title: 'P2 Reading Staged',
        metadata: { category: 'P2', examType: 'reading' },
        timestamp: 1800000000000
    }], []);

    assert.strictEqual(
        window.getBrowseViewPreferences().listAnchors['P2|reading'],
        undefined,
        'anchor preparation must not mutate the accepted preference cache'
    );
    assert.strictEqual(window.commitBrowseAnchorUpdates(updates, {
        practiceProjectionGeneration: 7
    }), true);
    assert.strictEqual(
        window.getBrowseViewPreferences().listAnchors['P2|reading'].examId,
        'staged-anchor-exam',
        'the accepted anchor projection must be visible before persistence settles'
    );
    assert.strictEqual(readPersistedBrowse(), null, 'the delayed write must still be pending');
    assert.deepStrictEqual(
        structuredClone(window.getBrowseAnchorProjectionState()),
        { revision: 1, generation: 7, persistence: 'pending' }
    );
    writeGate.resolve();
    await window.flushBrowsePreferenceWrites();
    assert.strictEqual(
        readPersistedBrowse().listAnchors['P2|reading'].examId,
        'staged-anchor-exam'
    );
    assert.strictEqual(window.getBrowseAnchorProjectionState().persistence, 'persisted');
    recordResult('浏览锚点投影先于延迟持久化同步发布', updates['P2|reading']);
}

async function testRejectedAnchorPersistenceRetainsCurrentProjection() {
    const { window, readPersistedBrowse } = createHarness();
    await window.whenBrowseViewPreferencesReady();
    const baseline = window.prepareBrowseAnchorUpdates([{
        id: 'baseline-anchor-record',
        examId: 'baseline-anchor-exam',
        title: 'P2 Reading Baseline',
        metadata: { category: 'P2', examType: 'reading' },
        timestamp: 1799999999999
    }], []);
    assert.strictEqual(window.commitBrowseAnchorUpdates(baseline, {
        practiceProjectionGeneration: 8
    }), true);
    await window.flushBrowsePreferenceWrites();
    assert.deepStrictEqual(Object.keys(readPersistedBrowse().listAnchors), ['P2|reading']);

    window.failNextBrowsePreferenceWrite();
    const rejected = window.prepareBrowseAnchorUpdates([{
        id: 'rejected-anchor-record',
        examId: 'rejected-anchor-exam',
        title: 'P3 Reading Rejected Persistence',
        metadata: { category: 'P3', examType: 'reading' },
        timestamp: 1800000000000
    }], []);

    assert.strictEqual(window.commitBrowseAnchorUpdates(rejected, {
        practiceProjectionGeneration: 9
    }), true);
    await window.flushBrowsePreferenceWrites();
    assert.strictEqual(
        window.getBrowseViewPreferences().listAnchors['P3|reading'].examId,
        'rejected-anchor-exam',
        'a durable rejection must not tear down the accepted live projection'
    );
    assert.deepStrictEqual(
        Object.keys(window.getBrowseViewPreferences().listAnchors),
        ['P3|reading']
    );
    assert.deepStrictEqual(
        Object.keys(readPersistedBrowse().listAnchors),
        ['P2|reading'],
        'the injected rejection must leave the older durable snapshot unchanged'
    );
    assert.strictEqual(window.getBrowseAnchorProjectionState().persistence, 'failed');

    const stale = window.prepareBrowseAnchorUpdates([{
        id: 'stale-anchor-record',
        examId: 'stale-anchor-exam',
        title: 'P4 Reading Stale',
        metadata: { category: 'P4', examType: 'reading' },
        timestamp: 1800000000001
    }], []);
    assert.strictEqual(window.commitBrowseAnchorUpdates(stale, {
        practiceProjectionGeneration: 8
    }), false, 'an older generation must not replace the accepted projection');
    assert.deepStrictEqual(
        Object.keys(window.getBrowseViewPreferences().listAnchors),
        ['P3|reading']
    );

    assert.strictEqual(window.commitBrowseAnchorUpdates(rejected, {
        practiceProjectionGeneration: 10
    }), true);
    await window.flushBrowsePreferenceWrites();
    assert.deepStrictEqual(Object.keys(readPersistedBrowse().listAnchors), ['P3|reading']);
    assert.strictEqual(window.getBrowseAnchorProjectionState().persistence, 'persisted');
    recordResult('锚点持久化失败保留当前代投影并由更新代收敛', rejected['P3|reading']);
}

async function testConsecutiveAnchorSnapshotsReplacePendingPredecessor() {
    const firstWriteGate = deferred();
    const firstWriteStarted = deferred();
    let writeCount = 0;
    const { window, readPersistedBrowse } = createHarness({
        browseWriteHook: async () => {
            writeCount += 1;
            if (writeCount === 1) {
                firstWriteStarted.resolve();
                await firstWriteGate.promise;
            }
        }
    });
    await window.whenBrowseViewPreferencesReady();

    const first = window.prepareBrowseAnchorUpdates([{
        id: 'first-anchor-record',
        examId: 'first-anchor-exam',
        title: 'P2 Reading First',
        metadata: { category: 'P2', examType: 'reading' },
        timestamp: 1800000000000
    }], []);
    assert.strictEqual(window.commitBrowseAnchorUpdates(first, {
        practiceProjectionGeneration: 10
    }), true);
    await firstWriteStarted.promise;
    const second = window.prepareBrowseAnchorUpdates([{
        id: 'second-anchor-record',
        examId: 'second-anchor-exam',
        title: 'P3 Reading Second',
        metadata: { category: 'P3', examType: 'reading' },
        timestamp: 1800000000001
    }], []);
    assert.strictEqual(window.commitBrowseAnchorUpdates(second, {
        practiceProjectionGeneration: 11
    }), true);
    assert.deepStrictEqual(
        Object.keys(window.getBrowseViewPreferences().listAnchors),
        ['P3|reading'],
        'the newer full projection must synchronously replace pending A'
    );
    firstWriteGate.resolve();
    await window.flushBrowsePreferenceWrites();
    assert.deepStrictEqual(
        Object.keys(readPersistedBrowse().listAnchors),
        ['P3|reading'],
        'the later durable snapshot must remove every A-only anchor'
    );
    assert.strictEqual(readPersistedBrowse().listAnchors['P3|reading'].examId, 'second-anchor-exam');
    recordResult('连续 A/B 锚点写入仅保留最新完整快照', readPersistedBrowse().listAnchors);
}

async function testFailedPreferenceWriteDoesNotReplaceCommittedCache() {
    const { window } = createHarness();
    await window.flushBrowsePreferenceWrites();
    assert.strictEqual(window.getBrowseViewPreferences().autoScrollEnabled, true);

    window.failNextBrowsePreferenceWrite();
    const preview = window.saveBrowseViewPreferences({ autoScrollEnabled: false });
    assert.strictEqual(preview.autoScrollEnabled, false, 'UI preview may reflect the requested value');
    await window.flushBrowsePreferenceWrites();
    assert.strictEqual(window.getBrowseViewPreferences().autoScrollEnabled, true, 'failed commit must not become the cached fact');
    recordResult('偏好提交失败不会污染已提交缓存', { autoScrollEnabled: true });
}

async function testFirstReadCanAwaitPersistedPreferences() {
    let releaseRead;
    const browseReadGate = new Promise((resolve) => { releaseRead = resolve; });
    const { window } = createHarness({
        initialBrowse: {
            autoScrollEnabled: false,
            lastFilter: { category: 'P2', type: 'reading' },
            listAnchors: {
                'P2|reading': { examId: 'saved-reading', title: 'Saved Reading', timestamp: 1 }
            }
        },
        browseReadGate
    });

    assert.strictEqual(
        window.getBrowseViewPreferences().autoScrollEnabled,
        true,
        '同步兼容读取在 hydration 前仍可返回默认值'
    );
    let settled = false;
    const ready = window.whenBrowseViewPreferencesReady().then((preferences) => {
        settled = true;
        return preferences;
    });
    await Promise.resolve();
    assert.strictEqual(settled, false, '首次 UI 读取必须等待 AppData hydration');
    releaseRead();
    const hydrated = await ready;
    assert.strictEqual(hydrated.autoScrollEnabled, false, 'hydration 后必须返回持久化开关');
    assert.deepStrictEqual(
        structuredClone(hydrated.lastFilter),
        { category: 'P2', type: 'reading' },
        '首次筛选恢复必须使用持久化值'
    );
    assert.strictEqual(hydrated.listAnchors['P2|reading'].examId, 'saved-reading');
    recordResult('首次浏览状态等待 AppData hydration', hydrated);
}

async function testQueuedPartialWriteHydratesLateAppData() {
    const { window, readPersistedBrowse } = createHarness({
        initialBrowse: {
            sortMode: 'difficulty-desc',
            learningState: 'completed'
        },
        deferAppData: true
    });
    window.getBrowseViewPreferences();
    await Promise.resolve();
    window.enableAppData();
    window.saveBrowseViewPreferences({ learningState: 'all' });
    await window.flushBrowsePreferenceWrites();
    const persisted = readPersistedBrowse();
    assert.strictEqual(persisted.learningState, 'all');
    assert.strictEqual(
        persisted.sortMode,
        'difficulty-desc',
        'a queued partial write must hydrate storage before replacing the default preview'
    );
    recordResult('浏览偏好队列写入前完成延迟 hydration', persisted);
}

async function testPartialWritePreservesInterveningPreferenceCommit() {
    const writeStarted = deferred();
    const releaseWrite = deferred();
    let writes = 0;
    const { window, readPersistedBrowse, commitBrowsePatch } = createHarness({
        initialBrowse: { sortMode: 'default', learningState: 'all', readingFavorites: {} },
        browseWriteHook: async () => {
            if (++writes === 1) {
                writeStarted.resolve();
                await releaseWrite.promise;
            }
        }
    });
    await window.whenBrowseViewPreferencesReady();
    window.saveBrowseViewPreferences({ scrollPositions: { 'P1|reading': 120 } });
    await writeStarted.promise;

    // An earlier AppData mutation can commit after the scroll writer has
    // prepared its patch, but before that patch reaches the serialized store.
    const favoriteKey = JSON.stringify(['browse-a', 'reading', 'p1']);
    commitBrowsePatch({
        sortMode: 'difficulty-desc',
        learningState: 'completed',
        favoritesOnly: true,
        readingFavorites: { [favoriteKey]: true }
    });
    releaseWrite.resolve();
    await window.flushBrowsePreferenceWrites();
    const persisted = readPersistedBrowse();
    assert.strictEqual(persisted.sortMode, 'difficulty-desc', 'a scroll write must not replay stale sorting');
    assert.strictEqual(persisted.learningState, 'completed');
    assert.strictEqual(persisted.favoritesOnly, true);
    assert.deepStrictEqual(persisted.readingFavorites, { [favoriteKey]: true });
    assert.strictEqual(persisted.scrollPositions['P1|reading'], 120);

    window.saveBrowseViewPreferences({ learningState: 'all', favoritesOnly: false });
    await window.flushBrowsePreferenceWrites();
    assert.strictEqual(readPersistedBrowse().sortMode, 'difficulty-desc', 'resetting filters preserves the committed sort');
    assert.deepStrictEqual(readPersistedBrowse().readingFavorites, { [favoriteKey]: true });
    recordResult('Partial preference writes preserve intervening sort and favorite commits', readPersistedBrowse());
}

async function testUnchangedNavigationSkipsWritesButRepairsExternalChanges() {
    let writes = 0;
    const { window, commitBrowsePatch, readPersistedBrowse } = createHarness({
        browseWriteHook: async () => { writes += 1; }
    });
    const anchors = { 'P1|reading': { examId: 'p1', timestamp: 1800000000000 } };
    window.commitBrowseAnchorUpdates(anchors, { practiceProjectionGeneration: 1 });
    window.saveBrowseViewPreferences({ scrollPositions: { 'P1|reading': 0 } });
    await window.flushBrowsePreferenceWrites();
    assert.strictEqual(writes, 2);
    window.commitBrowseAnchorUpdates(anchors, { practiceProjectionGeneration: 2 });
    window.saveBrowseViewPreferences({ scrollPositions: { 'P1|reading': 0 } });
    await window.flushBrowsePreferenceWrites();
    assert.strictEqual(writes, 2, 'unchanged navigation must not rewrite preferences or the operation journal');
    assert.strictEqual(window.getBrowseAnchorProjectionState().persistence, 'persisted');

    commitBrowsePatch({ listAnchors: {}, scrollPositions: { 'P2|reading': 50 } });
    window.commitBrowseAnchorUpdates(anchors, { practiceProjectionGeneration: 3 });
    window.saveBrowseViewPreferences({ scrollPositions: { 'P1|reading': 0 } });
    await window.flushBrowsePreferenceWrites();
    assert.strictEqual(writes, 4, 'external changes must be compared against durable values, not the old projection');
    assert.strictEqual(readPersistedBrowse().listAnchors['P1|reading'].examId, 'p1');
    assert.deepStrictEqual(readPersistedBrowse().scrollPositions, { 'P2|reading': 50, 'P1|reading': 0 });
    recordResult('Unchanged navigation skips writes and external changes remain visible', { writes });
}

async function testArticleTitlesDoNotBecomeAnchorCategories() {
    const { window } = createHarness();
    const exams = [{ id: 'p1', title: 'A shared title', category: 'P1', type: 'reading' },
        { id: 'p2', title: 'Second article', category: 'P2', type: 'reading' }];
    const rows = Array.from({ length: 1000 }, (_, i) => ({ id: `r${i}`, examId: i % 2 ? 'p1' : 'p2',
        title: `Article ${i}`, type: 'reading', timestamp: 1800000000000 + i }));
    const anchors = window.prepareBrowseAnchorUpdates(rows, exams);
    assert.deepStrictEqual(Object.keys(anchors).sort(), ['P1|reading', 'P2|reading']);
    assert.strictEqual(anchors['P1|reading'].title, 'Article 999');
    const unknown = window.resolveRecordExamInfo({ title: 'Unlisted article', type: 'reading' }, []);
    assert.strictEqual(unknown.category, 'all');
    assert.strictEqual(window.resolveRecordExamInfo({ title: 'P10 article', type: 'reading' }, []).category, 'all');
    assert.strictEqual(window.resolveRecordExamInfo({ title: 'Old Part 3 article', type: 'reading' }, []).category, 'P3');
    assert.strictEqual(window.resolveRecordExamInfo({ title: 'A shared title', type: 'reading' }, exams).category, 'P1');
    const explicit = window.resolveRecordExamInfo({ title: 'Unlisted article', category: 'Custom', type: 'reading' }, []);
    assert.strictEqual(explicit.category, 'Custom');
    const custom = window.resolveRecordExamInfo({ examId: 'custom', title: 'Article', type: 'reading' },
        [{ id: 'custom', category: 'Custom', type: 'reading' }]);
    assert.strictEqual(custom.category, 'Custom');
    recordResult('Article titles never create unbounded preference categories', Object.keys(anchors));
}

async function main() {
    try {
        await testRecordMetadataBuildsAnchorWithoutCurrentExamIndex();
        await testExplicitMetadataOutranksCurrentExamIndex();
        await testLatestTimestampWinsPerFilter();
        await testDelayedAnchorProjectionPublishesBeforePersistence();
        await testRejectedAnchorPersistenceRetainsCurrentProjection();
        await testConsecutiveAnchorSnapshotsReplacePendingPredecessor();
        await testFailedPreferenceWriteDoesNotReplaceCommittedCache();
        await testFirstReadCanAwaitPersistedPreferences();
        await testQueuedPartialWriteHydratesLateAppData();
        await testPartialWritePreservesInterveningPreferenceCommit();
        await testUnchangedNavigationSkipsWritesButRepairsExternalChanges();
        await testArticleTitlesDoNotBecomeAnchorCategories();
        console.log(JSON.stringify({
            status: 'pass',
            detail: `${results.length}/${results.length} 测试通过`,
            passed: results.length,
            total: results.length,
            results
        }, null, 2));
    } catch (error) {
        console.log(JSON.stringify({
            status: 'fail',
            detail: error.message,
            results,
            stack: error.stack
        }, null, 2));
        process.exit(1);
    }
}

await main();
