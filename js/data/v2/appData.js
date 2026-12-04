(function installAppData(global) {
    'use strict';

    const internals = global.__AppDataV2Internals;
    if (!internals || typeof internals.DataKernel !== 'function') {
        throw new Error('AppData v2 requires DataKernel');
    }
    const {
        DataKernel,
        AppDataError,
        catalog,
        clone,
        randomId,
        nowIso,
        checksum,
        canonicalizeJson: kernelCanonicalizeJson,
        validateEntityRow: kernelValidateEntityRow
    } = internals;
    const kernel = new DataKernel();
    const importPlans = new Map();
    const VOCAB_STUDY_SESSIONS_KEY = 'vocab.studySessions';
    const VOCAB_REVIEW_FIELDS = new Set(['easeFactor', 'interval', 'repetitions', 'intraCycles', 'correctCount', 'lastReviewed', 'nextReview', 'box']);
    const RECOVERY_KEYS = Object.freeze({
        activeSession: 'recovery.activeSessions',
        draft: 'recovery.drafts',
        readingTiming: 'recovery.readingTiming',
        interrupted: 'recovery.interrupted',
        rejectedCompletion: 'recovery.rejectedCompletions'
    });
    const PREFERENCE_FIELDS = Object.freeze({
        theme: 'theme', browse: 'browse', timer: 'timer', suite: 'suite', candidateCode: 'candidateCode',
        resourceBasePrefix: 'resourceBasePrefix', onboarding: 'onboarding', readingDisplay: 'readingDisplay',
        threeBackground: 'threeBackground', themePortal: 'themePortal', practiceWidget: 'practiceWidget',
        practiceDashboard: 'practiceDashboard', vocabShortcuts: 'vocabShortcuts',
        consent: 'consent', logConfig: 'logConfig'
    });
    const PRACTICE_ENTITY_STORES = Object.freeze(['practiceSummaries', 'practiceDetails', 'practiceAnnotations']);
    const READING_LEGACY_KEYS = Object.freeze({
        'vocab.readingVocabWords': 'ielts_reading_vocab_words_v1',
        'vocab.readingBookshelfExams': 'ielts_reading_bookshelf_exams_v1'
    });

    function asObject(value) { return value && typeof value === 'object' && !Array.isArray(value) ? value : {}; }
    function asArray(value) { return Array.isArray(value) ? value : []; }
    function normalizePhoneticValue(value) {
        if (typeof value !== 'string') return '';
        return value.trim().replace(/^\/+|\/+$/g, '').trim();
    }
    function idOf(value, fields) {
        for (const field of fields) {
            if (value && value[field] !== undefined && value[field] !== null && value[field] !== '') return String(value[field]);
        }
        return '';
    }

    function preserveProgressPhonetics(incomingWords, existingWords) {
        const existingById = new Map();
        const existingByWord = new Map();
        asArray(existingWords).forEach((rawWord) => {
            const word = asObject(rawWord);
            const phonetic = normalizePhoneticValue(word.phonetic);
            if (!phonetic) return;
            const id = typeof word.id === 'string' ? word.id.trim() : '';
            const identity = String(word.word || '').trim().toLowerCase();
            if (id && !existingById.has(id)) existingById.set(id, phonetic);
            if (identity && !existingByWord.has(identity)) existingByWord.set(identity, phonetic);
        });
        return asArray(incomingWords).map((rawWord) => {
            if (!rawWord || typeof rawWord !== 'object' || Array.isArray(rawWord)) return clone(rawWord);
            const word = clone(rawWord);
            const incomingPhonetic = normalizePhoneticValue(word.phonetic);
            if (incomingPhonetic) {
                word.phonetic = incomingPhonetic;
                return word;
            }
            delete word.phonetic;
            const id = typeof word.id === 'string' ? word.id.trim() : '';
            const identity = String(word.word || '').trim().toLowerCase();
            const preserved = (id && existingById.get(id)) || (identity && existingByWord.get(identity)) || '';
            if (preserved) word.phonetic = preserved;
            return word;
        });
    }

    function importedLibraryId(value, options = {}) {
        const id = value === null || value === undefined ? '' : String(value).trim();
        if (!id && options.nullable) return null;
        if (!id) throw new AppDataError('VALIDATION', 'Imported library configuration id is required');
        if (/^exam_index(?:_|$)/.test(id)) {
            throw new AppDataError('VALIDATION', 'Unsupported library configuration id');
        }
        return id;
    }
    function assertObject(value, message) {
        if (!value || typeof value !== 'object' || Array.isArray(value)) throw new AppDataError('VALIDATION', message);
    }
    function assertArray(value, message) {
        if (!Array.isArray(value)) throw new AppDataError('VALIDATION', message);
    }
    function jsonValue(value, label = 'value') {
        try {
            const serialized = JSON.stringify(value, (_key, current) => {
                if (typeof current === 'bigint') return String(current);
                if (typeof current === 'number' && !Number.isFinite(current)) return null;
                return current;
            });
            if (serialized === undefined) return null;
            return JSON.parse(serialized);
        } catch (error) {
            throw new AppDataError('VALIDATION', `${label} must be JSON-serializable`, { cause: error && error.message });
        }
    }
    function mutationOptions(command, prefix, semanticPayload, extra = {}) {
        const source = asObject(command);
        const payload = jsonValue(semanticPayload, `${prefix} payload`);
        const intent = { command: prefix, payload };
        if (Object.prototype.hasOwnProperty.call(source, 'expectedRevision')) {
            intent.expectedRevision = source.expectedRevision;
        }
        return Object.assign({}, extra, {
            operationId: source.operationId ? String(source.operationId) : randomId(prefix),
            intent
        });
    }
    function optionsMutationOptions(options, prefix, semanticPayload, extra = {}) {
        return mutationOptions(asObject(options), prefix, semanticPayload, extra);
    }
    function deterministicEntityId(prefix, operation) {
        return `${prefix}_${checksum({ operationId: String(operation) }).replace(/[^a-z0-9]+/gi, '')}`;
    }
    function normalizeAccuracyRatio(value, label = 'accuracy') {
        if (value === undefined || value === null || value === '') return null;
        const numeric = Number(value);
        if (!Number.isFinite(numeric) || numeric < 0 || numeric > 100) {
            throw new AppDataError('VALIDATION', `${label} must be between 0 and 100`);
        }
        return numeric > 1 ? numeric / 100 : numeric;
    }
    function defaultStats() {
        return {
            totalPractices: 0, totalQuestions: 0, correctAnswers: 0, averageAccuracy: 0,
            reading: { practices: 0, questions: 0, correct: 0, accuracy: 0 },
            listening: { practices: 0, questions: 0, correct: 0, accuracy: 0 },
            lastUpdated: nowIso()
        };
    }

    function firstNonNegative(...values) {
        for (const value of values) {
            let candidate = value;
            if (typeof candidate === 'string') {
                candidate = candidate.trim();
                if (!candidate) continue;
            } else if (typeof candidate !== 'number') {
                continue;
            }
            const numeric = Number(candidate);
            if (Number.isFinite(numeric) && numeric >= 0) return numeric;
        }
        return null;
    }

    function normalizePracticeScore(record) {
        const scoreInfo = asObject(record.scoreInfo);
        const legacyScoreInfo = asObject(asObject(record.realData).scoreInfo);
        const overloadedAnswers = record.correctAnswers;
        if (overloadedAnswers && typeof overloadedAnswers === 'object') {
            record.correctAnswerMap = Object.assign(
                {},
                clone(asObject(overloadedAnswers)),
                clone(asObject(record.correctAnswerMap))
            );
        }
        const correct = firstNonNegative(
            overloadedAnswers,
            record.correctAnswersCount,
            scoreInfo.correctAnswers,
            scoreInfo.correct,
            legacyScoreInfo.correctAnswers,
            legacyScoreInfo.correct
        );
        if (correct !== null) record.correctAnswers = correct;
        else if (overloadedAnswers && typeof overloadedAnswers === 'object') record.correctAnswers = 0;
        const total = firstNonNegative(
            record.totalQuestions,
            record.questionCount,
            scoreInfo.totalQuestions,
            scoreInfo.total,
            legacyScoreInfo.totalQuestions,
            legacyScoreInfo.total
        );
        if (total !== null) record.totalQuestions = total;
    }

    function mergeAnswers(target, source) {
        if (Array.isArray(source)) {
            source.forEach((item, index) => {
                if (!item || typeof item !== 'object') return;
                const questionId = idOf(item, ['questionId', 'questionNumber', 'id', 'number']) || String(index + 1);
                const answer = item.answer ?? item.value ?? item.userAnswer ?? item.selectedAnswer;
                if (answer !== undefined) target[questionId] = clone(answer);
            });
            return;
        }
        for (const [questionId, answer] of Object.entries(asObject(source))) {
            target[String(questionId)] = clone(answer);
        }
    }

    function normalizePracticeAnswers(record) {
        const answers = {};
        const raw = asObject(record.rawData);
        const rawReal = asObject(raw.realData);
        const real = asObject(record.realData);
        for (const source of [
            rawReal.answerMap, rawReal.answerList, rawReal.answers,
            raw.answerMap, raw.answerList, raw.answers,
            real.answerMap, real.answerList, real.answers,
            record.answerMap, record.answerList, record.answers
        ]) mergeAnswers(answers, source);
        if (Object.keys(answers).length) record.answers = answers;
    }

    function questionTypeErrorCounts(source) {
        const counts = {};
        const add = (type, count = 1) => {
            const key = String(type || '').trim();
            if (key && count > 0) counts[key] = (counts[key] || 0) + count;
        };
        for (const [type, value] of Object.entries(asObject(source && source.questionTypePerformance))) {
            const metrics = asObject(value);
            const total = firstNonNegative(metrics.totalQuestions, metrics.total);
            const correct = firstNonNegative(metrics.correctAnswers, metrics.correct);
            if (total !== null && correct !== null) add(type, Math.max(0, total - correct));
        }
        for (const detail of Object.values(asObject(asObject(source && source.scoreInfo).details))) {
            if (detail && detail.isCorrect === false) add(detail.questionType || detail.type);
        }
        return counts;
    }

    function canonicalizeRecord(input) {
        assertObject(input, 'practice record must be an object');
        const record = jsonValue(input, 'practice record');
        record.id = idOf(record, ['id', 'recordId', 'sessionId']) || randomId('record');
        record.sessionId = idOf(record, ['sessionId']) || record.id;
        // Capture grading evidence and submission time before normalization
        // supplies display zeros or bookkeeping timestamps for legacy records.
        record.browseScore = browseScoreFields(record).browseScore;
        record.timestamp = record.timestamp || record.completedAt || record.date || nowIso();
        record.completedAt = record.completedAt || record.timestamp;
        record.type = record.type || record.examType || (record.metadata && record.metadata.type) || 'practice';
        record.metadata = asObject(record.metadata);
        if (!hasOwn(record.metadata, 'libraryConfigurationId') && hasOwn(record, 'libraryConfigurationId')) {
            record.metadata.libraryConfigurationId = record.libraryConfigurationId;
        }
        if (!record.metadata.examId && record.examId) record.metadata.examId = record.examId;
        if (!record.examId && record.metadata.examId) record.examId = record.metadata.examId;
        normalizePracticeAnswers(record);
        normalizePracticeScore(record);
        for (const field of ['duration', 'totalQuestions', 'correctAnswers', 'accuracy', 'totalScore']) {
            if (record[field] === undefined || record[field] === null || record[field] === '') continue;
            const numeric = Number(record[field]);
            if (!Number.isFinite(numeric) || numeric < 0) throw new AppDataError('VALIDATION', `practice record ${field} must be a non-negative number`);
            record[field] = numeric;
        }
        if (record.accuracy !== undefined) record.accuracy = normalizeAccuracyRatio(record.accuracy, 'practice record accuracy');
        return jsonValue(record, 'canonical practice record');
    }

    function firstSubmissionTime(...values) {
        return values.filter(value => value != null && value !== '')
            .map(value => new Date(value).getTime())
            .find(value => Number.isFinite(value) && value > 0) ?? null;
    }

    function browseScoreFields(source) {
        const score = asObject(source.scoreInfo);
        const realScore = asObject(asObject(source.realData).scoreInfo);
        const rawData = asObject(source.rawData);
        return {
            status: source.status || asObject(source.metadata).status || null,
            graded: source.graded,
            gradable: source.gradable,
            browseScore: hasOwn(source, 'browseScore') ? clone(asObject(source.browseScore)) : {
                earned: firstNonNegative(source.correctAnswers, source.correctAnswersCount, score.correctAnswers, score.correct, realScore.correctAnswers, realScore.correct),
                possible: firstNonNegative(source.totalQuestions, source.questionCount, score.totalQuestions, score.total, realScore.totalQuestions, realScore.total),
                submittedAt: firstSubmissionTime(source.completedAt, source.endTime, source.date, source.timestamp,
                    rawData.completedAt, rawData.endTime, rawData.date, rawData.timestamp)
            }
        };
    }

    // Additive, small analytics snapshot. Never derive a denominator from errors,
    // answers or percentages, and never consult the currently selected library.
    function readingAnalyticsFields(source) {
        if (asObject(source.readingAnalytics).version === 1) return clone(source.readingAnalytics);
        const metadata = asObject(source.metadata);
        const raw = asObject(source.rawData);
        const real = asObject(source.realData);
        const number = (value) => (typeof value === 'number' || (typeof value === 'string' && value.trim()))
            && Number.isFinite(Number(value)) && Number(value) >= 0 ? Number(value) : null;
        const performance = [source, real, raw, asObject(raw.realData)]
            .map(item => asObject(item.questionTypePerformance))
            .find(item => Object.keys(item).length) || {};
        const questionTypes = Object.fromEntries(Object.entries(performance).map(([type, value]) => {
            const metrics = asObject(value);
            return [type, {
                earned: number(metrics.correct ?? metrics.correctAnswers),
                possible: number(metrics.total ?? metrics.totalQuestions)
            }];
        }));
        const category = String(source.category || metadata.category || real.category || raw.category || '').trim().toUpperCase();
        const suite = asObject(source.suite);
        return {
            version: 1,
            category: ['P1', 'P2', 'P3'].includes(category) ? category : null,
            questionTypes,
            isSuite: Boolean(source.suiteMode || source.multiSuite || /-suite$/.test(source.type || '')
                || Object.keys(suite).length || asArray(source.suiteEntries).length || asArray(source.suiteEntrySummaries).length
                || metadata.suiteEntryCount || metadata.suiteCount),
            expectedPassages: number(metadata.suiteEntryCount ?? suite.totalExams),
            parentSessionId: source.suiteSessionId || metadata.suiteSessionId || null
        };
    }

    function lightSuiteEntry(source, fallbackType = null) {
        const entry = asObject(source);
        const rawData = asObject(entry.rawData);
        const scoreInfo = asObject(entry.scoreInfo);
        const realScoreInfo = asObject(asObject(entry.realData).scoreInfo);
        const metadata = Object.assign({}, asObject(entry.metadata));
        for (const candidate of [entry, asObject(rawData.metadata), rawData]) {
            if (!hasOwn(metadata, 'libraryConfigurationId') && hasOwn(candidate, 'libraryConfigurationId')) {
                metadata.libraryConfigurationId = candidate.libraryConfigurationId;
            }
        }
        const totalQuestions = firstNonNegative(entry.totalQuestions, scoreInfo.totalQuestions, scoreInfo.total, realScoreInfo.totalQuestions, realScoreInfo.total) ?? 0;
        const correctAnswers = firstNonNegative(entry.correctAnswers, scoreInfo.correctAnswers, scoreInfo.correct, realScoreInfo.correctAnswers, realScoreInfo.correct) ?? 0;
        const explicitAccuracy = entry.accuracy ?? scoreInfo.accuracy ?? realScoreInfo.accuracy;
        const accuracy = normalizeAccuracyRatio(
            explicitAccuracy === undefined && totalQuestions > 0 ? correctAnswers / totalQuestions : (explicitAccuracy ?? 0),
            'suite entry accuracy'
        ) || 0;
        const percentage = Number(entry.percentage ?? scoreInfo.percentage ?? realScoreInfo.percentage ?? (accuracy * 100)) || 0;
        return jsonValue({
            ...readingTimingSummaryFields(entry),
            ...browseScoreFields(entry),
            readingAnalytics: readingAnalyticsFields(entry),
            id: entry.id || null,
            sessionId: entry.sessionId || null,
            examId: entry.examId || metadata.examId || null,
            title: entry.title || entry.examTitle || metadata.examTitle || metadata.title || '',
            type: entry.type || metadata.type || fallbackType,
            date: entry.date || entry.completedAt || entry.timestamp || null,
            completedAt: entry.completedAt || entry.endTime || rawData.completedAt || rawData.endTime || null,
            metadata: Object.fromEntries(['libraryConfigurationId', 'dataSource', 'source']
                .filter((field) => Object.prototype.hasOwnProperty.call(metadata, field))
                .map((field) => [field, clone(metadata[field])])),
            duration: Number(entry.duration ?? scoreInfo.duration ?? realScoreInfo.duration ?? 0) || 0,
            totalQuestions,
            correctAnswers,
            accuracy,
            percentage,
            questionTypeErrorCounts: questionTypeErrorCounts(entry)
        }, 'suite entry light projection');
    }

    function lightFromCanonical(source) {
        const scoreInfo = asObject(source.scoreInfo);
        const realScoreInfo = asObject(asObject(source.realData).scoreInfo);
        const metadata = asObject(source.metadata);
        const hasOwn = (object, field) => Object.prototype.hasOwnProperty.call(object, field);
        const dataSource = hasOwn(source, 'dataSource')
            ? source.dataSource
            : (hasOwn(metadata, 'dataSource') ? metadata.dataSource : undefined);
        const totalQuestions = Number(source.totalQuestions ?? scoreInfo.totalQuestions ?? scoreInfo.total ?? realScoreInfo.totalQuestions ?? realScoreInfo.total ?? 0) || 0;
        const correctAnswers = Number(source.correctAnswers ?? scoreInfo.correctAnswers ?? scoreInfo.correct ?? realScoreInfo.correctAnswers ?? realScoreInfo.correct ?? 0) || 0;
        const explicitAccuracy = source.accuracy ?? scoreInfo.accuracy ?? realScoreInfo.accuracy;
        const accuracy = normalizeAccuracyRatio(
            explicitAccuracy === undefined && totalQuestions > 0 ? correctAnswers / totalQuestions : (explicitAccuracy ?? 0),
            'practice light accuracy'
        ) || 0;
        return jsonValue({
            ...readingTimingSummaryFields(source),
            ...browseScoreFields(source),
            readingAnalytics: readingAnalyticsFields(source),
            id: source.id,
            sessionId: source.sessionId,
            examId: source.examId || source.metadata.examId || null,
            title: source.title || source.examTitle || (source.metadata && source.metadata.examTitle) || source.metadata.title || '',
            type: source.type,
            mode: source.mode || source.practiceMode || null,
            timestamp: source.timestamp,
            completedAt: source.completedAt,
            date: source.date || source.completedAt || source.timestamp || null,
            startTime: source.startTime || null,
            endTime: source.endTime || null,
            // canonicalizeRecord validates an explicit root duration first.
            // Legacy aliases still need individual validation so a malformed
            // earlier alias cannot mask a later valid value or persist a
            // negative canonical summary.
            duration: firstNonNegative(
                source.duration,
                source.durationSeconds,
                source.duration_seconds,
                source.elapsedSeconds,
                source.elapsed_seconds,
                source.timeSpent,
                source.time_spent,
                scoreInfo.duration,
                scoreInfo.durationSeconds,
                scoreInfo.duration_seconds,
                scoreInfo.elapsedSeconds,
                scoreInfo.elapsed_seconds,
                scoreInfo.timeSpent,
                scoreInfo.time_spent,
                realScoreInfo.duration,
                realScoreInfo.durationSeconds,
                realScoreInfo.duration_seconds,
                realScoreInfo.elapsedSeconds,
                realScoreInfo.elapsed_seconds,
                realScoreInfo.timeSpent,
                realScoreInfo.time_spent
            ) ?? 0,
            totalQuestions,
            correctAnswers,
            accuracy,
            percentage: Number(source.percentage ?? scoreInfo.percentage ?? realScoreInfo.percentage ?? (accuracy * 100)) || 0,
            score: source.score ?? scoreInfo.score ?? realScoreInfo.score ?? null,
            questionTypeErrorCounts: questionTypeErrorCounts(source),
            // 缺失时必须留空而不是写 null：消费方按 `dataSource === 'real' || === undefined`
            // 过滤记录（js/main.js updatePracticeView），null 两者都不匹配会让记录整条消失。
            // jsonValue 走 JSON.stringify，undefined 字段会被丢弃，读取时即为 undefined。
            dataSource,
            // Summaries are list indexes.  Keep only the metadata needed to filter, show a
            // source label, or locate the originating library; details stay in their entity.
            metadata: Object.fromEntries([
                // `source` must stay: PracticeRecordSource uses metadata.source demo markers
                // (e.g. onboarding-demo) so light/stats/achievements stay consistent with full.
                'examId', 'examTitle', 'title', 'type', 'category', 'frequency',
                'dataSource', 'source', 'libraryConfigurationId'
            ].filter((field) => hasOwn(metadata, field)).map((field) => [field, clone(metadata[field])])),
            suite: source.suite == null ? null : clone(asObject(source.suite)),
            suiteEntrySummaries: asArray(hasOwn(source, 'suiteEntries') ? source.suiteEntries : source.suiteEntrySummaries).map((entry) => lightSuiteEntry(
                entry,
                String(source.type || '').replace(/-suite$/, '') || null
            ))
        }, 'practice light projection');
    }

    function projectLight(record) {
        if (!record) return null;
        return lightFromCanonical(canonicalizeRecord(record));
    }

    function needsBrowseScoreUpgrade(summary) {
        return !hasOwn(summary, 'browseScore')
            || asObject(summary.readingAnalytics).version !== 1
            || asArray(summary.suiteEntrySummaries).some(entry => !hasOwn(entry, 'browseScore')
                || asObject(entry.readingAnalytics).version !== 1);
    }

    function legacyBrowseScoreFields(summary, detail) {
        const source = Object.assign({}, summary, asObject(detail));
        if (!hasOwn(source, 'browseScore')) {
            const evidence = browseScoreFields(asObject(detail)).browseScore;
            const score = browseScoreFields(source).browseScore;
            // Older summaries supplied a display zero even when no score existed.
            // A positive saved count is evidence; zero needs corroborating detail.
            // Root-only legacy zeros cannot be distinguished from missing scores.
            const saved = firstNonNegative(summary.correctAnswers);
            source.browseScore = Object.assign({}, score, {
                earned: saved > 0 || (saved === 0 && evidence.earned !== null)
                    ? saved : evidence.earned,
                // The old normalizer copied timestamp (possibly import time) to
                // completedAt, then completedAt to date. Distinct values remain
                // authored evidence; endTime was never synthesized. Prefer these
                // before falling back to the potentially generated aliases.
                submittedAt: firstSubmissionTime(
                    source.completedAt !== source.timestamp ? source.completedAt : null,
                    source.endTime,
                    source.date !== source.completedAt ? source.date : null,
                    score.submittedAt
                )
            });
        }
        return browseScoreFields(source);
    }

    function upgradeBrowseSummary(summary, detail) {
        if (!needsBrowseScoreUpgrade(summary)) return summary;
        const entries = asArray(asObject(detail).suiteEntries);
        return Object.assign({}, summary, legacyBrowseScoreFields(summary, detail), {
            readingAnalytics: readingAnalyticsFields(Object.assign({}, summary, asObject(detail))),
            suiteEntrySummaries: entries.length
                ? entries.map(entry => lightSuiteEntry(entry, String(summary.type || '').replace(/-suite$/, '')))
                : asArray(summary.suiteEntrySummaries).map(entry => Object.assign({}, entry,
                    legacyBrowseScoreFields(entry, null), { readingAnalytics: readingAnalyticsFields(entry) }))
        });
    }

    // Derived only: authoritative summaries are still read on every request.
    // Durable epochs also invalidate this cache after cross-tab writes even if
    // a BroadcastChannel notification was delayed or unavailable.
    let browseUpgradeCache = new Map();
    let browseUpgradeEpoch = null;
    async function resolveBrowseSummaries(summaries) {
        const legacyIds = summaries.filter(needsBrowseScoreUpgrade).map(practiceLayerId);
        if (!legacyIds.length) return summaries;
        const epochs = typeof kernel.getEntityRevisionEpochs === 'function'
            ? await kernel.getEntityRevisionEpochs() : null;
        const epoch = epochs ? JSON.stringify([epochs.practiceSummaries, epochs.practiceDetails]) : null;
        if (epoch === null || epoch !== browseUpgradeEpoch) {
            browseUpgradeCache = new Map();
            browseUpgradeEpoch = epoch;
        }
        const cache = browseUpgradeCache;
        const signatures = new Map(summaries.filter(needsBrowseScoreUpgrade).map(row => [practiceLayerId(row), checksum(row)]));
        const missingIds = legacyIds.filter(id => !cache.has(id) || cache.get(id).signature !== signatures.get(id));
        // Read matching summaries and details together so an intervening restore
        // or replacement cannot mix grading evidence from different revisions.
        // Modern light reads remain summary-only; annotations are never loaded.
        const snapshot = missingIds.length
            ? await kernel.readPracticeSnapshot(missingIds, { stores: ['practiceSummaries', 'practiceDetails'] }) : {};
        const current = new Map(asArray(snapshot.practiceSummaries).map(row => [practiceLayerId(row), row]));
        const details = new Map(asArray(snapshot.practiceDetails).map(row => [practiceLayerId(row), row]));
        const result = summaries.map(summary => {
            if (!needsBrowseScoreUpgrade(summary)) return summary;
            const id = practiceLayerId(summary);
            // Include the summary bytes so a request whose initial read crossed
            // a commit cannot associate an old summary with a newer epoch.
            const signature = signatures.get(id);
            const cached = cache.get(id);
            if (cached && cached.signature === signature) return clone(cached.value);
            return current.has(id) ? upgradeBrowseSummary(current.get(id), details.get(id)) : null;
        }).filter(Boolean);
        if (epoch !== null && missingIds.length) {
            const after = await kernel.getEntityRevisionEpochs();
            if (JSON.stringify([after.practiceSummaries, after.practiceDetails]) === epoch) {
                for (const row of result) {
                    const id = practiceLayerId(row);
                    if (current.has(id)) cache.set(id, { signature: checksum(current.get(id)), value: clone(row) });
                }
            }
        }
        return result;
    }

    function firstNonEmpty(...values) {
        let first;
        for (const value of values) {
            if (value === undefined || value === null) continue;
            if (first === undefined) first = value;
            if (Array.isArray(value) && value.length) return clone(value);
            if (typeof value === 'object' && !Array.isArray(value) && Object.keys(value).length) return clone(value);
            if (typeof value !== 'object') return clone(value);
        }
        return first === undefined ? {} : clone(first);
    }

    const SUMMARY_FIELDS = new Set(['browseScore', 'id', 'sessionId', 'examId', 'title', 'type', 'mode', 'timestamp', 'completedAt', 'date', 'startTime', 'endTime', 'duration', 'totalQuestions', 'correctAnswers', 'accuracy', 'percentage', 'score', 'questionTypeErrorCounts', 'dataSource', 'metadata', 'suite', 'suiteEntrySummaries', 'readingAnalytics', 'readingTimingSummary']);
    const ANNOTATION_FIELDS = new Set(['markedQuestions', 'highlights', 'notes', 'noteOutlines', 'noteText', 'scrollY', 'interactions', 'annotations']);

    function withoutRawData(value) {
        if (Array.isArray(value)) return value.map(withoutRawData);
        if (!value || typeof value !== 'object') return clone(value);
        const clean = {};
        for (const [key, item] of Object.entries(value)) {
            if (key !== 'realData' && key !== 'rawData') clean[key] = withoutRawData(item);
        }
        return clean;
    }

    function readingTimingSummaryFields(source) {
        const timing = global.ReadingTiming?.extract(source);
        const summary = timing ? global.ReadingTiming.summary(timing) : source.readingTimingSummary;
        return summary?.version === 1 ? { readingTimingSummary: clone(summary) } : {};
    }

    function splitPracticeRecord(input) {
        const source = canonicalizeRecord(input);
        const summary = lightFromCanonical(source);
        const detail = { recordId: source.id };
        const annotations = { recordId: source.id };
        for (const [key, value] of Object.entries(source)) {
            if (key === 'realData' || key === 'rawData' || key === 'answerMap' || key === 'answerList' || key === 'reviewState' || SUMMARY_FIELDS.has(key)) continue;
            if (ANNOTATION_FIELDS.has(key)) annotations[key] = withoutRawData(value);
            else if (key === 'suiteEntries') detail.suiteEntries = asArray(value).map((entry) => {
                const next = Object.assign({}, asObject(entry));
                const rawReplay = asObject(next.rawData);
                const replaySource = Object.assign({}, asObject(rawReplay.realData), rawReplay, asObject(next.realData));
                for (const replayKey of [
                    'answers', 'correctAnswerMap', 'answerComparison', 'answerDetails', 'scoreInfo', 'questionTypePerformance', 'readingTiming',
                    'startTime', 'startedAt', 'endTime', 'completedAt', 'timestamp', 'date',
                    'duration', 'durationSeconds', 'duration_seconds', 'elapsedSeconds', 'elapsed_seconds', 'timeSpent', 'time_spent'
                ]) {
                    if (!hasOwn(next, replayKey) && hasOwn(replaySource, replayKey)) next[replayKey] = clone(replaySource[replayKey]);
                }
                const annotation = {};
                for (const annotationKey of ANNOTATION_FIELDS) {
                    if (hasOwn(next, annotationKey)) { annotation[annotationKey] = next[annotationKey]; delete next[annotationKey]; }
                    if (next.realData && hasOwn(next.realData, annotationKey)) delete next.realData[annotationKey];
                    if (next.rawData && hasOwn(next.rawData, annotationKey)) delete next.rawData[annotationKey];
                }
                // Practice facts and annotations never carry scheduling state.
                delete next.reviewState;
                if (next.realData) delete next.realData.reviewState;
                if (next.rawData) delete next.rawData.reviewState;
                delete next.realData; delete next.rawData;
                if (Object.keys(annotation).length) {
                    if (!annotations.suiteEntries) annotations.suiteEntries = {};
                    annotations.suiteEntries[String(next.examId || asObject(next.metadata).examId || next.id || Object.keys(annotations.suiteEntries).length)] = annotation;
                }
                return withoutRawData(next);
            });
            else detail[key] = withoutRawData(value);
        }
        // Accept the old mirror only as an input normalization boundary; it is never persisted.
        const realData = asObject(source.realData); const rawData = asObject(source.rawData);
        for (const key of ['answers', 'correctAnswerMap', 'answerComparison', 'answerDetails', 'scoreInfo', 'questionTypePerformance', 'readingTiming']) {
            if (!hasOwn(detail, key)) detail[key] = firstNonEmpty(source[key], realData[key], rawData[key]);
        }
        for (const key of ANNOTATION_FIELDS) {
            if (hasOwn(annotations, key)) continue;
            if (hasOwn(realData, key)) annotations[key] = withoutRawData(realData[key]);
            else if (hasOwn(rawData, key)) annotations[key] = withoutRawData(rawData[key]);
        }
        return { summary: jsonValue(summary, 'practice summary'), detail: jsonValue(detail, 'practice detail'), annotations: jsonValue(annotations, 'practice annotations') };
    }

    function joinPracticeRecord(summary, detail, annotations, projection = 'full') {
        if (!summary) return null;
        const mode = String(projection || 'full').toLowerCase();
        const light = clone(summary);
        if (mode === 'light' || mode === 'summary') return light;
        const joined = Object.assign({}, light, clone(asObject(detail)));
        delete joined.recordId;
        if (mode === 'detail' || mode === 'medium') return jsonValue(joined, 'practice detail projection');
        const annotationData = asObject(annotations);
        for (const [key, value] of Object.entries(annotationData)) if (key !== 'recordId' && key !== 'suiteEntries' && key !== 'reviewState') joined[key] = clone(value);
        if (Array.isArray(joined.suiteEntries)) {
            const suiteAnnotations = asObject(annotationData.suiteEntries);
            joined.suiteEntries = joined.suiteEntries.map((entry) => Object.assign({}, entry, clone(suiteAnnotations[String(entry.examId || asObject(entry.metadata).examId || entry.id)] || {})));
        }
        return jsonValue(joined, 'practice full projection');
    }

    // A retired catalog ID names the same passage as its canonical entry.
    // Stored records keep what was saved; reads present the current ID.
    function withCurrentExamIds(record) {
        const resolve = global.resolveReadingExamId;
        if (!record || typeof record !== 'object' || typeof resolve !== 'function') return record;
        const renamed = (item) => {
            if (!item || typeof item !== 'object') return item;
            const metadata = asObject(item.metadata);
            const examId = item.examId ? resolve(item.examId) : item.examId;
            const metadataExamId = metadata.examId ? resolve(metadata.examId) : metadata.examId;
            if (examId === item.examId && metadataExamId === metadata.examId) return item;
            const next = Object.assign({}, item, { examId });
            if (hasOwn(item, 'metadata')) next.metadata = Object.assign({}, metadata, { examId: metadataExamId });
            return next;
        };
        let result = renamed(record);
        for (const field of ['suiteEntries', 'suiteEntrySummaries']) {
            if (!Array.isArray(record[field])) continue;
            const entries = record[field].map(renamed);
            if (entries.some((entry, index) => entry !== record[field][index])) {
                if (result === record) result = Object.assign({}, record);
                result[field] = entries;
            }
        }
        return result;
    }

    function projectDetail(record) {
        const { summary, detail } = splitPracticeRecord(record);
        return joinPracticeRecord(summary, detail, null, 'detail');
    }

    // “什么算真实练习记录”只有一份定义（js/data/practiceRecordSource.js）。
    // 这里必须硬性依赖而不是本地兜底：曾经投影器与 js/main.js 各写一套判定，
    // 导致演示/种子记录在列表里看不见却计入统计与成就。缺失即启动失败，
    // 让漏配 bundle 在开发期就暴露，而不是运行时静默退回旧语义。
    const practiceRecordSource = global.PracticeRecordSource;
    if (!practiceRecordSource || typeof practiceRecordSource.isRealPracticeRecord !== 'function') {
        throw new Error('AppData v2 requires PracticeRecordSource (js/data/practiceRecordSource.js)');
    }
    const isRealPracticeRecord = practiceRecordSource.isRealPracticeRecord;
    const practiceReviewScheduler = global.PracticeReviewScheduler;
    if (!practiceReviewScheduler
        || typeof practiceReviewScheduler.createInitialState !== 'function'
        || typeof practiceReviewScheduler.scheduleOutcome !== 'function') {
        throw new Error('AppData v2 requires PracticeReviewScheduler (js/core/practiceReviewScheduler.js)');
    }

    function computeStats(records) {
        const stats = defaultStats();
        for (const record of asArray(records).filter(isRealPracticeRecord)) {
            const summary = projectLight(record);
            const type = String(summary.type || '').toLowerCase();
            const target = type.includes('listen') ? stats.listening : stats.reading;
            stats.totalPractices += 1;
            stats.totalQuestions += summary.totalQuestions;
            stats.correctAnswers += summary.correctAnswers;
            target.practices += 1;
            target.questions += summary.totalQuestions;
            target.correct += summary.correctAnswers;
        }
        stats.averageAccuracy = stats.totalQuestions ? (stats.correctAnswers / stats.totalQuestions) * 100 : 0;
        for (const target of [stats.reading, stats.listening]) target.accuracy = target.questions ? (target.correct / target.questions) * 100 : 0;
        stats.lastUpdated = nowIso();
        return stats;
    }

    function validIso(value) {
        if (value === null || value === undefined || value === '') return null;
        const time = new Date(value).getTime();
        return Number.isFinite(time) ? new Date(time).toISOString() : null;
    }

    function practiceType(record) {
        const metadata = asObject(record.metadata);
        const explicitTypes = [record.type, record.examType, record.practiceType,
            metadata.type, metadata.examType, metadata.practiceType];
        for (const value of explicitTypes) {
            const type = String(value || '').trim().toLowerCase().replace(/-suite$/, '');
            if (type === 'reading' || type === 'listening') return type;
        }
        // Legacy records without a recognized type still use their descriptive hints.
        const title = record.title || record.examTitle || metadata.examTitle || metadata.title;
        const hints = [...explicitTypes, record.examId, title, metadata.examId, metadata.title]
            .filter(Boolean).join(' ').toLowerCase();
        if (hints.includes('listen') || hints.includes('audio') || hints.includes('hearing')) return 'listening';
        if (hints.includes('read')) return 'reading';
        return null;
    }

    function reviewReferenceTime(summary) {
        return validIso(summary.completedAt || summary.timestamp || summary.date) || nowIso();
    }

    // 复盘状态不是练习事实：它既不能被一次重新落库覆盖，也不能因为自身损坏而
    // 阻断练习记录保存（那等于用调度元数据换掉用户真实成绩）。非法状态一律按“没有状态”
    // 处理——listReviewQueue 同样会跳过它，用户重新完成一次练习即可重新入队。
    function safeReviewState(value) {
        if (!value) return null;
        try { return practiceReviewScheduler.normalizeState(value); }
        catch (_) { return null; }
    }

    function reviewWrongCount(summary) {
        const total = Number(summary && summary.totalQuestions);
        const correct = Number(summary && summary.correctAnswers);
        if (!Number.isFinite(total) || !Number.isFinite(correct)) return 0;
        return Math.max(0, total - correct);
    }

    const REVIEW_PLANS_KEY = 'practice.reviewPlans';

    function normalizeReviewLibraryConfigurationId(value) {
        const id = value === null || value === undefined ? '' : String(value).trim();
        return id || null;
    }

    function articleReviewPlanId(libraryConfigurationId, examId) {
        const libraryId = normalizeReviewLibraryConfigurationId(libraryConfigurationId) || '';
        return 'article:' + encodeURIComponent(libraryId) + ':' + encodeURIComponent(String(examId || '').trim());
    }

    function reviewTaskId(plan) {
        return 'article:' + encodeURIComponent(plan.id);
    }

    // Practice Review ships with article plans only. Ignore pre-release formats;
    // queue reads never scan history or create/migrate a scheduling document.
    function currentReviewPlans(value) {
        return asArray(value).filter(plan => plan && plan.unit === 'article'
            && hasOwn(plan, 'libraryConfigurationId')
            && plan.libraryConfigurationId === normalizeReviewLibraryConfigurationId(plan.libraryConfigurationId)
            && typeof plan.examId === 'string' && plan.examId.trim() === plan.examId && plan.examId
            && plan.id === articleReviewPlanId(plan.libraryConfigurationId, plan.examId)
            && typeof plan.recordId === 'string' && plan.recordId
            && (plan.entryIndex === null || (Number.isInteger(plan.entryIndex) && plan.entryIndex >= 0))
            && plan.summary && typeof plan.latestCompletedAt === 'string'
            && plan.latestCompletedAt === validIso(plan.latestCompletedAt) && safeReviewState(plan.reviewState));
    }

    async function readReviewPlans() {
        const current = await kernel.read(REVIEW_PLANS_KEY, { withMeta: true });
        return Object.assign({}, current, { data: currentReviewPlans(current.data) });
    }

    async function reviewPlanChange(layers, source, existing, foldedChildIds = []) {
        const current = await readReviewPlans();
        const plans = asArray(current.data).map(clone);
        const summary = layers.summary;
        // An annotation resave of the same historical record is not a new attempt.
        const isNew = !(existing && existing.summary && existing.summary.data);
        // Read explicit type aliases before the light projection drops them.
        if (isNew && isRealPracticeRecord(summary) && practiceType(source) === 'reading') {
            const entries = asArray(source.suiteEntries);
            const candidates = entries.length ? entries : [source];
            candidates.forEach((raw, index) => {
                const entry = Object.assign({}, asObject(raw.realData), asObject(raw), {
                    metadata: Object.assign({}, asObject(source.metadata), asObject(raw.metadata))
                });
                const examId = String(entry.examId || entry.metadata.examId || '').trim();
                if (!examId) return;
                const libraryConfigurationId = normalizeReviewLibraryConfigurationId(entry.metadata.libraryConfigurationId);
                const planId = articleReviewPlanId(libraryConfigurationId, examId);
                const grading = entries.length ? lightSuiteEntry(raw, 'reading') : summary;
                const correct = grading.correctAnswers;
                const total = grading.totalQuestions;
                let quality;
                try { quality = practiceReviewScheduler.qualityFromScore(correct, total); } catch (_) { return; }
                const position = plans.findIndex(plan => plan.id === planId);
                const previous = position >= 0 ? plans[position] : null;
                const completedAt = validIso(entry.completedAt || entry.timestamp || entry.date) || reviewReferenceTime(summary);
                const previousCompletedAt = previous?.latestCompletedAt;
                if (previous && (previous.recordId === summary.id
                    || (previousCompletedAt && completedAt < previousCompletedAt))) return;
                // Perfect first attempts do not create a task. An existing task
                // still advances when its latest reattempt reaches full marks.
                if (!previous && Number(correct) === Number(total)) return;
                const state = safeReviewState(previous?.reviewState) || practiceReviewScheduler.createInitialState(completedAt);
                // A completion can be persisted after a later manual review. It is
                // still the newest replay source, but its automatic grade must not
                // move an already-newer schedule backwards.
                const scheduleTime = state.updatedAt;
                const preserveNewerSchedule = Boolean(previous && scheduleTime && completedAt < scheduleTime);
                const compact = Object.fromEntries(['id', 'type', 'title', 'date', 'duration', 'totalQuestions', 'correctAnswers', 'accuracy', 'percentage', 'metadata']
                    .filter(key => summary[key] !== undefined).map(key => [key, clone(summary[key])]));
                const recordSummary = Object.assign({}, compact, {
                    examId, title: entry.title || entry.metadata.examTitle || summary.title,
                    metadata: Object.assign({}, asObject(compact.metadata), { libraryConfigurationId }),
                    totalQuestions: Number(total), correctAnswers: Number(correct),
                    accuracy: Number(correct) / Number(total), percentage: Number(correct) * 100 / Number(total),
                    date: completedAt, duration: Number(entry.duration) || summary.duration
                });
                delete recordSummary.suiteEntrySummaries;
                const plan = { id: planId, unit: 'article', examId, libraryConfigurationId, recordId: summary.id,
                    entryIndex: entries.length ? index : null, summary: recordSummary, latestCompletedAt: completedAt,
                    reviewState: foldedChildIds.includes(previous?.recordId) || preserveNewerSchedule ? state
                        : practiceReviewScheduler.scheduleOutcome(state, quality, completedAt,
                            'completion:' + summary.id + ':' + examId) };
                if (position >= 0) plans[position] = plan;
                else plans.push(plan);
            });
        }
        return { logicalKey: REVIEW_PLANS_KEY, data: plans,
            expectedRevision: current.envelope ? current.envelope.revision : 0 };
    }

    function practiceTimeValue(record) {
        const raw = record && (record.date || record.completedAt || record.timestamp);
        const parsed = Date.parse(raw);
        return Number.isFinite(parsed) ? parsed : Number.POSITIVE_INFINITY;
    }

    // 队列顺序是产品承诺的一部分（先到期、再按计划时间、错题多的先做），
    // 最后必须落到一个稳定键，否则同分记录在两次渲染间会互换位置。
    function reviewQueueComparator(left, right) {
        if (left.isDue !== right.isDue) return left.isDue ? -1 : 1;
        const dueOrder = String(left.reviewState.nextReview).localeCompare(String(right.reviewState.nextReview));
        if (dueOrder) return dueOrder;
        if (left.wrongCount !== right.wrongCount) return right.wrongCount - left.wrongCount;
        const leftTime = practiceTimeValue(left);
        const rightTime = practiceTimeValue(right);
        if (leftTime !== rightTime) return leftTime - rightTime;
        return String(left.id || '').localeCompare(String(right.id || ''));
    }

    function localDateKey(date) {
        const year = date.getFullYear();
        const month = String(date.getMonth() + 1).padStart(2, '0');
        const day = String(date.getDate()).padStart(2, '0');
        return `${year}-${month}-${day}`;
    }

    // “未来 7 天负荷”只由当前 reviewState 推导：今日格子额外吃下所有逾期任务，
    // 因为它们就是用户今天真正要做的量。这里不生产任何无法从状态还原的分母
    // （例如“原计划 N / 已完成 M”），避免 UI 承诺数据层无法保证的口径。
    function buildReviewQueueStats(records, now) {
        const start = new Date(now); start.setHours(0, 0, 0, 0);
        const buckets = Array.from({ length: 7 }, (_unused, index) => {
            const date = new Date(start); date.setDate(date.getDate() + index);
            return { date: date.toISOString(), dateKey: localDateKey(date), count: 0, includesOverdue: index === 0 };
        });
        const dayMs = 24 * 60 * 60 * 1000;
        let dueToday = 0;
        let overdue = 0;
        let completedToday = 0;
        for (const record of records) {
            const due = new Date(record.reviewState.nextReview);
            const dueDay = new Date(due.getFullYear(), due.getMonth(), due.getDate());
            const dayOffset = Math.round((dueDay.getTime() - start.getTime()) / dayMs);
            if (dayOffset < 0) {
                overdue += 1;
                buckets[0].count += 1;
            } else if (dayOffset < buckets.length) {
                if (dayOffset === 0) dueToday += 1;
                buckets[dayOffset].count += 1;
            }
            const reviewed = record.reviewState.lastReviewed ? new Date(record.reviewState.lastReviewed) : null;
            if (reviewed && localDateKey(reviewed) === localDateKey(start)) completedToday += 1;
        }
        return {
            dueToday,
            overdue,
            dueNow: dueToday + overdue,
            completedToday,
            total: records.length,
            futureSevenDayTotal: buckets.reduce((sum, bucket) => sum + bucket.count, 0),
            buckets
        };
    }

    function accuracyRatio(record) {
        const summary = lightFromCanonical(record);
        const value = Number(summary.accuracy);
        if (!Number.isFinite(value)) return 0;
        return Math.max(0, Math.min(1, value > 1 ? value / 100 : value));
    }

    function durationSeconds(record) {
        const scoreInfo = asObject(record.scoreInfo);
        const realData = asObject(record.realData);
        const realScoreInfo = asObject(realData.scoreInfo);
        for (const value of [record.duration, realData.duration, scoreInfo.duration, scoreInfo.timeSpent, realScoreInfo.duration, realScoreInfo.timeSpent]) {
            const numeric = Number(value);
            if (Number.isFinite(numeric) && numeric >= 0) return numeric;
        }
        return 0;
    }

    function earlierUnlock(left, right) {
        const leftIso = validIso(left);
        const rightIso = validIso(right);
        if (!leftIso) return rightIso;
        if (!rightIso) return leftIso;
        return new Date(leftIso).getTime() <= new Date(rightIso).getTime() ? leftIso : rightIso;
    }

    function laterUnlock(left, right) {
        const leftIso = validIso(left);
        const rightIso = validIso(right);
        if (!leftIso) return rightIso;
        if (!rightIso) return leftIso;
        return new Date(leftIso).getTime() >= new Date(rightIso).getTime() ? leftIso : rightIso;
    }

    async function computeAchievementProgress(records, manual, existing) {
        const items = [];
        const now = () => global.performance?.now ? global.performance.now() : Date.now();
        let sliceStart = now();
        for (const source of asArray(records)) {
            if (!isRealPracticeRecord(source)) continue;
            const record = canonicalizeRecord(source);
            items.push({
                record,
                index: items.length,
                accuracy: accuracyRatio(record),
                unlockedAt: validIso(record.completedAt || record.timestamp),
                time: new Date(record.completedAt || record.timestamp).getTime()
            });
            // The checked snapshot is complete and no IDB transaction is
            // open. Yield between bounded slices, then publish one result.
            if (now() - sliceStart >= 6) {
                if (global.scheduler?.yield) await global.scheduler.yield();
                else await new Promise(resolve => global.setTimeout(resolve, 0));
                sliceStart = now();
            }
        }
        items.sort((left, right) => {
                const leftTime = Number.isFinite(left.time) ? left.time : Number.MAX_SAFE_INTEGER;
                const rightTime = Number.isFinite(right.time) ? right.time : Number.MAX_SAFE_INTEGER;
                return leftTime - rightTime || left.index - right.index;
            });
        const candidates = {};
        const setThreshold = (id, list, count) => {
            if (list.length >= count) candidates[id] = list[count - 1].unlockedAt;
        };
        setThreshold('first_step', items, 1);
        setThreshold('practice_bronze', items, 10);
        setThreshold('practice_silver', items, 50);
        setThreshold('practice_gold', items, 100);
        setThreshold('practice_platinum', items, 200);

        const reading = items.filter((item) => practiceType(item.record) === 'reading');
        const listening = items.filter((item) => practiceType(item.record) === 'listening');
        setThreshold('reading_first', reading, 1);
        setThreshold('reading_bronze', reading, 10);
        setThreshold('reading_silver', reading, 50);
        setThreshold('reading_gold', reading, 100);
        setThreshold('listening_first', listening, 1);
        setThreshold('listening_bronze', listening, 10);
        setThreshold('listening_silver', listening, 50);
        setThreshold('listening_gold', listening, 100);
        if (reading.length >= 10 && listening.length >= 10) candidates.balanced_foundation = laterUnlock(reading[9].unlockedAt, listening[9].unlockedAt);
        if (reading.length >= 30 && listening.length >= 30) candidates.balanced_advanced = laterUnlock(reading[29].unlockedAt, listening[29].unlockedAt);

        let cumulativeDuration = 0;
        let cumulativeAccuracy = 0;
        let perfectCount = 0;
        let speedCount = 0;
        for (let index = 0; index < items.length; index += 1) {
            const item = items[index];
            const accuracy = item.accuracy;
            const duration = durationSeconds(item.record);
            cumulativeDuration += duration;
            cumulativeAccuracy += accuracy;
            if (!Object.prototype.hasOwnProperty.call(candidates, 'time_focus_60') && cumulativeDuration >= 3600) candidates.time_focus_60 = item.unlockedAt;
            if (!Object.prototype.hasOwnProperty.call(candidates, 'time_focus_300') && cumulativeDuration >= 18000) candidates.time_focus_300 = item.unlockedAt;
            if (!Object.prototype.hasOwnProperty.call(candidates, 'time_focus_1000') && cumulativeDuration >= 60000) candidates.time_focus_1000 = item.unlockedAt;
            if (!Object.prototype.hasOwnProperty.call(candidates, 'accuracy_stable') && index + 1 >= 10 && cumulativeAccuracy / (index + 1) >= 0.7) candidates.accuracy_stable = item.unlockedAt;
            if (!Object.prototype.hasOwnProperty.call(candidates, 'accuracy_elite') && index + 1 >= 20 && cumulativeAccuracy / (index + 1) >= 0.85) candidates.accuracy_elite = item.unlockedAt;
            if (accuracy >= 1) {
                perfectCount += 1;
                if (!Object.prototype.hasOwnProperty.call(candidates, 'accuracy_perfect')) candidates.accuracy_perfect = item.unlockedAt;
                if (perfectCount === 3) candidates.perfect_three = item.unlockedAt;
                if (perfectCount === 10) candidates.perfect_ten = item.unlockedAt;
            }
            if (duration > 0 && duration <= 300 && accuracy > 0.8) {
                speedCount += 1;
                if (!Object.prototype.hasOwnProperty.call(candidates, 'speed_demon')) candidates.speed_demon = item.unlockedAt;
                if (speedCount === 3) candidates.speed_three = item.unlockedAt;
                if (speedCount === 10) candidates.speed_ten = item.unlockedAt;
            }
        }

        const dayItems = new Map();
        for (const item of items) {
            if (!item.unlockedAt) continue;
            const day = item.unlockedAt.slice(0, 10);
            if (!dayItems.has(day)) dayItems.set(day, item.unlockedAt);
        }
        const days = Array.from(dayItems.keys()).sort();
        let streak = 0;
        let previousDay = null;
        for (const day of days) {
            const currentDay = new Date(`${day}T00:00:00.000Z`).getTime();
            streak = previousDay !== null && currentDay - previousDay === 86400000 ? streak + 1 : 1;
            previousDay = currentDay;
            if (streak === 3 && !Object.prototype.hasOwnProperty.call(candidates, 'streak_bronze')) candidates.streak_bronze = dayItems.get(day);
            if (streak === 7 && !Object.prototype.hasOwnProperty.call(candidates, 'streak_silver')) candidates.streak_silver = dayItems.get(day);
            if (streak === 30 && !Object.prototype.hasOwnProperty.call(candidates, 'streak_gold')) candidates.streak_gold = dayItems.get(day);
            if (streak === 60 && !Object.prototype.hasOwnProperty.call(candidates, 'streak_platinum')) candidates.streak_platinum = dayItems.get(day);
        }

        const progress = {};
        const mergeUnlocked = (source) => {
            for (const [rawId, value] of Object.entries(asObject(source))) {
                if (!value || rawId === 'updatedAt') continue;
                const id = rawId;
                const unlockedAt = value && typeof value === 'object' ? validIso(value.unlockedAt) : null;
                if (!progress[id]) progress[id] = { unlockedAt };
                else progress[id].unlockedAt = earlierUnlock(progress[id].unlockedAt, unlockedAt);
            }
        };
        mergeUnlocked(existing);
        mergeUnlocked(manual);
        for (const [id, unlockedAt] of Object.entries(candidates)) {
            if (!progress[id]) progress[id] = { unlockedAt: validIso(unlockedAt) };
            else progress[id].unlockedAt = earlierUnlock(progress[id].unlockedAt, unlockedAt);
        }
        return jsonValue(progress, 'achievement progress');
    }

    // Entity records are authoritative. Projections are assembled on reads, never cached or
    // scheduled as follow-up work; this keeps a successful write immediately observable.
    async function retryMergeConflict(options, task, maxAttempts = 3) {
        const explicitRevision = hasOwn(options, 'expectedRevision');
        let lastError;
        for (let attempt = 0; attempt < maxAttempts; attempt += 1) {
            try {
                return await task();
            } catch (error) {
                lastError = error;
                if (explicitRevision || !error || error.code !== 'CONFLICT' || attempt + 1 >= maxAttempts) {
                    throw error;
                }
            }
        }
        throw lastError;
    }

    async function readCollectionMeta(logicalKey) {
        const meta = await kernel.read(logicalKey, { withMeta: true });
        return { items: asArray(meta.data), revision: meta.envelope ? Number(meta.envelope.revision) : 0 };
    }

    function retainBackupEntries(items, limit = 20, preserveIds = []) {
        const cap = Math.max(1, Number(limit) || 20);
        const newestFirst = (left, right) => String(right.timestamp || '').localeCompare(String(left.timestamp || ''));
        const entries = asArray(items).filter(Boolean).sort(newestFirst);
        const retained = [];
        const retainedIds = new Set();
        const requestedIds = new Set(asArray(preserveIds).map(String).filter(Boolean));
        for (const item of entries) {
            const id = String(item.id);
            if (retained.length >= cap || retainedIds.has(id) || !requestedIds.has(id)) continue;
            retained.push(item);
            retainedIds.add(id);
        }
        for (const item of entries) {
            const id = String(item.id);
            if (retained.length >= cap) break;
            if (retainedIds.has(id)) continue;
            retained.push(item);
            retainedIds.add(id);
        }
        return retained;
    }

    function hasOwn(value, key) {
        return Boolean(value && Object.prototype.hasOwnProperty.call(value, key));
    }

    function normalizeLibraryConfigurationId(value) {
        return importedLibraryId(value, { nullable: true });
    }

    async function practiceRecordWithLibraryProvenance(source, command, options = {}) {
        assertObject(source, 'practice record must be an object');
        const record = jsonValue(source, 'practice record');
        const metadata = asObject(record.metadata);
        let configurationId;

        if (hasOwn(command, 'libraryConfigurationId')) {
            configurationId = command.libraryConfigurationId;
        } else if (hasOwn(metadata, 'libraryConfigurationId')) {
            configurationId = metadata.libraryConfigurationId;
        } else if (hasOwn(record, 'libraryConfigurationId')) {
            configurationId = record.libraryConfigurationId;
        } else {
            configurationId = await kernel.read('library.activeConfigurationId');
        }

        const normalizedId = normalizeLibraryConfigurationId(configurationId);
        record.metadata = Object.assign({}, metadata, { libraryConfigurationId: normalizedId });

        if (options.includeSuiteEntries && Array.isArray(record.suiteEntries)) {
            record.suiteEntries = record.suiteEntries.map((entry) => {
                if (!entry || typeof entry !== 'object' || Array.isArray(entry)) return entry;
                const next = jsonValue(entry, 'practice suite entry');
                const entryMetadata = asObject(next.metadata);
                const rawData = asObject(next.rawData);
                const rawMetadata = asObject(rawData.metadata);
                const entryId = hasOwn(entryMetadata, 'libraryConfigurationId')
                    ? normalizeLibraryConfigurationId(entryMetadata.libraryConfigurationId)
                    : hasOwn(next, 'libraryConfigurationId')
                        ? normalizeLibraryConfigurationId(next.libraryConfigurationId)
                        : hasOwn(rawMetadata, 'libraryConfigurationId')
                            ? normalizeLibraryConfigurationId(rawMetadata.libraryConfigurationId)
                            : hasOwn(rawData, 'libraryConfigurationId')
                                ? normalizeLibraryConfigurationId(rawData.libraryConfigurationId)
                                : normalizedId;
                next.metadata = Object.assign({}, entryMetadata, { libraryConfigurationId: entryId });
                return next;
            });
        }

        return record;
    }

    function practiceRecordMatches(record, identities) {
        const expected = new Set(asArray(identities).map((value) => String(value || '')).filter(Boolean));
        if (!expected.size || !record || typeof record !== 'object') return false;
        return ['id', 'recordId', 'sessionId'].some((field) => {
            const value = record[field];
            return value !== undefined && value !== null && expected.has(String(value));
        });
    }

    function practiceLayerId(row) {
        return String(row && (row.recordId || row.id || row.sessionId) || '');
    }
    async function practiceLayers(recordId, withMeta = false) {
        const snapshot = await kernel.readPracticeSnapshot([recordId], { withMeta });
        const find = (store) => asArray(snapshot[store]).find((row) => practiceLayerId(row) === String(recordId)) || null;
        return { summary: find('practiceSummaries'), detail: find('practiceDetails'), annotations: find('practiceAnnotations') };
    }
    async function practiceLayersForUpsert(recordId) {
        const layers = await practiceLayers(recordId, true);
        if (typeof kernel.getEntityRevision !== 'function') return layers;
        for (const [field, store] of [
            ['summary', 'practiceSummaries'],
            ['detail', 'practiceDetails'],
            ['annotations', 'practiceAnnotations']
        ]) {
            if (layers[field]) continue;
            const info = await kernel.getEntityRevision(store, recordId, { withPresence: true });
            const revision = typeof info === 'number' ? info : Number(info && info.revision) || 0;
            if (info && typeof info === 'object' && info.present === true) {
                throw new AppDataError('CONFLICT', `Practice record appeared while preparing ${recordId}`, {
                    store,
                    recordId: String(recordId)
                });
            }
            if (revision > 0) layers[field] = { recordId: String(recordId), revision, deleted: true, data: null };
        }
        return layers;
    }
    function entityRevision(row) { return row ? Number(row.revision) : 0; }
    function practiceUpserts(recordId, layers, existing = {}) {
        return [
            { type: 'upsert', store: 'practiceSummaries', recordId, data: layers.summary, expectedRevision: entityRevision(existing.summary) },
            { type: 'upsert', store: 'practiceDetails', recordId, data: layers.detail, expectedRevision: entityRevision(existing.detail) },
            { type: 'upsert', store: 'practiceAnnotations', recordId, data: layers.annotations, expectedRevision: entityRevision(existing.annotations) }
        ];
    }
    async function joinedPractice(recordId, projection, snapshot = null) {
        const mode = String(projection || 'full').toLowerCase();
        const stores = mode === 'light' || mode === 'summary'
            ? ['practiceSummaries']
            : (mode === 'detail' || mode === 'medium' ? ['practiceSummaries', 'practiceDetails'] : undefined);
        const layers = snapshot || await kernel.readPracticeSnapshot([recordId], { stores });
        const find = (store) => asArray(layers[store]).find((row) => practiceLayerId(row) === String(recordId)) || null;
        const summary = find('practiceSummaries');
        if (!summary) return null;
        if (mode === 'light' || mode === 'summary') return (await resolveBrowseSummaries([summary]))[0] || null;
        const detail = find('practiceDetails');
        const light = upgradeBrowseSummary(summary, detail);
        if (mode === 'detail' || mode === 'medium') return joinPracticeRecord(light, detail, null, mode);
        return joinPracticeRecord(light, detail, find('practiceAnnotations'), mode);
    }
    const operationFailures = new WeakMap();
    function rememberOperationFailure(error, attempted, receipt) {
        if (!error || (typeof error !== 'object' && typeof error !== 'function')) return;
        try {
            const operation = error.code === 'SUITE_COMMIT_UNCONFIRMED' ? 'unconfirmed'
                : receipt?.committed === true ? 'committed' : !attempted ? 'not-committed'
                : error instanceof AppDataError && error.details?.reason !== 'timeout' ? 'not-committed' : 'unconfirmed';
            operationFailures.set(error, operation);
        } catch (_) { /* Unknown is safer than changing the business failure. */ }
    }
    function getOperationFailureState(error) {
        return error && (typeof error === 'object' || typeof error === 'function')
            ? operationFailures.get(error) || 'unconfirmed' : 'unconfirmed';
    }

    async function suiteCommitState(recordId, operationId) {
        await ready;
        const state = await kernel.getPracticeCommitState(recordId, operationId);
        const record = state.operation === 'committed'
            ? await joinedPractice(recordId, 'full', state.layers) : null;
        return { verified: true, operation: state.operation, operationId, record };
    }

    async function recentPracticeInsights(summaries, requestedLimit) {
        const limit = Math.max(1, Math.min(50, Number(requestedLimit) || 10));
        const recent = summaries.slice()
            .sort((left, right) => String(right.date || right.completedAt || right.timestamp || '')
                .localeCompare(String(left.date || left.completedAt || left.timestamp || '')))
            .slice(0, limit);
        return Promise.all(recent.map(async (summary) => {
            if (Object.keys(asObject(summary.questionTypeErrorCounts)).length) return withCurrentExamIds(clone(summary));
            const detail = await kernel.readEntity('practiceDetails', summary.id);
            return withCurrentExamIds(jsonValue(Object.assign({}, clone(summary), {
                questionTypeErrorCounts: questionTypeErrorCounts(detail)
            }), 'practice insight'));
        }));
    }

    const practice = Object.freeze({
        async getSuiteCommitState(recordId, operationId) { return suiteCommitState(recordId, operationId); },
        async recoverSuiteFinalization(command) { return recoverSuiteFinalization(command); },
        async list(options = {}) {
            await ready;
            const projection = String(options.projection || 'full').toLowerCase();
            if (projection === 'light' || projection === 'summary') {
                const summaries = (await resolveBrowseSummaries(await kernel.listEntities('practiceSummaries'))).map(withCurrentExamIds);
                if (!(Number(options.insightLimit) > 0)) return summaries;
                // Dashboard facts and recent insights share one checked summary
                // read. Never accept a caller-supplied authoritative snapshot.
                const insights = new Map((await recentPracticeInsights(summaries, options.insightLimit))
                    .map(record => [String(record.id), record]));
                return summaries.map(record => insights.get(String(record.id)) || record);
            }
            const stores = projection === 'detail' || projection === 'medium'
                ? ['practiceSummaries', 'practiceDetails']
                : undefined;
            const snapshot = await kernel.readPracticeSnapshot(null, { stores });
            const details = new Map(asArray(snapshot.practiceDetails).map(row => [practiceLayerId(row), row]));
            const annotations = new Map(asArray(snapshot.practiceAnnotations).map(row => [practiceLayerId(row), row]));
            return asArray(snapshot.practiceSummaries).map(summary => {
                const id = practiceLayerId(summary);
                const detail = details.get(id);
                return withCurrentExamIds(joinPracticeRecord(upgradeBrowseSummary(summary, detail), detail, annotations.get(id), projection));
            }).filter(Boolean);
        },
        async get(recordId, options = {}) { await ready; return withCurrentExamIds(await joinedPractice(String(recordId || ''), options.projection || 'full')); },
        // Positive journal evidence only: retention can remove old receipts, so
        // absence is never proof that an operation did not commit. This read-only
        // reconciliation does not resubmit, clear recovery, or alter sessions.
        async getCommitState(operationId) {
            await ready;
            if (typeof operationId !== 'string' || !operationId.trim()) {
                throw new AppDataError('VALIDATION', 'A stable operation id is required');
            }
            const journal = await kernel.read('system.operationJournal');
            const entry = journal && Object.prototype.hasOwnProperty.call(journal, operationId)
                ? journal[operationId] : null;
            return { verified: true, operation: entry?.receipt?.committed === true
                && entry.receipt.operationId === operationId ? 'committed' : 'unconfirmed', operationId };
        },
        async completeAttempt(command) {
            let attempted = false;
            let receipt = null;
            try {
                await ready;
                const source = command && (command.record || command.attempt) ? (command.record || command.attempt) : command;
                const mutation = mutationOptions(command, 'practice-complete', source);
                const recordInput = await practiceRecordWithLibraryProvenance(source, command);
                if (!idOf(recordInput, ['id', 'recordId', 'sessionId'])) recordInput.id = deterministicEntityId('record', mutation.operationId);
                const layers = splitPracticeRecord(recordInput); const recordId = layers.summary.id;
                attempted = true;
                receipt = await retryMergeConflict(command || {}, async () => {
                    const existing = await practiceLayersForUpsert(recordId);
                    return kernel.mutateEntities(practiceUpserts(recordId, layers, existing),
                        { ...mutation, documentChanges: [await reviewPlanChange(layers, recordInput, existing), ...await sealReadingTiming(recordInput, recordId, existing.detail?.data)] });
                });
                return Object.assign({}, receipt, { record: await joinedPractice(recordId, 'full') });

            } catch (error) {
                rememberOperationFailure(error, attempted, receipt);
                throw error;
            }
        },
        async finalizeSuite(command) {
            let attempted = false;
            let receipt = null;
            try {
                await ready; assertObject(command, 'finalizeSuite command is required');
                const mutation = mutationOptions(command, 'practice-suite', command);
                const input = await practiceRecordWithLibraryProvenance(command.record || command.aggregate || command, command, { includeSuiteEntries: true });
                if (!idOf(input, ['id', 'recordId', 'sessionId'])) input.id = deterministicEntityId('suite', mutation.operationId);
                const layers = splitPracticeRecord(input); const recordId = layers.summary.id;
                const childIdentities = asArray(command.childRecordIds || command.childSessionIds).map(String);
                const children = new Set((await kernel.listEntities('practiceSummaries'))
                    .filter((summary) => practiceRecordMatches(summary, childIdentities))
                    .map((summary) => idOf(summary, ['id', 'recordId', 'sessionId'])));
                children.delete(recordId);
                attempted = true;
                receipt = await retryMergeConflict(command, async () => {
                    if (mutation.operationId === `practice-suite:${recordId}:finalize`) {
                        const state = await suiteCommitState(recordId, mutation.operationId);
                        if (state.operation === 'committed') {
                            return { committed: true, operationId: mutation.operationId, reconciled: true };
                        }
                        if (state.operation !== 'not-committed') {
                            throw new AppDataError('SUITE_COMMIT_UNCONFIRMED', 'The original suite outcome requires reconciliation');
                        }
                    }
                    const existing = await practiceLayersForUpsert(recordId);
                    if (mutation.operationId === `practice-suite:${recordId}:finalize`
                        && Object.values(existing).some(Boolean)) {
                        throw new AppDataError('CONFLICT', 'Suite completion appeared after reconciliation');
                    }
                    const deletes = Array.from(children).flatMap((id) => ['practiceSummaries', 'practiceDetails', 'practiceAnnotations'].map((store) => ({ type: 'delete', store, recordId: id })));
                    return kernel.mutateEntities(deletes.concat(practiceUpserts(recordId, layers, existing)),
                        { ...mutation, documentChanges: [await reviewPlanChange(layers, input, existing, Array.from(children)), ...await sealReadingTiming(input, recordId, existing.detail?.data, children)] });
                });
                return Object.assign({}, receipt, { record: await joinedPractice(recordId, 'full') });

            } catch (error) {
                rememberOperationFailure(error, attempted, receipt);
                throw error;
            }
        },
        async listReviewQueue(options = {}) {
            await ready;
            const nowIsoValue = validIso(options.now) || nowIso();
            const now = new Date(nowIsoValue);
            const current = await readReviewPlans();
            const records = [];
            for (const plan of asArray(current.data)) {
                const reviewState = safeReviewState(plan.reviewState);
                if (!reviewState || !plan.recordId || !plan.summary) continue;
                records.push(Object.assign({}, clone(plan.summary), {
                    id: reviewTaskId(plan),
                    recordId: plan.recordId, reviewPlanId: plan.id, reviewUnit: plan.unit,
                    reviewExamId: plan.examId, reviewEntryIndex: plan.entryIndex,
                    reviewLibraryConfigurationId: plan.libraryConfigurationId,
                    reviewState, wrongCount: reviewWrongCount(plan.summary), isDue: new Date(reviewState.nextReview) <= now
                }));
            }
            records.sort(reviewQueueComparator);
            return {
                generatedAt: nowIsoValue,
                records,
                stats: buildReviewQueueStats(records, now)
            };
        },
        async getReviewTask(taskId) {
            await ready;
            const { data } = await readReviewPlans();
            const id = String(taskId || '');
            const plan = asArray(data).find(row => row.id === id || row.recordId === id
                || reviewTaskId(row) === id);
            return plan ? clone(plan) : null;
        },
        async getReviewState(recordId) {
            const task = await practice.getReviewTask(recordId);
            if (task) return safeReviewState(task.reviewState);
            const id = String(recordId || '').trim();
            if (!id || !(await kernel.readEntity('practiceSummaries', id))) throw new AppDataError('VALIDATION', 'Unknown practice record');
            return null;
        },
        async recordReviewOutcome(command) {
            await ready; assertObject(command, 'recordReviewOutcome command is required');
            const recordId = String(command.recordId || '').trim();
            const attemptId = String(command.reviewAttemptId || '').trim();
            const quality = String(command.quality || '').toLowerCase();
            const reviewedAt = validIso(command.reviewedAt || nowIso());
            if (!recordId || !attemptId || !reviewedAt || !practiceReviewScheduler.VALID_QUALITIES.includes(quality)) {
                throw new AppDataError('VALIDATION', 'Valid recordId, reviewAttemptId, quality and reviewedAt are required');
            }
            const mutation = mutationOptions(command, 'practice-review-outcome', command);
            let resultState;
            const receipt = await retryMergeConflict(command, async () => {
                const current = await readReviewPlans();
                const plans = asArray(current.data).map(clone);
                const task = plans.find(row => command.reviewPlanId ? row.id === command.reviewPlanId : row.recordId === recordId);
                if (!task) throw new AppDataError(command.reviewPlanId ? 'CONFLICT' : 'VALIDATION', 'Review task is not scheduled');
                if (task.recordId !== recordId) throw new AppDataError('CONFLICT', 'Review task was replaced by a newer attempt');
                if (command.expectedRevision !== undefined && Number(command.expectedRevision) !== Number(current.envelope?.revision || 0)) {
                    throw new AppDataError('CONFLICT', 'Review plan revision conflict');
                }
                const normalized = safeReviewState(task.reviewState);
                if (!normalized) throw new AppDataError('VALIDATION', 'Invalid review state');
                if (normalized.appliedReviewAttemptIds.includes(attemptId)) {
                    resultState = normalized;
                    return Object.assign(await kernel.journalNoop(mutation), { noop: true, duplicate: true });
                }
                const scheduleTime = normalized.updatedAt;
                if (scheduleTime && reviewedAt < scheduleTime) {
                    throw new AppDataError('CONFLICT', 'Review outcome is older than the current schedule');
                }
                resultState = practiceReviewScheduler.scheduleOutcome(normalized, quality, reviewedAt, attemptId);
                task.reviewState = resultState;
                const documentChanges = [{ logicalKey: REVIEW_PLANS_KEY, data: plans,
                    expectedRevision: current.envelope?.revision || 0 }];
                return kernel.mutate(documentChanges, mutation);
            });
            return Object.assign({}, receipt, { reviewState: resultState });
        },
        async updateAnnotations(command) {
            await ready; assertObject(command, 'updateAnnotations command is required'); const recordId = String(command.recordId || '');
            return retryMergeConflict(command, async () => {
                const current = await practiceLayers(recordId, true); if (!current.summary) throw new AppDataError('VALIDATION', `Unknown practice record: ${recordId}`);
                if (command.expectedRevision !== undefined && Number(command.expectedRevision) !== entityRevision(current.annotations)) throw new AppDataError('CONFLICT', `Revision conflict for practice annotations ${recordId}`);
                const annotations = Object.assign({ recordId }, clone(asObject(current.annotations && current.annotations.data)));
                // 标注补丁只承载内容（highlights/notes/marks/scrollY）。复盘调度状态的唯一
                // 写入口是 recordReviewOutcome：否则题目页可以借标注同步伪造复盘进度。
                delete annotations.reviewState;
                const patch = clone(asObject(command.patch)); delete patch.reviewState;
                const detail = clone(asObject(current.detail && current.detail.data)); const examId = String(command.examId || current.summary.data.examId || 'default');
                const resolveExamId = typeof global.resolveReadingExamId === 'function' ? global.resolveReadingExamId : (id) => id;
                const matchesExamId = (id) => resolveExamId(String(id)) === resolveExamId(examId);
                // Replay projects canonical IDs, but annotations must keep the keys
                // used by the stored record and joinPracticeRecord.
                if (Array.isArray(detail.suiteEntries) && detail.suiteEntries.length) {
                    const entry = detail.suiteEntries.find((entry) => matchesExamId(entry.examId || asObject(entry.metadata).examId || ''));
                    if (!entry) throw new AppDataError('VALIDATION', `Suite record ${recordId} does not contain exam ${examId}`);
                    const storedExamId = String(entry.examId || asObject(entry.metadata).examId || entry.id);
                    annotations.suiteEntries = Object.assign({}, asObject(annotations.suiteEntries), { [storedExamId]: Object.assign({}, asObject(annotations.suiteEntries)[storedExamId], clone(patch)) });
                } else {
                    const storedExamId = String(current.summary.data.examId || examId);
                    if (current.summary.data.examId && !matchesExamId(storedExamId)) throw new AppDataError('VALIDATION', `Record ${recordId} does not match exam ${examId}`);
                    annotations.annotations = Object.assign({}, asObject(annotations.annotations), { [storedExamId]: Object.assign({}, asObject(annotations.annotations)[storedExamId], clone(patch)) });
                    Object.assign(annotations, clone(patch));
                }
                return kernel.mutateEntities([{
                    type: 'upsert',
                    store: 'practiceAnnotations',
                    recordId,
                    data: annotations,
                    expectedRevision: entityRevision(current.annotations)
                }], mutationOptions(command, 'practice-annotations', command));
            });
        },
        async delete(command) {
            const id = String(command && (command.recordId || command.id) || command || '');
            return practice.deleteMany(Object.assign({}, typeof command === 'object' ? command : {}, { recordIds: [id] }));
        },
        async deleteMany(command) {
            await ready; assertObject(command, 'practice.deleteMany command is required');
            const recordIds = Array.from(new Set(asArray(command.recordIds).map(String).filter(Boolean)));
            if (!recordIds.length) throw new AppDataError('VALIDATION', 'practice.deleteMany requires recordIds');
            return retryMergeConflict(command, async () => {
                const summaries = await kernel.listEntities('practiceSummaries');
                const ids = recordIds.filter(id => summaries.some(item => practiceRecordMatches(item, [id])));
                if (!ids.length) return Object.assign(await kernel.journalNoop(mutationOptions(command, 'practice-delete-many', { recordIds })), { deletedCount: 0, noop: true });
                const current = await readReviewPlans();
                const documentChanges = [{ logicalKey: REVIEW_PLANS_KEY,
                    data: asArray(current.data).filter(plan => !ids.includes(plan.recordId)), expectedRevision: current.envelope?.revision || 0 }];
                const receipt = await kernel.mutateEntities(ids.flatMap(recordId => PRACTICE_ENTITY_STORES.map(store => ({ type: 'delete', store, recordId }))),
                    Object.assign({}, mutationOptions(command, 'practice-delete-many', { recordIds }), { documentChanges }));
                return Object.assign({}, receipt, { deletedCount: ids.length });
            });
        },
        async clear(command = {}) {
            await ready;
            return retryMergeConflict(command, async () => {
                const current = await readReviewPlans();
                return kernel.mutateEntities(PRACTICE_ENTITY_STORES.map(store => ({ type: 'clear', store })),
                    Object.assign({}, mutationOptions(command, 'practice-clear', { all: true }), { documentChanges: [{
                        logicalKey: REVIEW_PLANS_KEY, data: [], expectedRevision: current.envelope?.revision || 0
                    }] }));
            });
        },
        async listInsights(options = {}) {
            await ready;
            return recentPracticeInsights(await kernel.listEntities('practiceSummaries'), options.limit);
        },
        async getStats() { await ready; return computeStats(await kernel.listEntities('practiceSummaries')); },
        projectLight,
        projectDetail
    });

    const settings = Object.freeze({
        async getAll() { await ready; return kernel.read('settings.values'); },
        async patch(values, options = {}) {
            await ready; assertObject(values, 'settings.patch requires an object');
            const mutation = optionsMutationOptions(options, 'settings-patch', values);
            return retryMergeConflict(options, async () => {
                const current = await kernel.read('settings.values', { withMeta: true });
                return kernel.mutate([{ logicalKey: 'settings.values', data: Object.assign({}, asObject(current.data), clone(values)), expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0) }], mutation);
            });
        },
        async reset(options = {}) { await ready; const current = await kernel.read('settings.values', { withMeta: true }); return kernel.mutate([{ logicalKey: 'settings.values', state: 'cleared', expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0) }], optionsMutationOptions(options, 'settings-reset', { reset: true })); }
    });

    const library = Object.freeze({
        async listConfigurations() { await ready; return kernel.read('library.configurations'); },
        async getActive() { await ready; return kernel.read('library.activeConfigurationId'); },
        async getIndex(configurationId) {
            await ready;
            const id = importedLibraryId(configurationId, { nullable: true });
            if (id === null) return [];
            const indexes = await kernel.read('library.importedIndexes');
            return asArray(indexes[id]);
        },
        async updateConfiguration(configuration, options = {}) {
            await ready; assertObject(configuration, 'library.updateConfiguration requires an object');
            const id = importedLibraryId(idOf(configuration, ['id', 'key', 'configId']));
            const current = await kernel.read('library.configurations', { withMeta: true });
            const configs = asArray(current.data);
            const index = configs.findIndex((item) => idOf(item, ['id', 'key', 'configId']) === id);
            const next = Object.assign({}, index >= 0 ? configs[index] : {}, clone(configuration), { id, key: id });
            if (index >= 0) configs[index] = next; else configs.push(next);
            return kernel.mutate([{ logicalKey: 'library.configurations', data: configs, expectedRevision: current.envelope ? current.envelope.revision : 0 }], optionsMutationOptions(options, 'library-config', configuration));
        },
        async activate(configurationId, options = {}) {
            await ready;
            const id = importedLibraryId(configurationId, { nullable: true });
            const current = await kernel.read('library.activeConfigurationId', { withMeta: true });
            return kernel.mutate([{ logicalKey: 'library.activeConfigurationId', data: id, expectedRevision: current.envelope ? current.envelope.revision : 0 }], optionsMutationOptions(options, 'library-activate', { configurationId: id }));
        },
        async import(command) {
            await ready; assertObject(command, 'library.import requires a command');
            const id = importedLibraryId(command.id || command.configurationId || randomId('library'));
            const configsMeta = await kernel.read('library.configurations', { withMeta: true });
            const indexesMeta = await kernel.read('library.importedIndexes', { withMeta: true });
            const configs = asArray(configsMeta.data).filter((item) => idOf(item, ['id', 'key', 'configId']) !== id);
            configs.push(Object.assign({}, asObject(command.configuration), { id, key: id }));
            const indexes = Object.assign({}, asObject(indexesMeta.data), { [id]: asArray(command.index) });
            return kernel.mutate([
                { logicalKey: 'library.configurations', data: configs, expectedRevision: configsMeta.envelope ? configsMeta.envelope.revision : 0 },
                { logicalKey: 'library.importedIndexes', data: indexes, expectedRevision: indexesMeta.envelope ? indexesMeta.envelope.revision : 0 }
            ], mutationOptions(command, 'library-import', command));
        },
        async remove(configurationId, options = {}) {
            await ready; const id = importedLibraryId(configurationId);
            const configsMeta = await kernel.read('library.configurations', { withMeta: true });
            const indexesMeta = await kernel.read('library.importedIndexes', { withMeta: true });
            const activeMeta = await kernel.read('library.activeConfigurationId', { withMeta: true });
            const indexes = Object.assign({}, asObject(indexesMeta.data)); delete indexes[id];
            const changes = [
                { logicalKey: 'library.configurations', data: asArray(configsMeta.data).filter((item) => idOf(item, ['id', 'key', 'configId']) !== id), expectedRevision: configsMeta.envelope ? configsMeta.envelope.revision : 0 },
                { logicalKey: 'library.importedIndexes', data: indexes, expectedRevision: indexesMeta.envelope ? indexesMeta.envelope.revision : 0 }
            ];
            if (String(activeMeta.data || '') === id) {
                changes.push({ logicalKey: 'library.activeConfigurationId', data: null, expectedRevision: activeMeta.envelope ? activeMeta.envelope.revision : 0 });
            }
            return kernel.mutate(changes, optionsMutationOptions(options, 'library-remove', { configurationId: id }));
        },
        async resolveIndex() {
            await ready;
            const [activeId, indexes] = await Promise.all([kernel.read('library.activeConfigurationId'), kernel.read('library.importedIndexes')]);
            return activeId && Array.isArray(asObject(indexes)[activeId]) ? clone(indexes[activeId]) : clone([]);
        }
    });

    function recoveryKey(kind) {
        const key = RECOVERY_KEYS[String(kind || '')];
        if (!key) throw new AppDataError('VALIDATION', `Unknown recovery kind: ${kind}`);
        return key;
    }
    // Recovery document TTL is an AppData domain rule, not a catalog policy field.
    const RECOVERY_TTL_MS = 30 * 24 * 60 * 60 * 1000;
    function recoveryTimestamp(item) {
        for (const field of ['updatedAt', 'lastActivity', 'tempSavedAt', 'timestamp', 'createdAt']) {
            const parsed = Date.parse(item && item[field]);
            if (Number.isFinite(parsed)) return parsed;
        }
        return null;
    }
    async function pruneRecoveryKey(logicalKey) {
        for (let attempt = 0; attempt < 3; attempt += 1) {
            const current = await kernel.read(logicalKey, { withMeta: true });
            const items = asArray(current.data);
            const cutoff = Date.now() - RECOVERY_TTL_MS;
            const retained = items.filter((item) => {
                const timestamp = recoveryTimestamp(item);
                return timestamp === null || timestamp > cutoff;
            });
            if (retained.length === items.length) return items;
            try {
                await kernel.mutate([{ logicalKey, data: retained, expectedRevision: current.envelope ? current.envelope.revision : 0 }], {
                    operationId: randomId('recovery-ttl')
                });
                return retained;
            } catch (error) {
                if (!(error instanceof AppDataError) || error.code !== 'CONFLICT' || attempt === 2) throw error;
            }
        }
        return kernel.read(logicalKey);
    }
    async function cleanupExpiredRecovery() {
        for (const logicalKey of Object.values(RECOVERY_KEYS)) await pruneRecoveryKey(logicalKey);
    }
    const windowSession = Object.freeze({
        save(name, value) {
            if (!global.sessionStorage) throw new AppDataError('BACKEND_UNAVAILABLE', 'sessionStorage unavailable');
            const logicalName = String(name || 'default');
            const payload = { schemaVersion: catalog.version, updatedAt: nowIso(), data: clone(value) };
            global.sessionStorage.setItem(`ielts_atlas:v2:session:${logicalName}`, JSON.stringify(payload));
            return true;
        },
        get(name) {
            if (!global.sessionStorage) return null;
            const raw = global.sessionStorage.getItem(`ielts_atlas:v2:session:${String(name || 'default')}`);
            if (!raw) return null;
            const payload = JSON.parse(raw);
            return payload && payload.schemaVersion === catalog.version ? clone(payload.data) : null;
        },
        discard(name) {
            if (global.sessionStorage) global.sessionStorage.removeItem(`ielts_atlas:v2:session:${String(name || 'default')}`);
            return true;
        }
    });

    const recoveryMutationTails = new Map();
    function enqueueRecoveryMutation(logicalKey, task) {
        const previous = recoveryMutationTails.get(logicalKey) || Promise.resolve();
        const result = previous.then(task, task);
        recoveryMutationTails.set(logicalKey, result.catch(() => undefined));
        return result;
    }

    async function readRecovery(kind, id) {
        await ready;
        const items = await pruneRecoveryKey(recoveryKey(kind));
        return id == null ? items : items.find((item) => idOf(item, ['id', 'sessionId', 'recordId']) === String(id)) || null;
    }
    async function saveRecovery(kind, value, options = {}) {
        let attempted = false;
        let receipt = null;
        try {
            await ready; assertObject(value, `recovery ${kind} value must be an object`);
            const mutation = optionsMutationOptions(options, `recovery-${kind}-save`, value);
            const key = recoveryKey(kind);
            const id = idOf(value, ['id', 'sessionId', 'recordId']) || deterministicEntityId('recovery', mutation.operationId);
            const item = Object.assign({}, clone(value), { id: value.id || id, updatedAt: nowIso() });
            attempted = true;
            receipt = await enqueueRecoveryMutation(key, () => retryMergeConflict(options, async () => {
                const current = await readCollectionMeta(key);
                const index = current.items.findIndex((entry) => idOf(entry, ['id', 'sessionId', 'recordId']) === id);
                const previous = index >= 0 ? current.items[index] : null;
                const suite = kind === 'activeSession' && item.schema === 'suite-session-v2';
                if (suite && previous && (Number(item.revision) <= Number(previous.revision)
                    || (previous.finalizeRecord && (item.status !== 'finalizing'
                        || ['finalizeRecord', 'results', 'draftsByExam', 'sequence', 'finalizeOperationId',
                            'finalizeSubmissionId', 'finalizeRecoveryVersion'].some(field =>
                            checksum(previous[field] ?? null) !== checksum(item[field] ?? null)))))) {
                    // A late checkpoint must not replace an accepted or repaired submission.
                    if (checksum({ ...item, updatedAt: null }) !== checksum({ ...previous, updatedAt: null })) {
                        throw new AppDataError('CONFLICT', 'Suite recovery has advanced');
                    }
                }
                if (index >= 0) current.items[index] = item; else current.items.push(item);
                return kernel.mutate([{ logicalKey: key, data: current.items, expectedRevision: current.revision }], {
                    ...mutation,
                    ...(suite ? { uncommittedPractice: { recordId: id, operationId: `practice-suite:${id}:finalize` } } : {})
                });
            }));
            const committedItem = (await kernel.read(key))
                .find((entry) => idOf(entry, ['id', 'sessionId', 'recordId']) === id);
            return Object.assign({}, receipt, { item: clone(committedItem || item) });

        } catch (error) {
            rememberOperationFailure(error, attempted, receipt);
            throw error;
        }
    }
    async function discardRecovery(kind, id, options = {}) {
        await ready;
        const key = recoveryKey(kind);
        const mutation = optionsMutationOptions(options, `recovery-${kind}-discard`, { id: String(id) });
        return enqueueRecoveryMutation(key, () => retryMergeConflict(options, async () => {
            const current = await readCollectionMeta(key);
            const previous = current.items.find(entry => idOf(entry, ['id', 'sessionId', 'recordId']) === String(id));
            const next = current.items.filter((entry) => idOf(entry, ['id', 'sessionId', 'recordId']) !== String(id));
            return kernel.mutate([{ logicalKey: key, data: next, expectedRevision: current.revision }], {
                ...mutation,
                ...(options.requireUncommitted && previous?.schema === 'suite-session-v2'
                    ? { uncommittedPractice: { recordId: String(id), operationId: `practice-suite:${id}:finalize` } } : {})
            });
        }));
    }
    async function clearRecovery(kind, options = {}) {
        await ready;
        const key = recoveryKey(kind);
        const mutation = optionsMutationOptions(options, `recovery-${kind}-clear`, { kind });
        return enqueueRecoveryMutation(key, () => retryMergeConflict(options, async () => {
            const current = await readCollectionMeta(key);
            if (options.expectedRevision !== undefined && Number(options.expectedRevision) !== current.revision) {
                throw new AppDataError('CONFLICT', `Revision conflict while clearing recovery ${kind}`, { expectedRevision: options.expectedRevision, actualRevision: current.revision });
            }
            return kernel.mutate([{ logicalKey: key, state: 'cleared', expectedRevision: current.revision }], mutation);
        }));
    }
    async function clearAllRecovery(options = {}) {
        const results = {};
        for (const kind of Object.keys(RECOVERY_KEYS)) {
            results[kind] = await clearRecovery(kind, options);
        }
        return results;
    }
    function requireReadingTiming(value) {
        const normalized = global.ReadingTiming?.normalize(value);
        if (!normalized) throw new AppDataError('VALIDATION', 'Invalid Reading timing snapshot');
        return normalized;
    }
    function validateTimingAdvance(before, next) {
        if (next.unallocatedMs < before.unallocatedMs || next.units.length !== before.units.length
            || next.parentAttemptId !== before.parentAttemptId || next.sequenceIndex !== before.sequenceIndex
            || checksum(next.questionOrder) !== checksum(before.questionOrder)
            || checksum(next.unsupportedQuestionIds) !== checksum(before.unsupportedQuestionIds)
            || before.partialReasons.some(reason => !next.partialReasons.includes(reason))
            || next.units.some((unit, i) => unit.id !== before.units[i].id
                || checksum(unit.questionIds) !== checksum(before.units[i].questionIds)
                || unit.durationMs < before.units[i].durationMs)) {
            throw new AppDataError('VALIDATION', 'Reading timing totals, coverage or mapping regressed');
        }
    }
    async function recoverSuiteFinalization(command) {
        let outcome = 'unconfirmed';
        const id = String(command?.sessionId || '');
        const opId = String(command?.operationId || '');
        try {
            await ready;
            if (!id || opId !== `practice-suite:${id}:finalize`) {
                throw new AppDataError('VALIDATION', 'Original suite finalization identity is required');
            }
            const state = await suiteCommitState(id, opId);
            outcome = state.operation;
            if (outcome !== 'not-committed') return state;
            const sessions = await readCollectionMeta(RECOVERY_KEYS.activeSession);
            const session = sessions.items.find(item => item.id === id);
            const reject = message => { throw new AppDataError('VALIDATION', message); };
            if (!session || session.status !== 'finalizing' || session.schema !== 'suite-session-v2' || Number(session.version) !== 2
                || session.finalizeOperationId !== opId) reject('A durable finalizing suite is required');
            const record = clone(session.finalizeRecord);
            const sequence = asArray(session.sequence);
            const results = asArray(session.results);
            const entries = asArray(record?.suiteEntries);
            if (!record || record.id !== id || record.sessionId !== id || record.operationId !== opId
                || record.metadata?.suiteSessionId !== id || !record.suiteMode || !sequence.length
                || sequence.length !== results.length || sequence.length !== entries.length
                || new Set(sequence.map(entry => entry.examId)).size !== sequence.length
                || new Set(results.map(entry => entry.examId)).size !== results.length) {
                reject('Invalid suite recovery identity or coverage');
            }
            if (session.finalizeSubmissionId && record.submissionId
                && session.finalizeSubmissionId !== record.submissionId) reject('Submission identity mismatch');
            if (command.submissionId && session.finalizeSubmissionId && command.submissionId !== session.finalizeSubmissionId) {
                reject('Original submission identity changed');
            }
            const timing = await readCollectionMeta(RECOVERY_KEYS.readingTiming);
            const seen = new Set();
            const answers = {};
            const comparison = {};
            let correct = 0;
            let total = 0;
            for (let i = 0; i < sequence.length; i++) {
                const source = sequence[i];
                const entry = entries[i];
                const result = results.find(item => item.examId === source.examId);
                const draft = session.draftsByExam?.[source.examId];
                if (!result || entry.examId !== source.examId || !result.answers || !result.answerComparison
                    || checksum(entry.answers) !== checksum(result.answers)
                    || checksum(entry.answerComparison) !== checksum(result.answerComparison)
                    || checksum(entry.scoreInfo) !== checksum(result.scoreInfo)
                    || entry.duration !== result.duration
                    || (draft?.answers && checksum(draft.answers) !== checksum(result.answers))) {
                    reject('Retained suite answers or score disagree');
                }
                for (const field of ['highlights', 'notes', 'noteOutlines', 'noteText', 'markedQuestions']) {
                    const retained = draft?.[field] ?? result[field] ?? result.rawData?.[field];
                    if (retained !== undefined && checksum(entry[field]) !== checksum(retained)) {
                        reject('Retained suite annotations disagree');
                    }
                }
                if (!Number.isSafeInteger(result.scoreInfo?.total) || result.scoreInfo.total <= 0
                    || !Number.isSafeInteger(result.scoreInfo.correct) || result.scoreInfo.correct < 0
                    || result.scoreInfo.correct > result.scoreInfo.total) reject('Invalid retained score');
                correct += result.scoreInfo.correct;
                total += result.scoreInfo.total;
                Object.entries(result.answers).forEach(([key, value]) => { answers[`${source.examId}::${key}`] = value; });
                Object.entries(result.answerComparison).forEach(([key, value]) => { comparison[`${source.examId}::${key}`] = value; });
                const retainedTiming = [entry.readingTiming, result.readingTiming, draft?.readingTiming];
                if (retainedTiming.every(value => value == null)) {
                    // Legacy passages may predate Reading timing. A live row still
                    // proves timing existed, so missing snapshots cannot bypass it.
                    if (timing.items.some(row => row.snapshot?.parentAttemptId === id
                        && (row.snapshot.examId === source.examId || row.snapshot.sequenceIndex === i))) {
                        reject('Retained passage timing is missing');
                    }
                    continue;
                }
                const accepted = requireReadingTiming(entry.readingTiming);
                const candidates = retainedTiming.filter(value => value != null).map(requireReadingTiming);
                if (seen.has(accepted.attemptId) || accepted.parentAttemptId !== id || accepted.sequenceIndex !== i
                    || accepted.examId !== source.examId) reject('Invalid retained passage identity');
                seen.add(accepted.attemptId);
                const provenance = [source.exam, source, entry.metadata, result.metadata, record.metadata]
                    .filter(value => hasOwn(value, 'libraryConfigurationId'));
                if (!provenance.length || provenance.some(value => value.libraryConfigurationId !== accepted.libraryConfigurationId)) {
                    reject('Retained passage source mismatch');
                }
                const row = timing.items.find(item => item.id === accepted.attemptId);
                if (!row || row.recordId || (row.finalizationOperationId && row.finalizationOperationId !== opId)) {
                    throw new AppDataError('TIMING_FINALIZED', 'Timing is missing or belongs to another completion', {
                        timingReason: row ? 'finalized-row-conflict' : 'missing-row'
                    });
                }
                const saved = requireReadingTiming(row.snapshot);
                for (const value of [saved, ...candidates]) {
                    if (value.attemptId !== accepted.attemptId || value.parentAttemptId !== id || value.sequenceIndex !== i
                        || !global.ReadingTiming.sameSource(value, accepted)) reject('Timing source or attempt mismatch');
                    if (value.writer !== accepted.writer) throw new AppDataError('TIMING_STALE_WRITER', 'Another writer owns the retained timing', { timingReason: 'writer-mismatch' });
                }
                candidates.sort((a, b) => a.revision - b.revision);
                const latest = candidates[candidates.length - 1];
                if (saved.revision > latest.revision) throw new AppDataError('TIMING_STALE_REVISION', 'Timing advanced after the accepted submission', { timingReason: 'stale-revision' });
                for (const value of [saved, ...candidates]) {
                    if (value.revision === latest.revision && checksum(value) !== checksum(latest)) {
                        reject('Conflicting retained timing revision');
                    }
                    validateTimingAdvance(value, latest);
                }
                if (session.finalizeRecoveryVersion === 1) {
                    if (row.finalizationOperationId !== opId || !accepted.frozen || checksum(saved) !== checksum(accepted)
                        || checksum(latest) !== checksum(accepted)) {
                        reject('Repaired finalization fence changed');
                    }
                    continue;
                }
                const frozen = { ...clone(latest), frozen: true, revision: latest.revision + 1 };
                requireReadingTiming(frozen);
                row.snapshot = frozen;
                row.finalizationOperationId = opId;
                row.updatedAt = nowIso();
                entry.readingTiming = clone(frozen);
                result.readingTiming = clone(frozen);
                if (draft) draft.readingTiming = clone(frozen);
            }
            if (record.correctAnswers !== correct || record.totalQuestions !== total
                || record.scoreInfo?.correct !== correct || record.scoreInfo?.total !== total
                || !Number.isFinite(record.scoreInfo?.accuracy)
                || Math.abs(record.scoreInfo.accuracy - correct / total) > 1e-9
                || record.scoreInfo.percentage !== Math.round(correct / total * 100)
                || checksum(record.answers) !== checksum(answers) || checksum(record.answerComparison) !== checksum(comparison)) {
                reject('Retained aggregate does not match its passages');
            }
            if (session.finalizeRecoveryVersion !== 1) {
                // Older snapshots omitted the receipt ID. A retransmission can
                // supply it; host-only recovery never invents a substitute ID.
                session.finalizeSubmissionId = session.finalizeSubmissionId || command.submissionId || null;
                if (session.finalizeSubmissionId) record.submissionId = session.finalizeSubmissionId;
                session.finalizeRecord = record;
                session.finalizeRecoveryVersion = 1;
                session.revision = (Number(session.revision) || 0) + 1;
                session.lastUpdate = Date.now();
                session.updatedAt = nowIso();
                // Both documents and the absence of the original completion are
                // checked inside one transaction. A late commit or writer wins
                // by invalidating this fence, never by losing its data.
                await kernel.mutate([
                    { logicalKey: RECOVERY_KEYS.activeSession, data: sessions.items, expectedRevision: sessions.revision },
                    { logicalKey: RECOVERY_KEYS.readingTiming, data: timing.items, expectedRevision: timing.revision }
                ], { operationId: `suite-repair:${id}:${session.revision}`,
                    uncommittedPractice: { recordId: id, operationId: opId } });
            }
            return { verified: true, operation: 'not-committed', operationId: opId,
                prepared: true, session: clone(session), record: clone(session.finalizeRecord) };
        } catch (error) {
            if (id && opId === `practice-suite:${id}:finalize`) {
                try {
                    const latest = await suiteCommitState(id, opId);
                    if (latest.operation === 'committed') return latest;
                    outcome = latest.operation;
                } catch (_) { outcome = 'unconfirmed'; }
            }
            operationFailures.set(error, outcome);
            throw error;
        }
    }
    async function mutateReadingTiming(value, acquire, savedSnapshot = null) {
        await ready;
        const snapshot = requireReadingTiming(value);
        const saved = savedSnapshot && requireReadingTiming(savedSnapshot);
        if (saved && (saved.attemptId !== snapshot.attemptId || !global.ReadingTiming.sameSource(saved, snapshot))) {
            throw new AppDataError('VALIDATION', 'Reading timing draft identity mismatch');
        }
        const key = RECOVERY_KEYS.readingTiming;
        return enqueueRecoveryMutation(key, () => retryMergeConflict({}, async () => {
            const current = await readCollectionMeta(key);
            const index = current.items.findIndex(item => item.id === snapshot.attemptId);
            const previous = index >= 0 ? current.items[index] : null;
            if (previous?.recordId || previous?.finalizationOperationId) {
                throw new AppDataError('TIMING_FINALIZED', 'Reading timing is sealed for submission', { timingReason: 'finalized-row-conflict' });
            }
            if (previous && !global.ReadingTiming.sameSource(previous.snapshot, snapshot)) {
                throw new AppDataError('VALIDATION', 'Reading timing source mismatch');
            }
            let next = clone(snapshot);
            if (acquire && previous) {
                next = requireReadingTiming(previous.snapshot);
                // A host draft can commit after the last periodic checkpoint.
                // Only the current writer's newer cumulative snapshot may advance it.
                if (saved?.writer === next.writer && saved.revision >= next.revision) {
                    if (saved.revision === next.revision && checksum(saved) !== checksum(next)) {
                        throw new AppDataError('VALIDATION', 'Conflicting Reading timing draft revision', { timingReason: 'snapshot-mismatch' });
                    }
                    validateTimingAdvance(next, saved);
                    next = clone(saved);
                }
                next.writer = snapshot.writer;
                next.revision++;
                if (!next.partialReasons.includes('recovery-tail')) next.partialReasons.push('recovery-tail');
            } else if (!acquire) {
                if (!previous || previous.snapshot.writer !== snapshot.writer) {
                    throw new AppDataError('TIMING_STALE_WRITER', 'Reading timing writer has changed', {
                        timingReason: previous ? 'writer-mismatch' : 'missing-row'
                    });
                }
                const before = requireReadingTiming(previous.snapshot);
                if (snapshot.revision < before.revision) throw new AppDataError('TIMING_STALE_REVISION', 'Stale Reading timing snapshot', { timingReason: 'stale-revision' });
                if (snapshot.revision === before.revision) {
                    if (checksum(snapshot) !== checksum(before)) throw new AppDataError('VALIDATION', 'Conflicting Reading timing revision', { timingReason: 'snapshot-mismatch' });
                    return clone(previous);
                }
                validateTimingAdvance(before, snapshot);
            }
            const item = { id: next.attemptId, snapshot: next, updatedAt: nowIso(), recordId: null };
            if (index >= 0) current.items[index] = item; else current.items.push(item);
            await kernel.mutate([{ logicalKey: key, data: current.items, expectedRevision: current.revision }],
                { operationId: randomId('reading-timing') });
            return clone(item);
        }));
    }
    async function sealReadingTiming(record, recordId, existing = {}, consumedChildren = new Set()) {
        const values = [record, ...asArray(record.suiteEntries)].map(value => global.ReadingTiming?.extract(value)).filter(Boolean);
        // Record immutability outlives the recovery journal's retention period.
        const savedValues = [existing, ...asArray(existing?.suiteEntries)].map(value => global.ReadingTiming?.extract(value)).filter(Boolean);
        for (const saved of savedValues) {
            if (!values.some(value => checksum(value) === checksum(saved))) {
                throw new AppDataError('TIMING_FINALIZED', 'Submitted Reading timing is immutable', { timingReason: 'finalized-row-conflict' });
            }
        }
        if (!values.length) return [];
        const key = RECOVERY_KEYS.readingTiming;
        const current = await readCollectionMeta(key);
        let changed = false;
        for (const value of values) {
            const item = current.items.find(entry => entry.id === value.attemptId);
            // Imported/historical records have no live writer to seal.
            if (!item) continue;
            if (item.recordId === recordId) {
                if (checksum(item.snapshot) !== checksum(value)) throw new AppDataError('TIMING_FINALIZED', 'Submitted Reading timing is immutable', { timingReason: 'finalized-row-conflict' });
                continue;
            }
            // Report the first failed invariant in this order, retaining the
            // legacy public code and the historical missing-row bypass above.
            const timingReason = item.recordId && !consumedChildren.has(item.recordId) ? 'finalized-row-conflict'
                : item.snapshot.writer !== value.writer ? 'writer-mismatch'
                : !value.frozen ? 'not-frozen'
                : checksum(item.snapshot) !== checksum(value) ? 'snapshot-mismatch' : null;
            if (timingReason) {
                throw new AppDataError('TIMING_STALE_WRITER', 'Submitted Reading timing does not match its saved writer', { timingReason });
            }
            item.recordId = recordId;
            item.updatedAt = nowIso();
            changed = true;
        }
        return changed ? [{ logicalKey: key, data: current.items, expectedRevision: current.revision }] : [];
    }
    const recovery = Object.freeze({
        windowSession,
        async acquireReadingTiming(value, savedSnapshot) { return mutateReadingTiming(value, true, savedSnapshot); },
        async saveReadingTiming(value) { return mutateReadingTiming(value, false); },
        async getReadingTiming(id) { return readRecovery('readingTiming', id); },
        async clear(options = {}) { return clearAllRecovery(options); },
        async listActiveSessions() { return readRecovery('activeSession'); },
        async getActiveSession(id) { return readRecovery('activeSession', id); },
        async saveActiveSession(value, options) { return saveRecovery('activeSession', value, options); },
        async completeActiveSession(id, options) { return discardRecovery('activeSession', id, options); },
        async discardActiveSession(id, options) { return discardRecovery('activeSession', id, options); },
        async listDrafts() { return readRecovery('draft'); },
        async getDraft(id) { return readRecovery('draft', id); },
        async saveDraft(value, options) { return saveRecovery('draft', value, options); },
        async discardDraft(id, options) { return discardRecovery('draft', id, options); },
        async listInterrupted() { return readRecovery('interrupted'); },
        async getInterrupted(id) { return readRecovery('interrupted', id); },
        async saveInterrupted(value, options) { return saveRecovery('interrupted', value, options); },
        async discardInterrupted(id, options) { return discardRecovery('interrupted', id, options); },
        async clearInterrupted(options = {}) { return clearRecovery('interrupted', options); },
        async listRejectedCompletions() { return readRecovery('rejectedCompletion'); },
        async getRejectedCompletion(id) { return readRecovery('rejectedCompletion', id); },
        async saveRejectedCompletion(value, options) { return saveRecovery('rejectedCompletion', value, options); },
        async discardRejectedCompletion(id, options) { return discardRecovery('rejectedCompletion', id, options); }
    });

    function isImportableEntry(entry) {
        return entry
            && entry.classification !== 'system'
            && entry.classification !== 'session'
            && entry.import !== 'ignore';
    }

    function isPlainImportObject(value) {
        return Boolean(value && typeof value === 'object' && !Array.isArray(value));
    }

    function fallbackCanonicalizeSnapshotJson(value, path = '$', ancestors = new Set()) {
        if (value === null || typeof value === 'string' || typeof value === 'boolean') return value;
        if (typeof value === 'number') {
            if (!Number.isFinite(value)) throw new AppDataError('VALIDATION', `Non-finite number at ${path}`, { path });
            return Object.is(value, -0) ? 0 : value;
        }
        if (typeof value !== 'object' || value === undefined || typeof value === 'bigint'
            || typeof value === 'function' || typeof value === 'symbol') {
            throw new AppDataError('VALIDATION', `Non-JSON value at ${path}`, { path, type: typeof value });
        }
        if (ancestors.has(value)) throw new AppDataError('VALIDATION', `Cyclic data at ${path}`, { path });
        const prototype = Object.getPrototypeOf(value);
        if (!Array.isArray(value) && prototype !== null) {
            const constructor = Object.prototype.hasOwnProperty.call(prototype, 'constructor')
                ? prototype.constructor
                : null;
            if (typeof constructor !== 'function' || constructor.name !== 'Object') {
                throw new AppDataError('VALIDATION', `Non-plain object at ${path}`, { path });
            }
        }
        if (typeof Reflect === 'object' && typeof Reflect.ownKeys === 'function'
            && Reflect.ownKeys(value).some((key) => typeof key === 'symbol')) {
            throw new AppDataError('VALIDATION', `Symbol-keyed property at ${path}`, { path });
        }
        ancestors.add(value);
        try {
            if (Array.isArray(value)) {
                const result = new Array(value.length);
                for (let index = 0; index < value.length; index += 1) {
                    if (!Object.prototype.hasOwnProperty.call(value, index)) {
                        throw new AppDataError('VALIDATION', `Sparse array entry at ${path}[${index}]`, { path });
                    }
                    const descriptor = Object.getOwnPropertyDescriptor(value, String(index));
                    if (!descriptor || descriptor.get || descriptor.set) {
                        throw new AppDataError('VALIDATION', `Accessor property at ${path}[${index}]`, { path });
                    }
                    result[index] = fallbackCanonicalizeSnapshotJson(descriptor.value, `${path}[${index}]`, ancestors);
                }
                return result;
            }
            const result = {};
            for (const key of Object.keys(value).sort()) {
                const descriptor = Object.getOwnPropertyDescriptor(value, key);
                if (!descriptor || descriptor.get || descriptor.set) {
                    throw new AppDataError('VALIDATION', `Accessor property at ${path}.${key}`, { path });
                }
                result[key] = fallbackCanonicalizeSnapshotJson(descriptor.value, `${path}.${key}`, ancestors);
            }
            return result;
        } finally { ancestors.delete(value); }
    }

    function canonicalizeSnapshotJson(value, path = '$') {
        return typeof kernelCanonicalizeJson === 'function'
            ? kernelCanonicalizeJson(value, path)
            : fallbackCanonicalizeSnapshotJson(value, path);
    }

    function snapshotValidation(message, details) {
        return new AppDataError('VALIDATION', message, details || {});
    }

    function assertSnapshotEnvelope(logicalKey, envelope) {
        const entry = catalog.get(logicalKey);
        try {
            if (typeof internals.validateEnvelope === 'function' && !internals.validateEnvelope(entry, envelope)) {
                throw snapshotValidation(`Invalid snapshot envelope: ${logicalKey}`, { logicalKey });
            }
        } catch (error) {
            if (error && error.code === 'VALIDATION') throw error;
            throw snapshotValidation(`Invalid snapshot envelope: ${logicalKey}`, {
                logicalKey,
                cause: error && error.message
            });
        }
        canonicalizeSnapshotJson(envelope, `$.envelopes.${logicalKey}`);
        if (!envelope || typeof envelope !== 'object' || Array.isArray(envelope)
            || Number(envelope.schemaVersion) !== Number(entry.schemaVersion)
            || !Number.isSafeInteger(Number(envelope.revision)) || Number(envelope.revision) < 1 || Number(envelope.revision) >= Number.MAX_SAFE_INTEGER
            || typeof envelope.operationId !== 'string' || !envelope.operationId.trim()
            || typeof envelope.updatedAt !== 'string' || !envelope.updatedAt.trim()
            || (envelope.state !== 'present' && envelope.state !== 'cleared')) {
            throw snapshotValidation(`Invalid snapshot envelope: ${logicalKey}`, { logicalKey });
        }
        const data = canonicalizeSnapshotJson(envelope.data, `$.envelopes.${logicalKey}.data`);
        if ((envelope.state === 'cleared' && data !== null)
            || (envelope.state === 'present' && !entry.validate(data))) {
            throw snapshotValidation(`Invalid snapshot envelope data: ${logicalKey}`, { logicalKey });
        }
        if (typeof envelope.checksum !== 'string' || envelope.checksum !== checksum(data)) {
            throw snapshotValidation(`Invalid snapshot envelope checksum: ${logicalKey}`, { logicalKey });
        }
        return envelope;
    }

    function assertSnapshotEntityRow(store, row) {
        const path = `$.entities.${store}`;
        canonicalizeSnapshotJson(row, path);
        if (!row || typeof row !== 'object' || Array.isArray(row)
            || typeof row.recordId !== 'string' || !row.recordId.trim()
            || !Number.isSafeInteger(Number(row.revision)) || Number(row.revision) < 1 || Number(row.revision) >= Number.MAX_SAFE_INTEGER
            || typeof row.operationId !== 'string' || !row.operationId.trim()
            || typeof row.updatedAt !== 'string' || !row.updatedAt.trim()) {
            throw snapshotValidation(`Invalid snapshot entity: ${store}`, { store, recordId: row && row.recordId || null });
        }
        const data = canonicalizeSnapshotJson(row.data, `${path}.${row.recordId}.data`);
        const identityField = store === 'practiceSummaries' ? 'id' : 'recordId';
        if (!isPlainImportObject(data)
            || typeof data[identityField] !== 'string'
            || data[identityField] !== row.recordId) {
            throw snapshotValidation(`Invalid snapshot entity identity: ${store}/${row.recordId}`, {
                store,
                recordId: row.recordId,
                identityField
            });
        }
        if (typeof row.checksum !== 'string' || row.checksum !== checksum(data)) {
            throw snapshotValidation(`Invalid snapshot entity checksum: ${store}/${row.recordId}`, {
                store,
                recordId: row.recordId
            });
        }
        if (typeof kernelValidateEntityRow === 'function') {
            try { kernelValidateEntityRow(store, row); }
            catch (error) {
                throw snapshotValidation(`Invalid snapshot entity: ${store}/${row.recordId}`, {
                    store,
                    recordId: row.recordId,
                    cause: error && error.message
                });
            }
        }
        return row;
    }

    function assertSnapshotPracticeEntitySets(entities) {
        const presentStores = PRACTICE_ENTITY_STORES.filter((store) => hasOwn(entities, store));
        if (!presentStores.length) return;
        if (presentStores.length !== PRACTICE_ENTITY_STORES.length) {
            throw snapshotValidation('Practice import entity layers must contain summaries, details, and annotations');
        }
        const expected = practiceEntityIds(entities.practiceSummaries);
        for (const store of PRACTICE_ENTITY_STORES.slice(1)) {
            const actual = practiceEntityIds(entities[store]);
            if (actual.size !== expected.size || Array.from(expected).some((recordId) => !actual.has(recordId))) {
                throw snapshotValidation('Practice import entity layers must contain the same recordIds', {
                    counts: Object.fromEntries(PRACTICE_ENTITY_STORES.map((name) => [name, practiceEntityIds(entities[name]).size]))
                });
            }
        }
    }

    function assertV2Snapshot(snapshot) {
        const parsed = canonicalizeSnapshotJson(snapshot, '$');
        if (!isPlainImportObject(parsed)
            || parsed.format !== 'ielts-atlas-data-v2'
            || Number(parsed.schemaVersion) !== Number(catalog.version)
            || !isPlainImportObject(parsed.envelopes)
            || !isPlainImportObject(parsed.entities)
            || (parsed.scope !== 'full' && parsed.scope !== 'partial')
            || typeof parsed.checksum !== 'string' || !parsed.checksum) {
            throw snapshotValidation('Snapshot is invalid');
        }
        for (const logicalKey of Object.keys(parsed.envelopes)) {
            if (!catalog.has(logicalKey)) throw snapshotValidation(`Unknown import key: ${logicalKey}`, { logicalKey });
            assertSnapshotEnvelope(logicalKey, parsed.envelopes[logicalKey]);
        }
        for (const [store, rows] of Object.entries(parsed.entities)) {
            if (!PRACTICE_ENTITY_STORES.includes(store) || !Array.isArray(rows)) {
                throw snapshotValidation(`Invalid import entity store: ${store}`, { store });
            }
            const ids = new Set();
            for (const row of rows) {
                assertSnapshotEntityRow(store, row);
                if (ids.has(row.recordId)) {
                    throw snapshotValidation(`Duplicate import entity: ${store}/${row.recordId}`, {
                        store,
                        recordId: row.recordId
                    });
                }
                ids.add(row.recordId);
            }
        }
        if (parsed.scope === 'full' && PRACTICE_ENTITY_STORES.some((store) => !hasOwn(parsed.entities, store))) {
            throw snapshotValidation('Full import is missing a practice entity layer');
        }
        assertSnapshotPracticeEntitySets(parsed.entities);
        if (parsed.checksum !== checksum({ envelopes: parsed.envelopes, entities: parsed.entities })) {
            throw snapshotValidation('Import checksum mismatch');
        }
        return parsed;
    }

    function isV2SnapshotShape(parsed) {
        return isPlainImportObject(parsed)
            && parsed.format === 'ielts-atlas-data-v2'
            && isPlainImportObject(parsed.envelopes)
            && isPlainImportObject(parsed.entities);
    }

    const POISONED_V2_WRAPPER_ALIASES = Object.freeze({
        'settings.values': Object.freeze(['exam_system_settings', 'exam_system_user_settings', 'exam_system_system_settings']),
        'vocab.userConfig': Object.freeze(['exam_system_vocab_user_config']),
        'achievements.manual': Object.freeze(['exam_system_user_achievements', 'exam_system_achievement_manual_state'])
    });
    const LIBRARY_IMPORT_KEYS = Object.freeze([
        'library.configurations',
        'library.importedIndexes',
        'library.activeConfigurationId'
    ]);

    function canonicalizeV2Import(parsed) {
        const warnings = [];
        const repairedKeys = [];
        const ignoredKeys = [];
        const envelopes = {};
        for (const [logicalKey, rawEnvelope] of Object.entries(parsed.envelopes)) {
            if (!catalog.has(logicalKey)) throw new AppDataError('VALIDATION', `Unknown import key: ${logicalKey}`);
            const envelope = clone(rawEnvelope);
            const data = envelope && envelope.state === 'present' ? envelope.data : null;
            if (logicalKey === 'library.activeConfigurationId' && String(data) === '[object Object]') {
                ignoredKeys.push(logicalKey);
                warnings.push('Skipped poisoned active library id');
                continue;
            }
            if (isPlainImportObject(data)
                && Object.prototype.hasOwnProperty.call(data, 'key')
                && Object.prototype.hasOwnProperty.call(data, 'value')
                && String(data.key || '').startsWith('exam_system_')) {
                const aliases = POISONED_V2_WRAPPER_ALIASES[logicalKey] || [];
                const decoded = aliases.includes(String(data.key)) ? internals.parseLegacyValue(data.value) : null;
                if (!isPlainImportObject(decoded)) {
                    ignoredKeys.push(logicalKey);
                    warnings.push(`Skipped mismatched legacy storage wrapper: ${logicalKey}`);
                    continue;
                }
                const overlay = Object.fromEntries(Object.entries(data)
                    .filter(([key]) => key !== 'key' && key !== 'value' && key !== 'timestamp'));
                envelope.data = Object.assign({}, decoded, overlay);
                envelope.checksum = checksum(envelope.data);
                repairedKeys.push(logicalKey);
                warnings.push(`Repaired legacy storage wrapper: ${logicalKey}`);
            }
            envelopes[logicalKey] = envelope;
        }

        if (parsed.scope === 'full') {
            const presentLibraryKeys = LIBRARY_IMPORT_KEYS.filter((key) => Object.prototype.hasOwnProperty.call(envelopes, key));
            if (presentLibraryKeys.length && presentLibraryKeys.length !== LIBRARY_IMPORT_KEYS.length) {
                for (const key of presentLibraryKeys) {
                    delete envelopes[key];
                    ignoredKeys.push(key);
                }
                warnings.push('Skipped incomplete library data');
            }
        }
        const exportableKeys = catalog.list()
            .filter((entry) => entry.export === true && isImportableEntry(entry))
            .map((entry) => entry.logicalKey);
        const missingKeys = parsed.scope === 'full'
            ? exportableKeys.filter((key) => key !== VOCAB_STUDY_SESSIONS_KEY && !hasOwn(envelopes, key))
            : [];
        const degraded = parsed.scope === 'full' && (missingKeys.length || ignoredKeys.length);
        return {
            envelopes,
            warnings,
            repairedKeys,
            ignoredKeys,
            missingKeys,
            declaredScope: parsed.scope,
            effectiveScope: degraded ? 'partial' : parsed.scope,
            trust: degraded ? 'degraded-partial' : (parsed.scope === 'full' ? 'trusted-full' : 'partial')
        };
    }

    function resolveImportReplaceFlags(options = {}) {
        const source = asObject(options);
        const practiceMode = String(source.practiceMode || source.mergeMode || '').toLowerCase();
        const replaceAll = source.replace === true;
        return {
            replaceDocuments: replaceAll,
            // Call sites (practiceRecorder / boot-fallbacks) pass practiceMode replace|merge.
            replacePractice: replaceAll || practiceMode === 'replace'
        };
    }

    function pickFirstRecordArray(candidates) {
        for (const candidate of asArray(candidates)) {
            if (Array.isArray(candidate.records) && candidate.records.some(isPlainImportObject)) {
                return { source: candidate.source, records: candidate.records };
            }
        }
        return null;
    }

    /**
     * Historical v1 export shapes (opensource / pre-AppData-v2):
     *   - practiceRecorder.exportData: { exportDate, version, practiceRecords, userStats }
     *   - DataBackupManager: { exportInfo, practiceRecords, userStats?, backups? }
     *   - BackupAPI dual schema: practice_records / practiceRecords (+ nested data.*)
     *   - bare array of records, or { records: [...] }
     * Recognition only — no dual backend and no local store migration.
     */
    function extractLegacyPracticeRecords(payload) {
        const sources = [];
        const add = (source, records) => {
            if (Array.isArray(records) && records.some(isPlainImportObject)) {
                sources.push({ source, records });
            }
        };

        if (Array.isArray(payload)) {
            add('(root array)', payload);
        } else if (isPlainImportObject(payload)) {
            const preferred = pickFirstRecordArray([
                { source: 'practice_records', records: payload.practice_records },
                { source: 'practiceRecords', records: payload.practiceRecords },
                { source: 'records', records: payload.records }
            ]);
            if (preferred) add(preferred.source, preferred.records);

            const data = isPlainImportObject(payload.data) ? payload.data : null;
            if (data) {
                const nested = pickFirstRecordArray([
                    { source: 'data.practice_records', records: data.practice_records },
                    { source: 'data.practiceRecords', records: data.practiceRecords }
                ]);
                if (nested) add(nested.source, nested.records);
                else if (isPlainImportObject(data.practice_records)) add('data.practice_records.data', data.practice_records.data);
                else if (isPlainImportObject(data.practiceRecords)) add('data.practiceRecords.data', data.practiceRecords.data);
                if (isPlainImportObject(data.exam_system_practice_records)) {
                    add('data.exam_system_practice_records.data', data.exam_system_practice_records.data);
                }
            }
            if (isPlainImportObject(payload.exam_system_practice_records)) {
                add('exam_system_practice_records.data', payload.exam_system_practice_records.data);
            }
        }

        const seen = new Set();
        const records = [];
        for (const entry of sources) {
            for (const item of asArray(entry.records)) {
                if (!isPlainImportObject(item)) continue;
                const identity = idOf(item, ['id', 'recordId', 'sessionId']);
                if (identity) {
                    if (seen.has(identity)) continue;
                    seen.add(identity);
                }
                records.push(item);
            }
        }
        return {
            records,
            sources: sources.map((entry) => entry.source)
        };
    }

    function entityRowFromLayer(recordId, data, operationId) {
        const payload = jsonValue(data, 'import practice entity');
        return {
            recordId: String(recordId),
            revision: 1,
            operationId: String(operationId || `import-${recordId}`),
            updatedAt: nowIso(),
            data: payload,
            checksum: checksum(payload)
        };
    }

    function convertLegacyPracticeImport(payload) {
        const extracted = extractLegacyPracticeRecords(payload);
        if (!extracted.records.length) {
            throw new AppDataError(
                'VALIDATION',
                'Import file is neither a v2 snapshot nor a recognizable v1 practice export'
            );
        }

        const entities = {
            practiceSummaries: [],
            practiceDetails: [],
            practiceAnnotations: []
        };
        const warnings = [];
        let skipped = 0;

        for (const raw of extracted.records) {
            try {
                const layers = splitPracticeRecord(raw);
                const recordId = layers.summary.id;
                const operationId = `import-v1-${recordId}`;
                entities.practiceSummaries.push(entityRowFromLayer(recordId, layers.summary, operationId));
                entities.practiceDetails.push(entityRowFromLayer(recordId, layers.detail, operationId));
                entities.practiceAnnotations.push(entityRowFromLayer(recordId, layers.annotations, operationId));
            } catch (error) {
                skipped += 1;
                warnings.push(`Skipped invalid practice record: ${error && error.message ? error.message : error}`);
            }
        }

        if (!entities.practiceSummaries.length) {
            throw new AppDataError('VALIDATION', 'Import file practice records could not be normalized');
        }

        const accepted = entities.practiceSummaries.length;
        return {
            format: 'v1',
            scope: 'partial',
            envelopes: {},
            entities,
            checksum: null,
            warnings,
            practiceSummary: {
                accepted,
                importedCount: accepted,
                skippedCount: skipped,
                sources: extracted.sources.slice()
            }
        };
    }

    function parseImportPayload(payload) {
        let rawParsed;
        try { rawParsed = typeof payload === 'string' ? JSON.parse(payload) : payload; }
        catch (error) {
            if (error instanceof AppDataError) throw error;
            throw new AppDataError('VALIDATION', 'Import payload is not valid JSON', { cause: error && error.message });
        }

        // Bare record arrays are a historical import convenience (UI file pickers).
        if (Array.isArray(rawParsed)) return convertLegacyPracticeImport(jsonValue(rawParsed, 'import payload'));
        if (!rawParsed || typeof rawParsed !== 'object') throw new AppDataError('VALIDATION', 'Import payload must be an object');

        if (isV2SnapshotShape(rawParsed)) {
            const parsed = assertV2Snapshot(rawParsed);
            const canonical = canonicalizeV2Import(parsed);
            return {
                format: 'v2',
                scope: canonical.effectiveScope,
                declaredScope: canonical.declaredScope,
                envelopes: canonical.envelopes,
                entities: parsed.entities,
                checksum: parsed.checksum,
                warnings: canonical.warnings,
                practiceSummary: null,
                repairedKeys: canonical.repairedKeys,
                ignoredKeys: canonical.ignoredKeys,
                missingKeys: canonical.missingKeys,
                trust: canonical.trust
            };
        }

        // Explicit but malformed v2 claims must not fall through to legacy parsers.
        if (rawParsed.format === 'ielts-atlas-data-v2') {
            throw new AppDataError('VALIDATION', 'Only valid v2 snapshots can be imported');
        }

        return convertLegacyPracticeImport(jsonValue(rawParsed, 'import payload'));
    }

    function collectionIdentityFields(logicalKey) {
        if (logicalKey === 'library.configurations') return ['id', 'key', 'configId'];
        if (logicalKey.startsWith('recovery.')) return ['id', 'sessionId', 'recordId'];
        if (logicalKey === 'backups.entries') return ['id'];
        if (logicalKey === 'vocab.words') return ['id', 'word', 'key'];
        if (logicalKey === 'vocab.readingVocabWords') return ['id', 'word'];
        if (logicalKey === 'vocab.readingBookshelfExams') return ['examId', 'id'];
        if (logicalKey === 'goals.items') return ['id', 'goalId'];
        return ['id', 'sessionId', 'recordId'];
    }

    function collectionIdentity(logicalKey, value) {
        if (logicalKey === REVIEW_PLANS_KEY && value && value.unit === 'article') {
            return articleReviewPlanId(value.libraryConfigurationId, value.examId);
        }
        if (logicalKey === 'vocab.readingVocabWords') {
            const word = value && (value.word || value.id);
            return word ? String(word).trim().toLowerCase() : idOf(value, ['id', 'word']);
        }
        if (logicalKey === 'vocab.readingBookshelfExams') {
            const examId = value && (value.examId || value.id);
            return examId ? String(examId).trim() : idOf(value, ['examId', 'id']);
        }
        const identity = idOf(value, collectionIdentityFields(logicalKey));
        return logicalKey === 'vocab.words' ? identity.trim().toLowerCase() : identity;
    }

    function mergeReviewPlan(existing, incoming) {
        const stored = asObject(existing);
        const imported = asObject(incoming);
        const merged = Object.assign({}, clone(stored), clone(imported));
        const storedState = safeReviewState(stored.reviewState);
        const importedState = safeReviewState(imported.reviewState);
        const storedScheduleTime = storedState.updatedAt;
        const importedScheduleTime = importedState.updatedAt;
        const scheduleSource = storedState && (!importedState || storedScheduleTime > importedScheduleTime)
            ? stored : imported;
        const storedCompletionTime = stored.latestCompletedAt;
        const importedCompletionTime = imported.latestCompletedAt;
        const replaySource = storedCompletionTime > importedCompletionTime
            ? stored : imported;
        const replayCompletedAt = replaySource === stored ? storedCompletionTime : importedCompletionTime;

        for (const field of ['recordId', 'entryIndex', 'summary']) {
            if (hasOwn(replaySource, field)) merged[field] = clone(replaySource[field]);
            else delete merged[field];
        }
        if (replayCompletedAt) merged.latestCompletedAt = replayCompletedAt;
        else delete merged.latestCompletedAt;
        if (hasOwn(scheduleSource, 'reviewState')) merged.reviewState = clone(scheduleSource.reviewState);
        else delete merged.reviewState;
        return merged;
    }

    function mergeCollection(existing, incoming, logicalKey) {
        const result = (logicalKey === REVIEW_PLANS_KEY ? currentReviewPlans(existing) : asArray(existing)).map(clone);
        const positions = new Map();
        result.forEach((item, index) => {
            const identity = collectionIdentity(logicalKey, item);
            if (identity) positions.set(identity, index);
        });
        for (const rawItem of (logicalKey === REVIEW_PLANS_KEY ? currentReviewPlans(incoming) : asArray(incoming))) {
            const item = jsonValue(rawItem, `${logicalKey} item`);
            const identity = collectionIdentity(logicalKey, item);
            if (!identity) throw new AppDataError('VALIDATION', `${logicalKey} import item has no stable identity`);
            const position = positions.get(identity);
            let mergedItem = logicalKey === 'vocab.words'
                ? preserveProgressPhonetics([item], position === undefined ? [] : [result[position]])[0]
                : item;
            if (logicalKey === 'vocab.readingBookshelfExams' && position !== undefined) {
                const existingRec = result[position] || {};
                mergedItem = Object.assign({}, existingRec, item, {
                    firstUsedAt: Math.min(Number(existingRec.firstUsedAt) || Date.now(), Number(item.firstUsedAt) || Date.now()),
                    lastOpenedAt: Math.max(Number(existingRec.lastOpenedAt) || 0, Number(item.lastOpenedAt) || 0)
                });
            } else if (logicalKey === 'vocab.readingVocabWords' && position !== undefined) {
                const existingWord = result[position] || {};
                mergedItem = Object.assign({}, existingWord, item, {
                    createdAt: Math.min(Number(existingWord.createdAt) || Date.now(), Number(item.createdAt) || Date.now()),
                    updatedAt: Math.max(Number(existingWord.updatedAt) || 0, Number(item.updatedAt) || 0)
                });
            } else if (logicalKey === REVIEW_PLANS_KEY && position !== undefined) {
                mergedItem = mergeReviewPlan(result[position], item);
            }
            if (position !== undefined) result[position] = mergedItem;
            else {
                positions.set(identity, result.length);
                result.push(mergedItem);
            }
        }
        return result;
    }

    function mergeVocabListPhonetics(existing, incoming) {
        const result = Object.assign({}, asObject(existing));
        Object.entries(asObject(incoming)).forEach(([listId, incomingValue]) => {
            const existingValue = result[listId];
            const existingWords = Array.isArray(existingValue)
                ? existingValue
                : asObject(existingValue).words;
            if (Array.isArray(incomingValue)) {
                result[listId] = preserveProgressPhonetics(incomingValue, existingWords);
                return;
            }
            if (incomingValue && typeof incomingValue === 'object') {
                const nextList = clone(incomingValue);
                if (Array.isArray(nextList.words)) {
                    nextList.words = preserveProgressPhonetics(nextList.words, existingWords);
                }
                result[listId] = nextList;
                return;
            }
            result[listId] = clone(incomingValue);
        });
        return result;
    }

    function mergeImportValue(entry, existing, incoming) {
        const policy = entry.import;
        if (policy === 'merge-by-id') return mergeCollection(existing, incoming, entry.logicalKey);
        if (policy === 'patch') {
            if (entry.logicalKey === VOCAB_STUDY_SESSIONS_KEY) {
                // An older backup must not replace a local round or reopen one that ended here.
                const local = asObject(existing);
                const recovered = Object.entries(asObject(incoming))
                    .filter(([listId]) => !hasOwn(local, listId))
                    .map(([listId, value]) => [listId, { id: randomId('study-import'), checkpoint: asObject(value).checkpoint ?? null }]);
                return { ...local, ...Object.fromEntries(recovered) };
            }
            if (entry.logicalKey === 'vocab.lists') {
                return mergeVocabListPhonetics(existing, incoming);
            }
            if (Array.isArray(existing) || Array.isArray(incoming)) {
                // Array-shaped keys should use merge-by-id; treat accidental patch as replace.
                return clone(incoming);
            }
            return Object.assign({}, asObject(existing), asObject(incoming));
        }
        if (policy === 'replace') return clone(incoming);
        throw new AppDataError('VALIDATION', `Unsupported import policy for ${entry.logicalKey}: ${policy}`);
    }

    async function currentEntitySnapshot() {
        const summaries = await kernel.listEntities('practiceSummaries', { withMeta: true });
        const result = {};
        for (const store of PRACTICE_ENTITY_STORES) {
            if (store === 'practiceSummaries') result[store] = summaries;
            else result[store] = (await Promise.all(summaries.map((summary) => kernel.readEntity(store, summary.recordId, { withMeta: true })))).filter(Boolean);
        }
        return result;
    }
    function practiceEntityIds(rows) {
        return new Set(asArray(rows).map((row) => String(row && row.recordId || '')).filter(Boolean));
    }
    function assertPracticeEntitySetsMatch(entities, message) {
        const expected = practiceEntityIds(entities.practiceSummaries);
        for (const store of PRACTICE_ENTITY_STORES.slice(1)) {
            const actual = practiceEntityIds(entities[store]);
            if (actual.size !== expected.size || Array.from(expected).some((recordId) => !actual.has(recordId))) {
                throw new AppDataError('VALIDATION', message || 'Practice import entity layers must contain the same recordIds', {
                    counts: Object.fromEntries(PRACTICE_ENTITY_STORES.map((name) => [name, practiceEntityIds(entities[name]).size]))
                });
            }
        }
    }
    async function createImportPlan(parsed, options = {}) {
        const { replaceDocuments, replacePractice } = resolveImportReplaceFlags(options);
        // Preserve local-only reading data before capturing revisions for any
        // reading collection this plan will install, including present arrays.
        const readingKeys = READING_DOCUMENT_KEYS.filter((key) => {
            const envelope = asObject(parsed.envelopes)[key];
            return (replaceDocuments && parsed.scope === 'full')
                || (envelope && (envelope.state === 'present' || replaceDocuments || options.applyClears === true));
        });
        await migrateLegacyReadingData({ required: true, logicalKeys: readingKeys });
        const snapshot = { format: 'ielts-atlas-data-v2', schemaVersion: catalog.version, scope: parsed.scope, envelopes: {}, entities: {} };
        const revisionToken = { documents: {}, entities: {}, entityEpochs: {} };
        const keys = []; const clearedKeys = [];
        const warnings = asArray(parsed.warnings).map(String);
        for (const [logicalKey, envelope] of Object.entries(asObject(parsed.envelopes))) {
            if (!catalog.has(logicalKey)) throw new AppDataError('VALIDATION', `Unknown import key: ${logicalKey}`);
            const entry = catalog.get(logicalKey); if (!isImportableEntry(entry)) continue;
            if (!internals.validateEnvelope(entry, envelope)) throw new AppDataError('VALIDATION', `Invalid import envelope: ${logicalKey}`);
            if (envelope.state === 'cleared' && !replaceDocuments && options.applyClears !== true) {
                warnings.push(`Skipped cleared import key in merge mode: ${logicalKey}`);
                continue;
            }
            const current = await kernel.read(logicalKey, { withMeta: true });
            revisionToken.documents[logicalKey] = current.envelope ? Number(current.envelope.revision) || 0 : 0;
            let next = envelope;
            if (!replaceDocuments && envelope.state === 'present') {
                next = internals.makeEnvelope(entry, mergeImportValue(entry, current.data, envelope.data), { operationId: randomId('import-merge') });
            }
            if (logicalKey === REVIEW_PLANS_KEY && next.state === 'present') {
                next = internals.makeEnvelope(entry, currentReviewPlans(next.data), { operationId: randomId('review-import') });
            }
            snapshot.envelopes[logicalKey] = next;
            keys.push(logicalKey);
            if (next.state === 'cleared') clearedKeys.push(logicalKey);
        }

        // A full replace mirrors all exportable user data. Missing physical
        // envelopes mean catalog defaults, represented here as explicit clears.
        if (replaceDocuments && parsed.scope === 'full') {
            for (const entry of catalog.list().filter((candidate) => candidate.export === true && isImportableEntry(candidate))) {
                if (entry.logicalKey === VOCAB_STUDY_SESSIONS_KEY) continue;
                if (Object.prototype.hasOwnProperty.call(snapshot.envelopes, entry.logicalKey)) continue;
                snapshot.envelopes[entry.logicalKey] = internals.makeEnvelope(entry, null, {
                    state: 'cleared',
                    operationId: randomId('import-clear')
                });
                keys.push(entry.logicalKey);
                clearedKeys.push(entry.logicalKey);
            }
        }

        if (replaceDocuments || options.applyClears === true) {
            await prepareStudySessionReplacement(snapshot, revisionToken, keys, clearedKeys, replaceDocuments);
        }
        await prepareReadingImport(parsed, snapshot, revisionToken, keys, clearedKeys, replaceDocuments);

        // Any successful practice import installs all three stores together. Merge
        // may update a subset only when the final recordId sets remain identical.
        const sourceStores = Object.keys(asObject(parsed.entities));
        let practiceExistingCount = null;
        let practiceIncomingCount = null;
        if (sourceStores.length) {
            if (replacePractice && PRACTICE_ENTITY_STORES.some((store) => !sourceStores.includes(store))) {
                throw new AppDataError('VALIDATION', 'Practice replace requires summaries, details, and annotations');
            }
            if (typeof kernel.getEntityRevisionEpochs === 'function') {
                revisionToken.entityEpochs = await kernel.getEntityRevisionEpochs();
            }
            const current = await currentEntitySnapshot();
            revisionToken.entities = Object.fromEntries(PRACTICE_ENTITY_STORES.map((store) => [store, Object.fromEntries(
                asArray(current[store]).map((row) => [String(row.recordId), Number(row.revision) || 0])
            )]));
            practiceExistingCount = asArray(current.practiceSummaries).length;
            practiceIncomingCount = asArray(parsed.entities.practiceSummaries).length;
            const existing = replacePractice
                ? Object.fromEntries(PRACTICE_ENTITY_STORES.map((store) => [store, []]))
                : current;
            for (const store of PRACTICE_ENTITY_STORES) {
                const rows = asArray(existing[store]).map(clone);
                const positions = new Map(rows.map((row, index) => [String(row.recordId), index]));
                for (const row of asArray(parsed.entities[store])) {
                    if (!row || !String(row.recordId || '')) throw new AppDataError('VALIDATION', `Invalid import entity: ${store}`);
                    const index = positions.get(String(row.recordId));
                    if (index === undefined) {
                        positions.set(String(row.recordId), rows.length);
                        rows.push(clone(row));
                    } else rows[index] = clone(row);
                }
                snapshot.entities[store] = rows;
            }
            assertPracticeEntitySetsMatch(snapshot.entities);
            // Restore current article plans only, with an owner in the final record set.
            // A history backup without plans does not enroll its old practice records.
            const planCurrent = await kernel.read(REVIEW_PLANS_KEY, { withMeta: true });
            // A merged document must retain the revision of the data it used.
            // A later read cannot make an already-stale merge safe to install.
            if (!hasOwn(revisionToken.documents, REVIEW_PLANS_KEY)) {
                revisionToken.documents[REVIEW_PLANS_KEY] = planCurrent.envelope?.revision || 0;
            }
            const importedPlans = snapshot.envelopes[REVIEW_PLANS_KEY]?.data;
            const plans = importedPlans === undefined ? (replacePractice ? [] : planCurrent.data) : importedPlans;
            const ownerIds = new Set(snapshot.entities.practiceSummaries.map(row => row.recordId));
            const validPlans = currentReviewPlans(plans).filter(plan => ownerIds.has(plan.recordId));
            for (const row of snapshot.entities.practiceAnnotations) {
                delete row.data.reviewState;
                for (const entry of Object.values(asObject(row.data.suiteEntries))) delete entry.reviewState;
                row.checksum = checksum(row.data);
            }
            snapshot.envelopes[REVIEW_PLANS_KEY] = internals.makeEnvelope(catalog.get(REVIEW_PLANS_KEY), validPlans, { operationId: randomId('review-import') });
            if (!keys.includes(REVIEW_PLANS_KEY)) keys.push(REVIEW_PLANS_KEY);
        }

        snapshot.checksum = checksum({ envelopes: snapshot.envelopes, entities: snapshot.entities });
        const practiceSummary = parsed.practiceSummary
            ? clone(parsed.practiceSummary)
            : (Object.prototype.hasOwnProperty.call(snapshot.entities, 'practiceSummaries')
                ? {
                    accepted: Number(practiceIncomingCount) || 0,
                    importedCount: Number(practiceIncomingCount) || 0,
                    skippedCount: 0,
                    existingCount: Number(practiceExistingCount) || 0,
                    incomingCount: Number(practiceIncomingCount) || 0,
                    finalCount: asArray(snapshot.entities.practiceSummaries).length,
                    removedCount: Math.max(0, (Number(practiceExistingCount) || 0)
                        - asArray(snapshot.entities.practiceSummaries).length)
                }
                : null);
        if (practiceSummary && practiceSummary.existingCount === undefined) {
            practiceSummary.existingCount = Number(practiceExistingCount) || 0;
            practiceSummary.incomingCount = Number(practiceIncomingCount) || Number(practiceSummary.importedCount) || 0;
            practiceSummary.finalCount = asArray(snapshot.entities.practiceSummaries).length;
            practiceSummary.removedCount = Math.max(0, practiceSummary.existingCount - practiceSummary.finalCount);
        }
        const destructive = clearedKeys.length > 0
            || Boolean(practiceSummary && Number(practiceSummary.removedCount) > 0);
        return {
            snapshot,
            keys,
            clearedKeys,
            warnings,
            practiceSummary,
            destructive,
            resetJournal: replaceDocuments && replacePractice,
            revisionToken,
            diagnostics: {
                format: parsed.format,
                replaceDocuments,
                replacePractice,
                declaredScope: parsed.declaredScope || parsed.scope,
                effectiveScope: parsed.scope,
                trust: parsed.trust || (parsed.format === 'v2' ? 'trusted-full' : 'degraded-partial'),
                missingKeys: clone(parsed.missingKeys || []),
                repairedKeys: clone(parsed.repairedKeys || []),
                ignoredKeys: clone(parsed.ignoredKeys || [])
            }
        };
    }
    async function createRestorePlan(backup) {
        const parsed = parseImportPayload(asObject(backup && backup.data));
        if (parsed.format !== 'v2') throw new AppDataError('VALIDATION', 'Only v2 snapshots can be restored from local backups');
        if (backup.checksum && backup.checksum !== parsed.checksum) throw new AppDataError('VALIDATION', 'Backup checksum mismatch');
        // Validate the target first, then finish intentional migration before
        // capturing the revision token used by the atomic snapshot install.
        await migrateLegacyReadingData({ required: true });
        return createImportPlan(parsed, { replace: true });
    }

    async function migrateLegacyReadingData({ required = false, logicalKeys } = {}) {
        // The versioned marker and recovered source bytes are committed in the
        // same transaction as the model. No later startup/export re-reads mirrors.
        if (Array.isArray(logicalKeys) && !logicalKeys.some((key) => READING_DOCUMENT_KEYS.includes(key))) return;
        try { await ensureReadingMigration(); }
        catch (error) {
            if (required) throw error;
            if (global.console && console.warn) console.warn('[AppData v2] legacy reading migration skipped:', error);
        }
    }

    function legacyReadingAt(value, fallback = '1970-01-01T00:00:00.000Z') {
        const parsed = typeof value === 'number' ? value : Date.parse(value);
        return Number.isFinite(parsed) ? new Date(parsed).toISOString() : fallback;
    }
    function legacyReadingSource(row) {
        const source = asObject(row && row.source);
        if ((source.kind === 'builtin' || source.kind === 'imported') && source.id) return source;
        return { kind: row && row.sourceKind === 'imported' ? 'imported' : 'builtin',
            id: String(row && (row.libraryId || row.sourceId) || 'default') };
    }
    function convertLegacyReading(snapshot, words, bookshelf, rejected = [], activityAt = null) {
        const model = readingModel(); let next = snapshot;
        for (const row of asArray(words)) {
            try {
                if (!row || typeof row.word !== 'string' || !row.word.trim()) throw new Error('Missing word');
                const at = activityAt || legacyReadingAt(row.createdAt);
                const highlights = asArray(row.highlights);
                const examIds = new Set([row.examId, ...highlights.map((item) => item && item.examId)].filter(Boolean).map(String));
                if (!examIds.size) throw new Error('Missing article identity');
                for (const examId of examIds) {
                    const command = { source: legacyReadingSource(row), article: { examId, title: String(row.examTitle || '') },
                        word: Object.assign({}, row, { word: row.word.trim(), meaning: String(row.meaning || '待补充释义') }), at, manual: true };
                    next = model.recordVisit(model.collect(next, command), command);
                    for (const highlight of highlights.filter((item) => String(item && item.examId || row.examId) === examId)) {
                        const quote = String(highlight.quote || highlight.text || row.word);
                        if (Number.isSafeInteger(highlight.startOffset) && Number.isSafeInteger(highlight.endOffset)
                            && highlight.endOffset - highlight.startOffset === quote.length) {
                            try {
                                next = model.collect(next, Object.assign({}, command, { manual: false, occurrence: {
                                    scopeId: String(highlight.scopeId || highlight.scope || 'passage'),
                                    contentVersion: String(highlight.contentVersion || 'legacy-v1'),
                                    startOffset: highlight.startOffset, endOffset: highlight.endOffset, quote,
                                    before: String(highlight.before || ''), after: String(highlight.after || '')
                                } }));
                            } catch (error) { rejected.push({ kind: 'occurrence', value: clone(highlight), reason: error.message }); }
                        } else rejected.push({ kind: 'occurrence', value: clone(highlight), reason: 'Missing exact selection anchor' });
                    }
                }
            } catch (error) { rejected.push({ kind: 'word', value: clone(row), reason: error.message }); }
        }
        for (const row of asArray(bookshelf)) {
            try {
                if (!row || !row.examId) throw new Error('Missing article identity');
                const command = { source: legacyReadingSource(row), article: { examId: String(row.examId),
                    title: String(row.examTitle || row.title || '') }, at: legacyReadingAt(row.firstUsedAt) };
                next = model.recordVisit(next, command);
                next = model.recordVisit(next, Object.assign({}, command, { at: legacyReadingAt(row.lastOpenedAt, command.at) }));
            } catch (error) { rejected.push({ kind: 'visit', value: clone(row), reason: error.message }); }
        }
        return next;
    }
    async function ensureReadingMigration() {
        if (!global.ReadingVocabularyModel) return; // Old non-reader test/embed bootstraps remain supported.
        return retryMergeConflict({}, async () => {
            const migration = await kernel.read('system.migrations', { withMeta: true });
            // The canonical V1 vocabulary must land before reading initialization
            // creates words/lists envelopes that become authoritative on reload.
            // Keep public reading and backup calls behind the same recovery fence.
            if (typeof internals.readLegacyValues === 'function'
                && asObject(asObject(migration.data).v1ToV2).status !== 'complete') {
                throw new AppDataError('BACKEND_UNAVAILABLE', 'Legacy vocabulary recovery is pending; reload before reading or saving vocabulary');
            }
            if (asObject(migration.data).readingVocabularyV1?.completed === true) return;
            const current = await readReadingDocuments();
            const recoverable = { localStorage: {}, documents: {}, rejected: [] };
            const values = {};
            for (const [logicalKey, storageKey] of Object.entries(READING_LEGACY_KEYS)) {
                const meta = current.metas[logicalKey];
                recoverable.documents[logicalKey] = clone(meta.data);
                let raw = null;
                if (global.localStorage) raw = global.localStorage.getItem(storageKey);
                if (raw !== null) recoverable.localStorage[storageKey] = raw;
                let parsed = null;
                try { parsed = raw === null ? null : JSON.parse(raw); }
                catch (_) { recoverable.rejected.push({ kind: 'storage', key: storageKey, reason: 'Invalid JSON' }); }
                if (raw !== null && !Array.isArray(parsed)) recoverable.rejected.push({ kind: 'storage', key: storageKey, reason: 'Unrecognized legacy payload' });
                values[logicalKey] = meta.envelope ? meta.data : (Array.isArray(parsed) ? parsed : []);
            }
            let next = current.snapshot;
            current.state.allowDefaultWordSeed = !current.metas['vocab.words'].envelope;
            if (!current.metas[READING_STATE_KEY].envelope) {
                next = convertLegacyReading(next, values['vocab.readingVocabWords'], values['vocab.readingBookshelfExams'], recoverable.rejected);
            }
            const changes = readingChanges(current, next, current.state);
            // Preserve recognizable prototype arrays for compatibility/export as
            // well as storing lossless originals in the recovery marker.
            for (const change of changes) if (hasOwn(values, change.logicalKey)) change.data = values[change.logicalKey];
            changes.push({ logicalKey: 'system.migrations', data: Object.assign({}, asObject(migration.data), {
                readingVocabularyV1: { version: 1, completed: true, completedAt: nowIso(), recoverable }
            }), expectedRevision: metaRevision(migration) });
            await kernel.mutate(changes, { operationId: randomId('migrate-reading') });
        }, 12);
    }

    async function refreshReadingMirrors(logicalKeys = Object.keys(READING_LEGACY_KEYS)) {
        for (const [logicalKey, storageKey] of Object.entries(READING_LEGACY_KEYS)) {
            if (!logicalKeys.includes(logicalKey)) continue;
            try {
                if (!global.localStorage) return;
                const current = await kernel.read(logicalKey, { withMeta: true });
                // Unknown prototype payloads remain recoverable in-place too.
                let recognized = true;
                const raw = global.localStorage.getItem(storageKey);
                if (raw !== null) { try { recognized = Array.isArray(JSON.parse(raw)); } catch (_) { recognized = false; } }
                if (recognized && current.envelope && Array.isArray(current.data)) {
                    global.localStorage.setItem(storageKey, JSON.stringify(current.data));
                }
            } catch (error) {
                if (global.console && console.warn) console.warn('[AppData v2] reading mirror refresh skipped:', error);
            }
        }
    }

    async function createBackup(options = {}, migrateReading = true) {
        await ready;
        if (migrateReading) await migrateLegacyReadingData({ required: true });
        const current = await readCollectionMeta('backups.entries');
        const mutation = optionsMutationOptions(options, 'backup-create', { id: options.id || null, type: options.type || 'manual' });
        const backupId = options.id || (options.operationId ? `backup_${checksum({ operationId: String(options.operationId) }).replace(/[^a-z0-9]/gi, '')}` : randomId('backup'));
        const existing = current.items.find((item) => String(item.id) === String(backupId));
        if (existing) {
            if (String(existing.operationId || '') === String(mutation.operationId)
                && String(existing.type || 'manual') === String(options.type || 'manual')) {
                return clone(existing);
            }
            throw new AppDataError('CONFLICT', `Backup id already exists: ${backupId}`, {
                backupId: String(backupId)
            });
        }
        const snapshot = await kernel.exportSnapshot();
        const backup = { id: backupId, operationId: mutation.operationId, timestamp: nowIso(), type: options.type || 'manual', version: 2, data: snapshot, size: JSON.stringify(snapshot).length, checksum: snapshot.checksum };
        current.items.unshift(backup);
        current.items = retainBackupEntries(current.items, 20, options.preserveIds);
        await kernel.mutate([{ logicalKey: 'backups.entries', data: current.items, expectedRevision: current.revision }], mutation);
        const committed = (await kernel.read('backups.entries')).find((item) => String(item.id) === String(backupId));
        return clone(committed || backup);
    }

    const backups = Object.freeze({
        onDataCommitted(listener) { return kernel.onCommitted(listener); },
        async getStorageIdentity() {
            await ready;
            // Installation-local, excluded from portable snapshots. A restored
            // snapshot must not make a rebuilt database impersonate the old one.
            for (let attempt = 0; attempt < 3; attempt++) {
                const meta = await kernel.read('system.migrations', { withMeta: true });
                if (typeof meta.data.storageIdentity === 'string' && meta.data.storageIdentity) return meta.data.storageIdentity;
                const identity = randomId('data-installation');
                try {
                    await kernel.mutate([{ logicalKey: 'system.migrations', data: Object.assign({}, meta.data, { storageIdentity: identity }),
                        expectedRevision: metaRevision(meta) }], { operationId: randomId('data-identity') });
                    return identity;
                } catch (error) {
                    if (error.code !== 'CONFLICT' || attempt === 2) throw error;
                }
            }
        },
        // Explicit recovery for a V1 folder discovered after migration. Never
        // poll old JSON files on an already migrated user's startup.
        async recoverLegacy() { await ready; await migrateLegacyData({ includeExternal: true }); },
        async getSettings() { await ready; return kernel.read('backups.settings'); },
        async setSettings(values, options = {}) { await ready; const current = await kernel.read('backups.settings', { withMeta: true }); return kernel.mutate([{ logicalKey: 'backups.settings', data: asObject(values), expectedRevision: current.envelope ? current.envelope.revision : 0 }], optionsMutationOptions(options, 'backup-settings', values)); },
        async getExportHistory() { await ready; return kernel.read('backups.exportHistory'); },
        async getImportHistory() { await ready; return kernel.read('backups.importHistory'); },
        async recordExport(entry, options = {}) { await ready; const current = await readCollectionMeta('backups.exportHistory'); current.items.unshift(Object.assign({ timestamp: nowIso() }, jsonValue(entry, 'backup export history entry'))); return kernel.mutate([{ logicalKey: 'backups.exportHistory', data: current.items.slice(0, 100), expectedRevision: current.revision }], optionsMutationOptions(options, 'backup-export-history', entry)); },
        async recordImport(entry, options = {}) { await ready; const current = await readCollectionMeta('backups.importHistory'); current.items.unshift(Object.assign({ timestamp: nowIso() }, jsonValue(entry, 'backup import history entry'))); return kernel.mutate([{ logicalKey: 'backups.importHistory', data: current.items.slice(0, 100), expectedRevision: current.revision }], optionsMutationOptions(options, 'backup-import-history', entry)); },
        async create(options = {}) {
            return createBackup(options);
        },
        async list() { await ready; return kernel.read('backups.entries'); },
        async delete(id, options = {}) { await ready; const current = await readCollectionMeta('backups.entries'); return kernel.mutate([{ logicalKey: 'backups.entries', data: current.items.filter((item) => String(item.id) !== String(id)), expectedRevision: current.revision }], optionsMutationOptions(options, 'backup-delete', { id: String(id) })); },
        async export(options = {}) {
            await ready;
            if ((options.backupId === undefined || options.backupId === null)
                && (!Array.isArray(options.domains) || options.domains.includes('vocab'))) {
                await migrateLegacyReadingData({ required: true });
            }
            if (options.backupId !== undefined && options.backupId !== null) {
                const backupId = String(options.backupId);
                const stored = asArray(await kernel.read('backups.entries'))
                    .find((item) => String(item && item.id) === backupId);
                if (!stored) throw new AppDataError('VALIDATION', `Unknown backup: ${backupId}`);
                const validatedSnapshot = assertV2Snapshot(stored.data);
                const portable = jsonValue(stored, 'stored backup export');
                if (!portable.data || typeof portable.checksum !== 'string'
                    || portable.checksum !== validatedSnapshot.checksum
                    || portable.data.checksum !== validatedSnapshot.checksum) {
                    throw new AppDataError('VALIDATION', `Backup checksum mismatch: ${backupId}`);
                }
                return portable;
            }
            if (Array.isArray(options.domains)) {
                if (!options.domains.length) throw new AppDataError('VALIDATION', 'backups.export domains cannot be empty');
                const domains = new Set(options.domains.map(String));
                const knownDomains = new Set(catalog.list().map((entry) => entry.owner));
                knownDomains.add('practice');
                const unknown = Array.from(domains).filter((domain) => !knownDomains.has(domain));
                if (unknown.length) throw new AppDataError('VALIDATION', `Unknown backup export domain: ${unknown[0]}`);
                const logicalKeys = catalog.list()
                    .filter((entry) => domains.has(entry.owner) && entry.export === true)
                    .map((entry) => entry.logicalKey);
                const includesPractice = domains.has('practice');
                if (!logicalKeys.length && !includesPractice) {
                    throw new AppDataError('VALIDATION', 'backups.export domains select no exportable data');
                }
                const snapshot = await kernel.exportSnapshot(Object.assign(
                    { logicalKeys },
                    includesPractice ? {} : { entityStores: [] }
                ));
                assertV2Snapshot(snapshot);
                return snapshot;
            }
            const snapshot = await kernel.exportSnapshot();
            assertV2Snapshot(snapshot);
            return snapshot;
        },
        validateSnapshot(snapshot) {
            try {
                assertV2Snapshot(snapshot);
                return true;
            } catch (_) {
                return false;
            }
        },
        async previewImport(payload, options = {}) {
            await ready;
            const parsed = parseImportPayload(payload);
            const prepared = await createImportPlan(parsed, options);
            const planId = randomId('import-plan');
            const cutoff = Date.now() - (30 * 60 * 1000);
            for (const [id, existing] of importPlans) {
                if (Date.parse(existing.createdAt) < cutoff || importPlans.size >= 20) importPlans.delete(id);
            }
            const plan = { id: planId, format: parsed.format, scope: parsed.scope, keys: prepared.keys, clearedKeys: prepared.clearedKeys, warnings: prepared.warnings, createdAt: nowIso(), snapshot: prepared.snapshot, practiceSummary: prepared.practiceSummary, diagnostics: prepared.diagnostics, destructive: prepared.destructive, resetJournal: prepared.resetJournal, revisionToken: prepared.revisionToken, signature: checksum(prepared.snapshot) };
            importPlans.set(planId, plan); return { id: planId, format: plan.format, scope: plan.scope, keys: plan.keys, clearedKeys: clone(plan.clearedKeys), warnings: clone(plan.warnings), createdAt: plan.createdAt, practice: clone(plan.practiceSummary), diagnostics: clone(plan.diagnostics), destructive: plan.destructive };
        },
        async commitImport(planId, options = {}) {
            let attempted = false;
            let receipt = null;
            try {
                await ready; const plan = importPlans.get(String(planId)); if (!plan) throw new AppDataError('VALIDATION', `Unknown import plan: ${planId}`);
                if (plan.destructive && options.confirmDestructive !== true) {
                    throw new AppDataError('VALIDATION', 'Destructive import requires explicit confirmation');
                }
                // Mirrors may arrive after preview, including callers without a
                // safety backup. Keep the reviewed token: a late successful migration
                // changes its revision and requires a new preview instead of data loss.
                await migrateLegacyReadingData({ required: true, logicalKeys: Object.keys(plan.snapshot.envelopes) });
                const mutation = optionsMutationOptions(options, 'import-commit', {
                    planId: plan.id,
                    signature: plan.signature
                }, { warnings: plan.warnings });
                attempted = true;
                receipt = await kernel.installSnapshot(plan.snapshot, Object.assign({}, mutation, {
                    resetJournal: plan.resetJournal === true,
                    expectedRevisionToken: plan.revisionToken
                }));
                importPlans.delete(String(planId));
                await refreshReadingMirrors(Object.keys(plan.snapshot.envelopes));
                return Object.assign({}, receipt, plan.practiceSummary || {}, { practice: clone(plan.practiceSummary) });

            } catch (error) {
                rememberOperationFailure(error, attempted, receipt);
                throw error;
            }
        },
        async restore(id, options = {}) {
            await ready; const backup = (await kernel.read('backups.entries')).find((item) => String(item.id) === String(id));
            if (!backup) throw new AppDataError('VALIDATION', `Unknown backup: ${id}`);
            const prepared = await createRestorePlan(backup);
            const restoreMutation = optionsMutationOptions(options, 'backup-restore', {
                backupId: String(id),
                checksum: backup.checksum || checksum(backup.data)
            }, { resetJournal: true });
            const preRestoreOperationId = `${restoreMutation.operationId}:pre-restore`;
            const preRestoreBackupId = `pre_restore_${checksum({
                operationId: restoreMutation.operationId,
                backupId: String(id),
                checksum: backup.checksum || checksum(backup.data)
            }).replace(/[^a-z0-9]/gi, '')}`;
            // The safety backup must not mutate targets covered by the plan token.
            const preRestoreBackup = await createBackup({
                id: preRestoreBackupId,
                operationId: preRestoreOperationId,
                type: 'pre-restore',
                preserveIds: [String(id)]
            }, false);
            const receipt = await kernel.installSnapshot(prepared.snapshot, Object.assign({}, restoreMutation, {
                resetJournal: prepared.resetJournal === true,
                expectedRevisionToken: prepared.revisionToken
            }));
            await refreshReadingMirrors(Object.keys(prepared.snapshot.envelopes));
            return Object.assign({}, receipt, { preRestoreBackupId: preRestoreBackup.id });
        }
    });

    let vocabMutationTail = Promise.resolve();
    function enqueueVocabMutation(task) {
        const result = vocabMutationTail.then(task, task);
        vocabMutationTail = result.catch(() => undefined);
        return result;
    }
    function retryVocabMutation(options, task) {
        return enqueueVocabMutation(() => retryMergeConflict(options, task));
    }

    async function prepareStudySessionReplacement(snapshot, revisionToken, keys, clearedKeys, replaceDocuments) {
        const envelopes = snapshot.envelopes;
        const replaces = (key) => envelopes[key] && (replaceDocuments || envelopes[key].state === 'cleared');
        const replacesSessions = replaces(VOCAB_STUDY_SESSIONS_KEY);
        const incoming = envelopes[VOCAB_STUDY_SESSIONS_KEY];
        const replacesDefault = replaces('vocab.words');
        const replacesNamed = replaces('vocab.lists');
        if (!replacesSessions && !replacesDefault && !replacesNamed) return;

        const current = await kernel.read(VOCAB_STUDY_SESSIONS_KEY, { withMeta: true });
        if (!hasOwn(revisionToken.documents, VOCAB_STUDY_SESSIONS_KEY)) {
            revisionToken.documents[VOCAB_STUDY_SESSIONS_KEY] = metaRevision(current);
        }
        const sessions = { ...asObject(current.data) };
        const imported = asObject(incoming?.data);
        const affected = new Set(replacesSessions ? [...Object.keys(sessions), ...Object.keys(imported)] : []);
        if (replacesDefault) affected.add('default');
        if (replacesNamed) {
            const named = await kernel.read('vocab.lists');
            for (const id of [...Object.keys(named), ...Object.keys(asObject(envelopes['vocab.lists'].data)), ...Object.keys(sessions)]) {
                if (id !== 'default') affected.add(id);
            }
        }
        const replacements = Array.from(affected, (listId) => {
            const checkpoint = replacesSessions ? (asObject(imported[listId]).checkpoint ?? null) : null;
            if (sessions[listId]?.checkpoint && !checkpoint && !clearedKeys.includes(VOCAB_STUDY_SESSIONS_KEY)) {
                clearedKeys.push(VOCAB_STUDY_SESSIONS_KEY);
            }
            return [listId, { id: randomId('study-restore'), checkpoint }];
        });
        const next = { ...sessions, ...imported, ...Object.fromEntries(replacements) };
        envelopes[VOCAB_STUDY_SESSIONS_KEY] = internals.makeEnvelope(catalog.get(VOCAB_STUDY_SESSIONS_KEY), next, {
            operationId: randomId('study-restore')
        });
        if (!keys.includes(VOCAB_STUDY_SESSIONS_KEY)) keys.push(VOCAB_STUDY_SESSIONS_KEY);
    }

    async function studySessionChange(listId, update, id) {
        const current = await kernel.read(VOCAB_STUDY_SESSIONS_KEY, { withMeta: true });
        const sessions = asObject(current.data);
        const currentId = sessions[listId]?.id ?? null;
        if (hasOwn(update, 'previousId') && currentId !== update.previousId && currentId !== id) {
            throw new AppDataError('CONFLICT', '学习进度已在其他页面更新');
        }
        if (update.checkpoint !== null) assertObject(update.checkpoint, 'Vocabulary checkpoint must be an object');
        return {
            logicalKey: VOCAB_STUDY_SESSIONS_KEY,
            data: { ...sessions, [listId]: { id, checkpoint: update.checkpoint } },
            expectedRevision: metaRevision(current),
            previouslyCommitted: currentId === id
        };
    }

    function checkStudyWord(word, observed) {
        if (!word || String(word.word || '').trim() !== observed.word
            || global.VocabScheduler.reviewVersion(word) !== observed.reviewVersion) {
            throw new AppDataError('CONFLICT', '这个单词的复习进度已更新');
        }
    }

    const READING_STATE_KEY = 'vocab.readingState';
    const READING_DOCUMENT_KEYS = ['vocab.words', 'vocab.lists', READING_STATE_KEY,
        'vocab.readingVocabWords', 'vocab.readingBookshelfExams'];
    function readingModel() {
        const model = global.ReadingVocabularyModel;
        if (!model) throw new AppDataError('INITIALIZATION_BLOCKED', 'ReadingVocabularyModel is required');
        return model;
    }
    function emptyReadingState(generation = 'initial') {
        return { schemaVersion: 1, generation, reading: readingModel().createSnapshot().reading,
            tombstones: { articles: {}, visits: {}, terms: {}, canonicalTerms: {}, associations: {}, occurrences: {}, all: null } };
    }
    function normalizeReadingState(value) {
        if (!value || !Object.keys(value).length) return emptyReadingState();
        if (value.schemaVersion !== 1 || !value.reading || typeof value.generation !== 'string') {
            throw new AppDataError('VALIDATION', 'Unsupported reading persistence state');
        }
        const result = Object.assign(emptyReadingState(value.generation), clone(value), {
            tombstones: Object.assign(emptyReadingState().tombstones, clone(asObject(value.tombstones)))
        });
        const validStamp = (stamp) => stamp && typeof stamp.at === 'string' && Number.isFinite(Date.parse(stamp.at))
            && new Date(stamp.at).toISOString() === stamp.at && Number.isSafeInteger(stamp.revision) && stamp.revision >= 0;
        for (const [table, rows] of Object.entries(result.tombstones)) {
            if (table === 'all') {
                if (rows !== null && !validStamp(rows)) throw new AppDataError('VALIDATION', 'Invalid reading deletion fence');
            } else if (!rows || typeof rows !== 'object' || Array.isArray(rows) || Object.values(rows).some((stamp) => !validStamp(stamp))) {
                throw new AppDataError('VALIDATION', `Invalid reading ${table} deletion fences`);
            }
        }
        return result;
    }
    const metaRevision = (meta) => Number(meta && meta.envelope && meta.envelope.revision) || 0;
    async function readReadingDocuments({ includeMirrors = true } = {}) {
        // Every canonical vocabulary mutation also checks/increments readingState.
        // Read that fence twice so a split readonly read never exposes mixed owners.
        for (let attempt = 0; attempt < 12; attempt += 1) {
            const before = await kernel.read(READING_STATE_KEY, { withMeta: true });
            const keys = includeMirrors ? READING_DOCUMENT_KEYS : ['vocab.words', 'vocab.lists', READING_STATE_KEY];
            const values = await Promise.all(keys.filter((key) => key !== READING_STATE_KEY)
                .map(async (key) => [key, await kernel.read(key, { withMeta: true })]));
            const after = await kernel.read(READING_STATE_KEY, { withMeta: true });
            if (metaRevision(before) !== metaRevision(after)) continue;
            const metas = Object.fromEntries(values.concat([[READING_STATE_KEY, after]]));
            const state = normalizeReadingState(after.data);
            const snapshot = readingModel().createSnapshot({ words: metas['vocab.words'].data,
                lists: metas['vocab.lists'].data, reading: state.reading });
            return { metas, state, snapshot, revision: metaRevision(after), generation: state.generation };
        }
        throw new AppDataError('CONFLICT', 'Vocabulary changed repeatedly while reading; retry');
    }
    function readingResult(current) {
        return { snapshot: clone(current.snapshot), revision: current.revision, generation: current.generation };
    }
    function readingActivityClock(snapshot, state) {
        const timestamps = [state.clockAt];
        for (const table of ['articles', 'terms', 'associations', 'occurrences', 'visits']) {
            for (const row of snapshot.reading[table]) timestamps.push(row.updatedAt, row.createdAt, row.lastVisitedAt);
        }
        for (const [table, rows] of Object.entries(state.tombstones)) {
            if (table === 'all') timestamps.push(rows && rows.at);
            else for (const stamp of Object.values(rows)) timestamps.push(stamp.at);
        }
        return timestamps.reduce((latest, at) => Math.max(latest, Date.parse(at || '') || 0), 0);
    }
    function mergeReadingTombstones(existing, incoming) {
        const result = clone(existing);
        const latest = (left, right) => !left ? right : !right ? left
            : String(left.at) >= String(right.at) ? left : right;
        for (const table of ['articles', 'visits', 'terms', 'canonicalTerms', 'associations', 'occurrences']) {
            for (const [id, stamp] of Object.entries(asObject(incoming[table]))) {
                result[table][id] = clone(latest(result[table][id], stamp));
            }
        }
        result.all = clone(latest(result.all, incoming.all));
        return result;
    }
    function applyReadingTombstones(snapshot, tombstones) {
        let next = clone(snapshot);
        const deleted = (stamp, at) => stamp && String(stamp.at) >= String(at);
        for (const [termId, stamp] of Object.entries(tombstones.canonicalTerms)) {
            const term = next.reading.terms.find((row) => row.id === termId);
            if (!term || deleted(stamp, term.createdAt)) next = readingModel().deleteCanonicalTerm(next, { termId });
        }
        next.reading.associations = next.reading.associations.filter((row) => ![
            tombstones.all, tombstones.articles[row.articleId], tombstones.terms[row.termId], tombstones.associations[row.id]
        ].some((stamp) => deleted(stamp, row.updatedAt)));
        const associations = new Set(next.reading.associations.map((row) => row.id));
        next.reading.occurrences = next.reading.occurrences.filter((row) => associations.has(row.associationId)
            && !deleted(tombstones.occurrences[row.id], row.updatedAt));
        next.reading.associations = next.reading.associations.filter((row) => row.manual
            || next.reading.occurrences.some((occurrence) => occurrence.associationId === row.id));
        next.reading.visits = next.reading.visits.filter((row) => !deleted(tombstones.visits[row.articleId], row.lastVisitedAt));
        readingModel().validate(next);
        return next;
    }
    async function prepareReadingImport(parsed, target, revisionToken, keys, clearedKeys, replace) {
        if (!global.ReadingVocabularyModel) return;
        const incomingEnvelopes = asObject(parsed.envelopes);
        const hasReading = [READING_STATE_KEY, ...Object.keys(READING_LEGACY_KEYS)]
            .some((key) => hasOwn(target.envelopes, key));
        const hasOwners = ['vocab.words', 'vocab.lists'].some((key) => hasOwn(target.envelopes, key));
        if (!hasReading && !hasOwners) return;
        const current = await readReadingDocuments(); const model = readingModel();
        const value = (envelopes, key, fallback) => {
            const envelope = envelopes[key];
            return !envelope ? fallback : envelope.state === 'cleared' ? catalog.get(key).defaultValue() : envelope.data;
        };
        const native = incomingEnvelopes[READING_STATE_KEY];
        let state; let next;
        if (hasReading) {
            let incomingState = normalizeReadingState(value(incomingEnvelopes, READING_STATE_KEY, {}));
            let incoming = model.createSnapshot({
                words: value(incomingEnvelopes, 'vocab.words', replace && parsed.scope !== 'full' ? current.snapshot.words : []),
                lists: value(incomingEnvelopes, 'vocab.lists', replace && parsed.scope !== 'full' ? current.snapshot.lists : {}),
                reading: incomingState.reading
            });
            if (!native) {
                incoming = convertLegacyReading(incoming,
                    value(incomingEnvelopes, 'vocab.readingVocabWords', replace && parsed.scope !== 'full' ? current.metas['vocab.readingVocabWords'].data : []),
                    value(incomingEnvelopes, 'vocab.readingBookshelfExams', replace && parsed.scope !== 'full' ? current.metas['vocab.readingBookshelfExams'].data : []));
            }
            if (replace) {
                next = incoming; state = incomingState;
                state.generation = randomId('reading-replace');
            } else {
                state = clone(current.state);
                state.tombstones = mergeReadingTombstones(state.tombstones, incomingState.tombstones);
                // Filter each history before union: an old backup must not lower
                // a deliberately recollected term's creation clock below deletion.
                next = model.merge(applyReadingTombstones(current.snapshot, state.tombstones),
                    applyReadingTombstones(incoming, state.tombstones));
                next = applyReadingTombstones(next, state.tombstones);
            }
        } else {
            state = clone(current.state);
            const ownerValue = (key, stored) => {
                if (!hasOwn(target.envelopes, key)) return stored;
                const envelope = incomingEnvelopes[key];
                if (!replace && envelope && envelope.state === 'present') {
                    return mergeImportValue(catalog.get(key), stored, envelope.data);
                }
                return value(target.envelopes, key, stored);
            };
            next = model.createSnapshot({ words: ownerValue('vocab.words', current.snapshot.words),
                lists: ownerValue('vocab.lists', current.snapshot.lists), reading: state.reading });
        }
        // Imported revisions belong to another snapshot/installation. Install a
        // new local epoch and rebase every fence to this transaction's revision.
        state.generation = randomId('reading-import');
        const stamps = Object.entries(state.tombstones).flatMap(([table, rows]) => table === 'all' ? (rows ? [rows] : []) : Object.values(rows));
        for (const stamp of stamps) stamp.revision = current.revision + 1;
        state.clockAt = [state.clockAt, ...stamps.map((stamp) => stamp.at)].filter(Boolean).sort().pop() || nowIso();
        state.allowDefaultWordSeed = false;
        const changes = readingChanges(current, next, state);
        for (const change of changes) {
            revisionToken.documents[change.logicalKey] = metaRevision(current.metas[change.logicalKey]);
            // Legacy-only backups retain their original portable arrays. New
            // model backups derive compatibility arrays from the merged graph.
            if (!native && hasOwn(READING_LEGACY_KEYS, change.logicalKey) && target.envelopes[change.logicalKey]) {
                const incoming = incomingEnvelopes[change.logicalKey];
                if (!replace && incoming && incoming.state === 'present') {
                    target.envelopes[change.logicalKey] = internals.makeEnvelope(catalog.get(change.logicalKey),
                        mergeImportValue(catalog.get(change.logicalKey), current.metas[change.logicalKey].data, incoming.data),
                        { operationId: randomId('import-reading-compatibility') });
                }
                continue;
            }
            target.envelopes[change.logicalKey] = internals.makeEnvelope(catalog.get(change.logicalKey), change.data,
                { operationId: randomId('import-reading') });
            if (!keys.includes(change.logicalKey)) keys.push(change.logicalKey);
            const clearIndex = clearedKeys.indexOf(change.logicalKey);
            if (clearIndex >= 0) clearedKeys.splice(clearIndex, 1);
        }
    }
    function readingProjection(snapshot, { includeWords = true } = {}) {
        const model = readingModel();
        const query = includeWords ? model.query(snapshot) : { terms: [] };
        const articles = new Map(snapshot.reading.articles.map((row) => [row.id, row]));
        const sources = new Map(snapshot.reading.sources.map((row) => [row.id, row]));
        const words = query.terms.map((row) => {
            const first = articles.get(row.associations[0].articleId);
            return Object.assign({}, clone(row.word), { id: row.term.id, termId: row.term.id,
                wordRef: row.wordRef, examId: first.examId, examTitle: first.title,
                associations: row.associations, occurrences: row.occurrences,
                highlights: row.occurrences.map((occurrence) => {
                    const association = row.associations.find((item) => item.id === occurrence.associationId);
                    const article = articles.get(association.articleId);
                    return Object.assign({}, occurrence, { examId: article.examId,
                        articleId: article.id, scope: occurrence.scopeId, text: occurrence.quote });
                }) });
        });
        const bookshelf = snapshot.reading.visits.map((visit) => {
            const article = articles.get(visit.articleId); const source = sources.get(article.sourceId);
            return { id: article.id, articleId: article.id, examId: article.examId, examTitle: article.title,
                source: { kind: source.kind, id: source.libraryId },
                firstUsedAt: Date.parse(visit.firstVisitedAt), lastOpenedAt: Date.parse(visit.lastVisitedAt) };
        });
        return { words, bookshelf };
    }
    function readingChanges(current, snapshot, state, { visitOnly = false } = {}) {
        state.reading = snapshot.reading;
        // All owner mutations check/increment readingState. Its CAS fence is
        // sufficient for a visit which changes neither canonical words nor
        // relationships; rewriting those large documents adds no protection.
        const oldTitles = new Map(current.snapshot.reading.articles.map(row => [row.id, row.title]));
        const includeWords = !visitOnly || snapshot.reading.articles.some(row => oldTitles.has(row.id) && oldTitles.get(row.id) !== row.title);
        const projection = readingProjection(snapshot, { includeWords });
        const values = { 'vocab.words': snapshot.words, 'vocab.lists': snapshot.lists,
            [READING_STATE_KEY]: state, 'vocab.readingVocabWords': projection.words,
            'vocab.readingBookshelfExams': projection.bookshelf };
        const keys = visitOnly ? [READING_STATE_KEY, 'vocab.readingBookshelfExams']
            .concat(includeWords ? ['vocab.readingVocabWords'] : []) : READING_DOCUMENT_KEYS;
        return keys.map((logicalKey) => ({ logicalKey, data: values[logicalKey],
            expectedRevision: metaRevision(current.metas[logicalKey]) }));
    }
    function tombstoneRevision(value) { return Number(value && value.revision) || 0; }
    function assertFreshReadingIntent(current, type, command, observed) {
        if (observed.generation !== current.generation) {
            throw new AppDataError('CONFLICT', 'Reading data was replaced; reload before saving');
        }
        if (type !== 'collect' && type !== 'recordVisit') return;
        const model = readingModel(); const tombstones = current.state.tombstones;
        const articleId = model.articleId(command.source, command.article.examId);
        const fences = type === 'collect' ? [tombstones.all, tombstones.articles[articleId], tombstones.visits[articleId]]
            : [tombstones.visits[articleId]];
        if (type === 'collect') {
            const termId = model.termId(command.word.word);
            const associationId = JSON.stringify(['association', articleId, termId]);
            fences.push(tombstones.terms[termId], tombstones.associations[associationId]);
            if (command.occurrence) fences.push(tombstones.occurrences[model.occurrenceId(articleId, termId, command.occurrence)]);
        }
        if (fences.some((fence) => tombstoneRevision(fence) > observed.revision)) {
            throw new AppDataError('CONFLICT', 'This reading association was removed; reload before collecting again');
        }
    }
    async function mutateReading(type, input = {}, options = {}) {
        await ready; await ensureReadingMigration();
        assertObject(input, 'Reading command must be an object');
        const command = Object.assign({ at: nowIso() }, clone(input));
        let initial = options.observedRevision !== undefined && options.observedGeneration !== undefined
            ? null : await readReadingDocuments();
        const observed = { revision: options.observedRevision ?? initial.revision,
            generation: options.observedGeneration ?? initial.generation };
        const mutation = optionsMutationOptions(options, `reading-${type}`, { type, command: input });
        return retryVocabMutation(options, async () => {
            const current = initial || await readReadingDocuments();
            initial = null;
            if (type === 'collectBatch') {
                if (!Array.isArray(command.words) || !command.words.length) throw new AppDataError('VALIDATION', 'Expected highlighted words');
                for (const word of command.words) {
                    assertFreshReadingIntent(current, 'collect', { ...command, word: { word } }, observed);
                }
            } else assertFreshReadingIntent(current, type, command, observed);
            const model = readingModel(); let next = current.snapshot;
            const state = clone(current.state); const tombstones = state.tombstones;
            if (typeof command.at !== 'string' || !Number.isFinite(Date.parse(command.at))
                || new Date(command.at).toISOString() !== command.at) throw new AppDataError('VALIDATION', 'Reading at must be a UTC ISO timestamp');
            // Timestamp order is advanced at the acknowledged write boundary, not
            // trusted to the stale page's wall clock. A fresh deliberate re-add
            // therefore sorts after deletion when backups are merged later.
            const previousClock = readingActivityClock(current.snapshot, state);
            command.at = new Date(Math.max(Date.now(), Date.parse(command.at), previousClock + 1)).toISOString();
            state.clockAt = command.at;
            const stamp = { at: command.at, revision: current.revision + 1 };
            const mark = (table, id) => { tombstones[table][id] = stamp; };
            let addedCount;
            if (type === 'collectBatch') {
                const batch = model.collectBatch(next, command);
                addedCount = batch.added;
                if (!addedCount) return { saved: true, addedCount: 0 };
                next = model.recordVisit(batch.snapshot, command);
            } else if (type === 'collect') next = model.recordVisit(model.collect(next, command), command);
            else if (type === 'recordVisit') next = model.recordVisit(next, command);
            else if (type === 'removeOccurrence') { next = model.removeOccurrence(next, command); mark('occurrences', command.occurrenceId); }
            else if (type === 'removeArticleTerm') {
                next = model.removeArticleTerm(next, command);
                mark('associations', JSON.stringify(['association', command.articleId, command.termId]));
            } else if (type === 'clearArticle') { next = model.clearArticle(next, command); mark('articles', command.articleId); }
            else if (type === 'deleteCanonicalTerm') { next = model.deleteCanonicalTerm(next, command); mark('terms', command.termId); mark('canonicalTerms', command.termId); }
            else if (type === 'removeTermAssociations') {
                for (const row of next.reading.associations.filter((row) => row.termId === command.termId)) {
                    next = model.removeArticleTerm(next, row); mark('associations', row.id);
                }
                mark('terms', command.termId);
            } else if (type === 'clearReading') {
                for (const row of next.reading.articles) next = model.clearArticle(next, { articleId: row.id });
                tombstones.all = stamp;
            } else if (type === 'removeArticle') {
                if (!command.articleId) throw new AppDataError('VALIDATION', 'articleId is required');
                if (command.clearWords === true) { next = model.clearArticle(next, command); mark('articles', command.articleId); }
                next.reading.visits = next.reading.visits.filter((row) => row.articleId !== command.articleId);
                mark('visits', command.articleId);
            } else throw new AppDataError('VALIDATION', `Unknown reading operation: ${type}`);
            // Remember concrete removals as well as broad fences for portable merges.
            const retainedAssociations = new Set(next.reading.associations.map(row => row.id));
            const retainedOccurrences = new Set(next.reading.occurrences.map(row => row.id));
            for (const row of current.snapshot.reading.associations) {
                if (!retainedAssociations.has(row.id)) mark('associations', row.id);
            }
            for (const row of current.snapshot.reading.occurrences) {
                if (!retainedOccurrences.has(row.id)) mark('occurrences', row.id);
            }
            model.validate(next);
            const receipt = await kernel.mutate(readingChanges(current, next, state, { visitOnly: type === 'recordVisit' }), mutation);
            if (!receipt || receipt.committed !== true) throw new AppDataError('BACKEND_UNAVAILABLE', 'Reading save was not acknowledged');
            // A replay may acknowledge an earlier operation; return current durable data.
            if (type === 'collectBatch') return { saved: true, addedCount };
            const committed = await readReadingDocuments({ includeMirrors: false });
            if (type === 'collect') {
                const articleId = model.articleId(command.source, command.article.examId);
                const termId = model.termId(command.word.word);
                const association = committed.snapshot.reading.associations.find((row) => row.articleId === articleId && row.termId === termId);
                const occurrenceId = command.occurrence && model.occurrenceId(articleId, termId, command.occurrence);
                const requiresManual = command.manual === true || (!command.occurrence && command.manual !== false);
                if (!association || (requiresManual && !association.manual)
                    || (occurrenceId && !committed.snapshot.reading.occurrences.some((row) => row.id === occurrenceId))) {
                    throw new AppDataError('CONFLICT', 'The acknowledged reading selection has since been removed; reload before retrying');
                }
            } else if (type === 'recordVisit') {
                const articleId = model.articleId(command.source, command.article.examId);
                if (!committed.snapshot.reading.visits.some((row) => row.articleId === articleId)) {
                    throw new AppDataError('CONFLICT', 'The acknowledged bookshelf visit has since been removed; reload before retrying');
                }
            } else {
                const snapshot = committed.snapshot;
                let stillRemoved;
                if (type === 'removeTermAssociations') stillRemoved = !snapshot.reading.associations.some((row) => row.termId === command.termId);
                else if (type === 'clearReading') stillRemoved = snapshot.reading.associations.length === 0;
                else if (type === 'removeArticle') stillRemoved = !snapshot.reading.visits.some((row) => row.articleId === command.articleId)
                    && (command.clearWords !== true || !snapshot.reading.associations.some((row) => row.articleId === command.articleId));
                else stillRemoved = checksum(model[type](snapshot, command)) === checksum(snapshot);
                if (!stillRemoved) throw new AppDataError('CONFLICT', 'Newer reading activity superseded the acknowledged removal; reload before retrying');
            }
            return Object.assign({}, receipt, readingResult(committed), { saved: true,
                added: type === 'collect', changed: checksum(next) !== checksum(current.snapshot) });
        });
    }

    async function mutateVocabDocuments(changes, options) {
        const ownsWords = changes.some((change) => change.logicalKey === 'vocab.words' || change.logicalKey === 'vocab.lists');
        if (!ownsWords || !global.ReadingVocabularyModel) return kernel.mutate(changes, options);
        await ensureReadingMigration();
        const current = await readReadingDocuments();
        const next = clone(current.snapshot);
        for (const change of changes) {
            if (change.logicalKey === 'vocab.words') { next.words = change.state === 'cleared' ? [] : change.data; current.state.allowDefaultWordSeed = false; }
            if (change.logicalKey === 'vocab.lists') next.lists = change.state === 'cleared' ? {} : change.data;
        }
        // Bulk canonical writes cannot silently orphan reading relationships. Call
        // deleteCanonicalTerm for an intentional cascade instead.
        readingModel().validate(next);
        const guarded = changes.concat([{ logicalKey: READING_STATE_KEY, data: current.state,
            expectedRevision: current.revision }]);
        return kernel.mutate(guarded, options);
    }

    async function replaceLegacyReadingCollection(logicalKey, rows, options) {
        await ready; await ensureReadingMigration();
        assertArray(rows, 'Reading compatibility snapshots require an array');
        if (!hasOwn(options, 'expectedRevision')) {
            throw new AppDataError('VALIDATION', 'Reading snapshot writes require the revision from a withMeta read; use mutateReading for interactive changes');
        }
        return enqueueVocabMutation(async () => {
            const current = await readReadingDocuments();
            if (Number(options.expectedRevision) !== metaRevision(current.metas[logicalKey])) {
                throw new AppDataError('CONFLICT', 'Reading snapshot changed; reload before replacing it');
            }
            let next = clone(current.snapshot); const state = clone(current.state);
            const stamp = { at: new Date(Math.max(Date.now(), readingActivityClock(current.snapshot, state) + 1)).toISOString(), revision: current.revision + 1 };
            const rejected = [];
            if (logicalKey === 'vocab.readingVocabWords') {
                next.reading.associations = []; next.reading.occurrences = [];
                next = convertLegacyReading(next, rows, [], rejected, stamp.at);
                for (const row of current.snapshot.reading.associations) if (!next.reading.associations.some((item) => item.id === row.id)) state.tombstones.associations[row.id] = stamp;
                for (const row of current.snapshot.reading.occurrences) if (!next.reading.occurrences.some((item) => item.id === row.id)) state.tombstones.occurrences[row.id] = stamp;
            } else {
                next.reading.visits = [];
                next = convertLegacyReading(next, [], rows, rejected);
                for (const row of current.snapshot.reading.visits) if (!next.reading.visits.some((item) => item.id === row.id)) state.tombstones.visits[row.id] = stamp;
            }
            state.clockAt = stamp.at; state.generation = randomId('reading-snapshot');
            const changes = readingChanges(current, next, state);
            for (const change of changes) {
                if (change.logicalKey === logicalKey) change.data = rows;
                else if (hasOwn(READING_LEGACY_KEYS, change.logicalKey)) change.data = current.metas[change.logicalKey].data;
            }
            return kernel.mutate(changes, optionsMutationOptions(options, 'reading-compatibility-replace', { logicalKey, rows },
                { warnings: rejected.map((entry) => `Retained unrecognized legacy ${entry.kind}: ${entry.reason}`) }));
        });
    }

    let readingViewCache;
    function readingViews() {
        if (!readingViewCache) {
            if (typeof global.createReadingViewCache !== 'function') throw new Error('Reading view cache unavailable');
            readingViewCache = global.createReadingViewCache({
                readToken: async () => (await kernel.read('system.readingViewToken')).token || 'initial',
                readSnapshot: async () => readingResult(await readReadingDocuments({ includeMirrors: false }))
            });
        }
        return readingViewCache;
    }

    const vocab = Object.freeze({
        // Pure schema/relationship operations. Persistence commands consume this
        // contract; a returned snapshot is not a durable commit acknowledgement.
        get readingModel() { return global.ReadingVocabularyModel; },
        async getReadingBookshelf() { await ready; await ensureReadingMigration(); return readingViews().index(); },
        async getReadingArticleWords(articleId, page = 0) { await ready; await ensureReadingMigration(); return readingViews().words(articleId, page); },
        async searchReadingArticles(query) { await ready; await ensureReadingMigration(); return readingViews().search(query); },
        async getReadingSnapshot() { await ready; await ensureReadingMigration(); return readingResult(await readReadingDocuments({ includeMirrors: false })); },
        async shouldInitializeDefaultWords() {
            await ready; await ensureReadingMigration();
            if (!global.ReadingVocabularyModel) return !(await kernel.read('vocab.words', { withMeta: true })).envelope;
            const current = await readReadingDocuments();
            return current.state.allowDefaultWordSeed === true && current.snapshot.words.length === 0;
        },
        async initializeDefaultWords(command, options = {}) {
            await ready; await ensureReadingMigration();
            assertObject(command, 'Default vocabulary initialization requires a command');
            assertArray(command.words, 'Default vocabulary initialization requires words');
            return retryVocabMutation(options, async () => {
                const current = await readReadingDocuments();
                if (current.state.allowDefaultWordSeed !== true || current.snapshot.words.length) {
                    return { committed: false, words: clone(current.snapshot.words) };
                }
                const next = clone(current.snapshot); next.words = clone(command.words);
                current.state.allowDefaultWordSeed = false; readingModel().validate(next);
                const receipt = await kernel.mutate(readingChanges(current, next, current.state),
                    optionsMutationOptions(options, 'vocab-default-initialize', command));
                return Object.assign({}, receipt, { words: clone(next.words) });
            });
        },
        async repairDefaultWords(command, options = {}) {
            await ready; await ensureReadingMigration();
            assertObject(command, 'Default vocabulary repair requires a command');
            assertArray(command.words, 'Default vocabulary repair requires words');
            return retryVocabMutation(options, async () => {
                const current = await readReadingDocuments();
                const words = current.snapshot.words.filter((word) => word && typeof word.word === 'string'
                    && word.word.trim() && typeof word.meaning === 'string' && word.meaning.trim());
                const pollutedCount = words.filter((word) => word.meaning.trim().startsWith('你曾拼写为:')).length;
                // Repair existing corruption independently of first-run seeding.
                // Recheck after every conflict so a newer empty restore wins.
                if (!words.length || pollutedCount / words.length < 0.6) {
                    return { committed: false, words: clone(current.snapshot.words) };
                }
                const next = clone(current.snapshot); next.words = clone(command.words);
                const ownedTerms = next.reading.terms.filter((term) => term.wordRef.listId === 'default');
                if (ownedTerms.length) {
                    // Reader progress belongs to the acknowledged canonical row,
                    // whose ID may differ from (or be absent in) the bundled list.
                    const listId = readingModel().READING_LIST_ID;
                    const collection = next.lists[listId];
                    const retainedWords = Array.isArray(collection) ? collection : asArray(asObject(collection).words);
                    const retainedIds = new Set(retainedWords.map((word) => word && word.id));
                    const replacements = new Map();
                    for (const term of ownedTerms) {
                        const oldId = term.wordRef.wordId;
                        if (!replacements.has(oldId)) {
                            const owner = current.snapshot.words.find((word) => word && word.id === oldId);
                            const baseId = JSON.stringify(['default-repair', oldId]);
                            let id = baseId; let suffix = 1;
                            while (retainedIds.has(id)) id = `${baseId}-${suffix++}`;
                            retainedIds.add(id);
                            retainedWords.push(Object.assign({}, clone(owner), { id }));
                            replacements.set(oldId, { listId, wordId: id });
                        }
                        term.wordRef = clone(replacements.get(oldId));
                    }
                    next.lists[listId] = Array.isArray(collection) ? retainedWords
                        : Object.assign({}, asObject(collection), { id: listId, words: retainedWords });
                }
                current.state.allowDefaultWordSeed = false; readingModel().validate(next);
                const receipt = await kernel.mutate(readingChanges(current, next, current.state),
                    optionsMutationOptions(options, 'vocab-default-repair', command));
                if (!receipt || receipt.committed !== true) throw new AppDataError('BACKEND_UNAVAILABLE', 'Default vocabulary repair was not acknowledged');
                return Object.assign({}, receipt, { words: clone((await readReadingDocuments()).snapshot.words) });
            });
        },
        mutateReading,
        async listWords() { await ready; return kernel.read('vocab.words'); },
        async saveWords(words, options = {}) {
            await ready; assertArray(words, 'vocab.saveWords requires an array');
            const mutation = optionsMutationOptions(options, 'vocab-words', words);
            return retryVocabMutation(options, async () => {
                const current = await kernel.read('vocab.words', { withMeta: true });
                return mutateVocabDocuments([{
                    logicalKey: 'vocab.words',
                    data: words,
                    expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
                }], mutation);
            });
        },
        async getConfig() { await ready; return kernel.read('vocab.userConfig'); },
        async setConfig(config, options = {}) {
            await ready;
            const mutation = optionsMutationOptions(options, 'vocab-config', config);
            return retryVocabMutation(options, async () => {
                const current = await kernel.read('vocab.userConfig', { withMeta: true });
                return mutateVocabDocuments([{
                    logicalKey: 'vocab.userConfig',
                    data: asObject(config),
                    expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
                }], mutation);
            });
        },
        async patchConfig(patch, options = {}) {
            await ready; assertObject(patch, 'vocab.patchConfig requires an object');
            const mutation = optionsMutationOptions(options, 'vocab-config-patch', patch);
            return retryVocabMutation(options, async () => {
                const current = await kernel.read('vocab.userConfig', { withMeta: true });
                const next = Object.assign({}, asObject(current.data), clone(patch));
                return mutateVocabDocuments([{
                    logicalKey: 'vocab.userConfig',
                    data: next,
                    expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
                }], mutation);
            });
        },
        async activateList(listId, options = {}) { return this.patchConfig({ activeListId: String(listId || 'default') }, options); },
        async listCollections() { await ready; return kernel.read('vocab.lists'); },
        async saveCollection(id, value, options = {}) {
            await ready;
            const collectionId = String(id);
            const mutation = optionsMutationOptions(options, 'vocab-list', { id: collectionId, value });
            return retryVocabMutation(options, async () => {
                const current = await kernel.read('vocab.lists', { withMeta: true });
                const next = Object.assign({}, asObject(current.data), { [collectionId]: clone(value) });
                return mutateVocabDocuments([{
                    logicalKey: 'vocab.lists',
                    data: next,
                    expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
                }], mutation);
            });
        },
        async saveCollections(values, options = {}) {
            await ready;
            assertObject(values, 'vocab.saveCollections requires an object');
            const upserts = Object.fromEntries(Object.entries(values).map(([id, value]) => [String(id), clone(value)]));
            const mutation = optionsMutationOptions(options, 'vocab-lists-batch', upserts);
            return retryVocabMutation(options, async () => {
                const current = await kernel.read('vocab.lists', { withMeta: true });
                const next = Object.assign({}, asObject(current.data), upserts);
                return mutateVocabDocuments([{
                    logicalKey: 'vocab.lists',
                    data: next,
                    expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
                }], mutation);
            });
        },
        async upsertCollectionWord(collectionId, word, options = {}) {
            await ready; assertObject(word, 'vocab.upsertCollectionWord requires a word');
            const id = String(collectionId || '');
            if (!id) throw new AppDataError('VALIDATION', 'vocab collection id is required');
            const identity = String(word.word || word.id || '').trim().toLowerCase();
            if (!identity) throw new AppDataError('VALIDATION', 'vocab word identity is required');
            const normalizedWord = clone(word);
            if (Object.prototype.hasOwnProperty.call(normalizedWord, 'phonetic')) {
                const phonetic = normalizePhoneticValue(normalizedWord.phonetic);
                if (phonetic) normalizedWord.phonetic = phonetic; else delete normalizedWord.phonetic;
            }
            const mutation = optionsMutationOptions(options, 'vocab-word', { collectionId: id, word: normalizedWord });
            return retryVocabMutation(options, async () => {
                const current = await kernel.read('vocab.lists', { withMeta: true });
                const collections = Object.assign({}, asObject(current.data));
                const existing = collections[id];
                const list = existing && typeof existing === 'object' && !Array.isArray(existing)
                    ? Object.assign({}, clone(existing), { words: asArray(existing.words) })
                    : { id, words: asArray(existing) };
                const index = list.words.findIndex((item) => String(item && (item.word || item.id) || '').trim().toLowerCase() === identity);
                const nextWord = Object.assign({}, index >= 0 ? list.words[index] : {}, normalizedWord, { updatedAt: normalizedWord.updatedAt || nowIso() });
                if (!nextWord.createdAt) nextWord.createdAt = nextWord.updatedAt;
                if (index >= 0) list.words[index] = nextWord; else list.words.push(nextWord);
                list.updatedAt = nowIso();
                collections[id] = list;
                const receipt = await mutateVocabDocuments([{
                    logicalKey: 'vocab.lists',
                    data: collections,
                    expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
                }], mutation);
                return Object.assign({}, receipt, { word: clone(nextWord) });
            });
        },
        async readList(listId) { await ready; const id = String(listId || 'default'); if (id === 'default') return kernel.read('vocab.words'); const collections = await kernel.read('vocab.lists'); return Object.prototype.hasOwnProperty.call(collections, id) ? clone(collections[id]) : null; },
        async replaceListWords(command, options = {}) {
            await ready; assertObject(command, 'vocab.replaceListWords requires a command');
            const id = String(command.listId || 'default'); const words = asArray(command.words);
            if (id === 'default') return this.saveWords(words, options);
            const mutation = optionsMutationOptions(options, 'vocab-list-words-replace', command);
            return retryVocabMutation(options, async () => {
                const current = await kernel.read('vocab.lists', { withMeta: true });
                const collections = Object.assign({}, asObject(current.data));
                collections[id] = Object.assign({}, asObject(collections[id]), { id, words, updatedAt: nowIso() });
                return mutateVocabDocuments([{
                    logicalKey: 'vocab.lists',
                    data: collections,
                    expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
                }], mutation);
            });
        },
        async mergeListWords(command, options = {}) {
            await ready;
            assertObject(command, 'vocab.mergeListWords requires a command');
            const listId = String(command.listId || 'default');
            const incoming = asArray(command.words);
            const logicalKey = listId === 'default' ? 'vocab.words' : 'vocab.lists';
            const mutation = optionsMutationOptions(options, 'vocab-words-merge', command);
            return retryVocabMutation(options, async () => {
                const current = await kernel.read(logicalKey, { withMeta: true });
                const collections = listId === 'default' ? null : Object.assign({}, asObject(current.data));
                const storedList = listId === 'default'
                    ? asArray(current.data)
                    : (function readStoredCollection() {
                        const collection = collections[listId];
                        return collection && typeof collection === 'object' && !Array.isArray(collection)
                            ? asArray(collection.words)
                            : asArray(collection);
                    }());
                const merged = storedList.map((word) => clone(word));
                const positions = new Map();
                merged.forEach((word, index) => {
                    const identity = String(word && (word.word || word.id) || '').trim().toLowerCase();
                    if (identity) positions.set(identity, index);
                });
                let addedCount = 0;
                let updatedCount = 0;
                for (const rawWord of incoming) {
                    assertObject(rawWord, 'vocab.mergeListWords entries must be objects');
                    const identity = String(rawWord.word || rawWord.id || '').trim().toLowerCase();
                    if (!identity) throw new AppDataError('VALIDATION', 'vocab word identity is required');
                    if (!positions.has(identity)) {
                        const addedWord = clone(rawWord);
                        if (Object.prototype.hasOwnProperty.call(addedWord, 'phonetic')) {
                            const phonetic = normalizePhoneticValue(addedWord.phonetic);
                            if (phonetic) addedWord.phonetic = phonetic; else delete addedWord.phonetic;
                        }
                        positions.set(identity, merged.length);
                        merged.push(addedWord);
                        addedCount += 1;
                        continue;
                    }
                    const index = positions.get(identity);
                    const existing = asObject(merged[index]);
                    const patch = {};
                    if (typeof rawWord.meaning === 'string' && rawWord.meaning.trim()) patch.meaning = rawWord.meaning.trim();
                    if (typeof rawWord.example === 'string' && rawWord.example.trim()) patch.example = rawWord.example.trim();
                    const phonetic = normalizePhoneticValue(rawWord.phonetic);
                    if (phonetic) patch.phonetic = phonetic;
                    if (typeof rawWord.freq === 'number' && Number.isFinite(rawWord.freq)) patch.freq = rawWord.freq;
                    merged[index] = Object.assign({}, existing, patch, { updatedAt: nowIso() });
                    updatedCount += 1;
                }
                const data = listId === 'default'
                    ? merged
                    : Object.assign({}, collections, {
                        [listId]: Object.assign(
                            {},
                            (function collectionBaseForWrite() {
                                const collection = collections[listId];
                                return collection && typeof collection === 'object' && !Array.isArray(collection)
                                    ? clone(collection)
                                    : {};
                            }()),
                            { id: listId, words: merged, updatedAt: nowIso() }
                        )
                    });
                const receipt = await mutateVocabDocuments([{
                    logicalKey,
                    data,
                    expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
                }], mutation);
                return Object.assign({}, receipt, { listId, words: clone(merged), addedCount, updatedCount });
            });
        },
        async backfillListWordPhonetics(command, options = {}) {
            await ready;
            assertObject(command, 'vocab.backfillListWordPhonetics requires a command');
            const listId = String(command.listId || 'default');
            const phonetics = new Map();
            asArray(command.entries).forEach((entry) => {
                assertObject(entry, 'vocab.backfillListWordPhonetics entries must be objects');
                const identity = String(entry.word || '').trim().toLowerCase();
                const phonetic = normalizePhoneticValue(entry.phonetic);
                if (identity && phonetic && !phonetics.has(identity)) {
                    phonetics.set(identity, phonetic);
                }
            });
            const logicalKey = listId === 'default' ? 'vocab.words' : 'vocab.lists';
            const mutation = optionsMutationOptions(options, 'vocab-phonetic-backfill', {
                listId,
                entryCount: phonetics.size,
                entriesChecksum: checksum(Array.from(phonetics.entries()))
            });
            return retryVocabMutation(options, async () => {
                const current = await kernel.read(logicalKey, { withMeta: true });
                const collections = listId === 'default' ? null : Object.assign({}, asObject(current.data));
                const storedList = listId === 'default'
                    ? asArray(current.data)
                    : (function readStoredCollection() {
                        const collection = collections[listId];
                        return collection && typeof collection === 'object' && !Array.isArray(collection)
                            ? asArray(collection.words)
                            : asArray(collection);
                    }());
                let updatedCount = 0;
                const words = storedList.map((word) => {
                    if (!word || typeof word !== 'object' || Array.isArray(word)) {
                        return clone(word);
                    }
                    const existing = asObject(word);
                    if (normalizePhoneticValue(existing.phonetic)) return clone(existing);
                    const identity = String(existing.word || existing.id || '').trim().toLowerCase();
                    const phonetic = phonetics.get(identity);
                    if (!phonetic) return clone(existing);
                    updatedCount += 1;
                    return Object.assign({}, clone(existing), { phonetic });
                });
                if (!updatedCount) {
                    return { committed: false, listId, words: clone(words), updatedCount: 0 };
                }
                const data = listId === 'default'
                    ? words
                    : Object.assign({}, collections, {
                        [listId]: Object.assign({}, asObject(collections[listId]), { id: listId, words })
                    });
                const receipt = await mutateVocabDocuments([{
                    logicalKey,
                    data,
                    expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
                }], mutation);
                return Object.assign({}, receipt, { listId, words: clone(words), updatedCount });
            });
        },
        async getStudySession(listId) {
            await ready;
            await vocabMutationTail;
            const sessions = await kernel.read(VOCAB_STUDY_SESSIONS_KEY);
            return hasOwn(sessions, listId) ? clone(sessions[listId]) : null;
        },
        async getStudyProgress(listId) {
            await ready;
            const wordsKey = listId === 'default' ? 'vocab.words' : 'vocab.lists';
            const documents = await kernel.readDocuments([wordsKey, 'vocab.userConfig', VOCAB_STUDY_SESSIONS_KEY]);
            const list = listId === 'default' ? documents[wordsKey] : documents[wordsKey][listId];
            return {
                config: { ...documents['vocab.userConfig'], activeListId: listId },
                words: Array.isArray(list) ? list : asArray(list?.words),
                checkpoint: documents[VOCAB_STUDY_SESSIONS_KEY][listId]?.checkpoint ?? null
            };
        },
        async saveStudySession(command, options = {}) {
            await ready; assertObject(command, 'vocab.saveStudySession requires a command');
            const listId = String(command.listId || 'default');
            // The slot already fences retries of ordinary card progress. Retain
            // journal replay when a caller supplies an explicit idempotency key.
            const mutation = options.operationId ? optionsMutationOptions(options, 'vocab-study-session', command)
                : { operationId: randomId('vocab-study-session'), journal: false };
            return retryVocabMutation(options, async () => {
                const change = await studySessionChange(listId, command, mutation.operationId);
                let expectedDocumentRevisions;
                if (command.observedWord && !change.previouslyCommitted) {
                    const key = listId === 'default' ? 'vocab.words' : 'vocab.lists';
                    const observed = command.observedWord;
                    const current = await kernel.read(key, { withMeta: true });
                    const list = listId === 'default' ? current.data : current.data[listId];
                    const words = Array.isArray(list) ? list : asArray(list?.words);
                    checkStudyWord(words.find((word) => idOf(word, ['id', 'word', 'key']) === observed.id), observed);
                    expectedDocumentRevisions = { [key]: metaRevision(current) };
                }
                const receipt = await kernel.mutate([change], { ...mutation, expectedDocumentRevisions });
                return { ...receipt, studySessionId: mutation.operationId };
            });
        },
        async patchWord(command, options = {}) {
            await ready; assertObject(command, 'vocab.patchWord requires a command');
            const listId = String(command.listId || 'default'); const wordId = String(command.wordId || command.id || '');
            if (!wordId) throw new AppDataError('VALIDATION', 'vocab word id is required');
            const normalizedPatch = clone(asObject(command.patch));
            if (Object.prototype.hasOwnProperty.call(normalizedPatch, 'phonetic')) {
                const phonetic = normalizePhoneticValue(normalizedPatch.phonetic);
                if (phonetic) normalizedPatch.phonetic = phonetic; else delete normalizedPatch.phonetic;
            }
            const logicalKey = listId === 'default' ? 'vocab.words' : 'vocab.lists';
            const mutation = optionsMutationOptions(
                Object.assign({}, options, { operationId: command.operationId || options.operationId }),
                'vocab-word-patch',
                Object.assign({}, command, { patch: normalizedPatch })
            );
            return retryVocabMutation(options, async () => {
                const current = await kernel.read(logicalKey, { withMeta: true });
                const collections = listId === 'default' ? null : asObject(current.data);
                const collectionValue = listId === 'default' ? null : collections[listId];
                const collection = collectionValue && typeof collectionValue === 'object' && !Array.isArray(collectionValue)
                    ? asObject(collectionValue)
                    : {};
                const list = listId === 'default'
                    ? asArray(current.data)
                    : (Array.isArray(collectionValue) ? collectionValue : asArray(collection.words));
                const index = list.findIndex((word) => idOf(word, ['id', 'word', 'key']) === wordId);
                const studyChange = command.studySession
                    ? await studySessionChange(listId, command.studySession, mutation.operationId) : null;
                if (command.studySession?.observedWord && !studyChange.previouslyCommitted) {
                    checkStudyWord(list[index], command.studySession.observedWord);
                }
                if (index < 0) throw new AppDataError('VALIDATION', `Unknown vocab word: ${wordId}`);
                const updated = Object.assign({}, list[index], normalizedPatch, { id: list[index].id || wordId, updatedAt: nowIso() });
                const next = list.slice(); next[index] = updated;
                const data = listId === 'default'
                    ? next
                    : Object.assign({}, collections, {
                        [listId]: Object.assign({}, collection, { id: listId, words: next, updatedAt: nowIso() })
                    });
                const changes = [{
                    logicalKey,
                    data,
                    expectedRevision: options.expectedRevision ?? (current.envelope ? Number(current.envelope.revision) : 0)
                }];
                if (studyChange) changes.push(studyChange);
                const reviewOnly = studyChange && list[index].id === wordId
                    && (listId === 'default' || (collection.id === listId && Array.isArray(collection.words)))
                    && Object.keys(normalizedPatch).every(key => VOCAB_REVIEW_FIELDS.has(key));
                // Scheduling fields leave reading associations and vocabulary membership intact.
                const uniqueWord = reviewOnly && !list.some((word, position) => position !== index
                    && word?.id === updated.id && word.word === updated.word);
                const receipt = uniqueWord
                    ? await kernel.mutate(changes, { ...mutation, folderSyncReview: { listId, word: updated } })
                    : await mutateVocabDocuments(changes, mutation);
                return Object.assign({}, receipt, { word: clone(updated) },
                    command.studySession ? { studySessionId: mutation.operationId } : {});
            });
        },
        async replaceProgress(command, options = {}) {
            await ready; assertObject(command, 'vocab.replaceProgress requires a command');
            const listId = String(command.listId || 'default'); const words = asArray(command.words);
            const mutation = optionsMutationOptions(options, 'vocab-progress', command);
            return retryVocabMutation(options, async () => {
                const configMeta = await kernel.read('vocab.userConfig', { withMeta: true });
                let committedWords = words;
                const changes = [{
                    logicalKey: 'vocab.userConfig',
                    data: Object.assign({}, asObject(configMeta.data), asObject(command.config), { activeListId: listId }),
                    expectedRevision: configMeta.envelope ? configMeta.envelope.revision : 0
                }];
                if (listId === 'default') {
                    const wordsMeta = await kernel.read('vocab.words', { withMeta: true });
                    committedWords = preserveProgressPhonetics(words, wordsMeta.data);
                    changes.push({ logicalKey: 'vocab.words', data: committedWords, expectedRevision: wordsMeta.envelope ? wordsMeta.envelope.revision : 0 });
                } else {
                    const listsMeta = await kernel.read('vocab.lists', { withMeta: true }); const lists = Object.assign({}, asObject(listsMeta.data));
                    const existingValue = lists[listId];
                    const existingList = existingValue && typeof existingValue === 'object' && !Array.isArray(existingValue)
                        ? asObject(existingValue)
                        : {};
                    const existingWords = Array.isArray(existingValue)
                        ? existingValue
                        : existingList.words;
                    committedWords = preserveProgressPhonetics(words, existingWords);
                    lists[listId] = Object.assign({}, existingList, { id: listId, words: committedWords });
                    changes.push({ logicalKey: 'vocab.lists', data: lists, expectedRevision: listsMeta.envelope ? listsMeta.envelope.revision : 0 });
                }
                changes.push(await studySessionChange(listId, { checkpoint: command.checkpoint ?? null }, mutation.operationId));
                const receipt = await mutateVocabDocuments(changes, mutation);
                return Object.assign({}, receipt, { listId, words: clone(committedWords) });
            });
        },
        async listReadingWords(options = {}) { await ready; return kernel.read('vocab.readingVocabWords', { withMeta: asObject(options).withMeta === true }); },
        async saveReadingWords(words, options = {}) {
            return replaceLegacyReadingCollection('vocab.readingVocabWords', words, options);
        },
        async listReadingBookshelfExams(options = {}) { await ready; return kernel.read('vocab.readingBookshelfExams', { withMeta: asObject(options).withMeta === true }); },
        async saveReadingBookshelfExams(records, options = {}) {
            return replaceLegacyReadingCollection('vocab.readingBookshelfExams', records, options);
        }
    });

    async function readPreferences() { await ready; return kernel.read('preferences.values'); }
    let preferenceMutationTail = Promise.resolve();
    function enqueuePreferenceMutation(task) {
        const result = preferenceMutationTail.then(task, task);
        preferenceMutationTail = result.catch(() => undefined);
        return result;
    }
    async function writePreference(field, value, options = {}) {
        const mutation = optionsMutationOptions(options, 'preference-set', { field, value });
        return enqueuePreferenceMutation(() => retryMergeConflict(options, async () => {
            const current = await kernel.read('preferences.values', { withMeta: true });
            const next = Object.assign({}, asObject(current.data), { [field]: clone(value) });
            return kernel.mutate([{ logicalKey: 'preferences.values', data: next, expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0) }], mutation);
        }));
    }
    async function patchPreference(field, patch, options = {}) {
        await ready;
        const mutation = optionsMutationOptions(options, 'preference-patch', { field, patch });
        return enqueuePreferenceMutation(() => retryMergeConflict(options, async () => {
            const current = await kernel.read('preferences.values', { withMeta: true });
            const values = asObject(current.data);
            const next = Object.assign({}, values, { [field]: Object.assign({}, asObject(values[field]), asObject(patch)) });
            return kernel.mutate([{ logicalKey: 'preferences.values', data: next, expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0) }], mutation);
        }));
    }
    function normalizePracticeDashboard(value) {
        const source = asObject(value);
        return {
            summaryCollapsed: source.summaryCollapsed === true,
            accuracyMode: source.accuracyMode === 'weighted' ? 'weighted' : 'average'
        };
    }
    function normalizePracticeDashboardPatch(value) {
        const source = asObject(value);
        const patch = {};
        if (Object.prototype.hasOwnProperty.call(source, 'summaryCollapsed')) {
            patch.summaryCollapsed = source.summaryCollapsed === true;
        }
        if (Object.prototype.hasOwnProperty.call(source, 'accuracyMode')) {
            patch.accuracyMode = source.accuracyMode === 'weighted' ? 'weighted' : 'average';
        }
        return patch;
    }
    function currentFavoriteIdentity(key) {
        try {
            const parts = JSON.parse(key);
            if (!Array.isArray(parts) || parts.length !== 3 || typeof global.resolveReadingExamId !== 'function') return key;
            return JSON.stringify([parts[0], parts[1], global.resolveReadingExamId(parts[2])]);
        } catch (_) {
            return key;
        }
    }

    async function setReadingFavorite(identity, favorite, options = {}) {
        const parts = JSON.parse(identity);
        if (!Array.isArray(parts) || parts.length !== 3 || parts[1] !== 'reading'
            || (parts[0] !== null && typeof parts[0] !== 'string') || !parts[2]) {
            throw new AppDataError('VALIDATION', 'A reading favorite requires a library and passage identity');
        }
        await ready;
        const mutation = optionsMutationOptions(options, 'reading-favorite', { identity, favorite: !!favorite });
        return enqueuePreferenceMutation(() => retryMergeConflict(options, async () => {
            const current = await kernel.read('preferences.values', { withMeta: true });
            const values = asObject(current.data);
            const browse = asObject(values.browse);
            const favorites = Object.assign({}, asObject(browse.readingFavorites));
            if (favorite) favorites[identity] = true;
            else {
                // Also clear keys saved under a retired ID of the same passage.
                const passage = currentFavoriteIdentity(identity);
                for (const key of Object.keys(favorites)) {
                    if (currentFavoriteIdentity(key) === passage) delete favorites[key];
                }
            }
            const next = Object.assign({}, values, {
                browse: Object.assign({}, browse, { readingFavorites: favorites })
            });
            return kernel.mutate([{
                logicalKey: 'preferences.values', data: next,
                expectedRevision: options.expectedRevision ?? (current.envelope ? current.envelope.revision : 0)
            }], mutation);
        }));
    }

    const preferences = Object.freeze({
        setReadingFavorite,
        async getAll() { return readPreferences(); },
        async getVocabShortcuts() { return clone((await readPreferences())[PREFERENCE_FIELDS.vocabShortcuts] ?? null); },
        async setVocabShortcuts(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.vocabShortcuts, value, options); },
        async getTheme() { return (await readPreferences())[PREFERENCE_FIELDS.theme] ?? null; }, async setTheme(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.theme, value, options); },
        async getBrowse() { return clone((await readPreferences())[PREFERENCE_FIELDS.browse] ?? null); }, async setBrowse(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.browse, value, options); }, async patchBrowse(value, options) { return patchPreference(PREFERENCE_FIELDS.browse, value, options); },
        async getTimer(scope) { const timer = clone((await readPreferences())[PREFERENCE_FIELDS.timer] ?? {}); return scope ? clone(timer[String(scope)] ?? null) : timer; }, async setTimer(scope, value, options) { return patchPreference(PREFERENCE_FIELDS.timer, { [String(scope)]: clone(value) }, options); },
        async getSuite() { return clone((await readPreferences())[PREFERENCE_FIELDS.suite] ?? null); }, async setSuite(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.suite, value, options); }, async patchSuite(value, options) { return patchPreference(PREFERENCE_FIELDS.suite, value, options); },
        async getCandidateCode() { return (await readPreferences())[PREFERENCE_FIELDS.candidateCode] ?? null; }, async setCandidateCode(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.candidateCode, value, options); }
        ,async getResourceBasePrefix() { return (await readPreferences())[PREFERENCE_FIELDS.resourceBasePrefix] ?? null; }, async setResourceBasePrefix(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.resourceBasePrefix, value, options); },
        async getOnboarding() { return clone((await readPreferences())[PREFERENCE_FIELDS.onboarding] ?? {}); }, async setOnboarding(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.onboarding, asObject(value), options); },
        async getReadingDisplay() { return clone((await readPreferences())[PREFERENCE_FIELDS.readingDisplay] ?? null); }, async setReadingDisplay(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.readingDisplay, value, options); },
        async getThreeBackground() { return (await readPreferences())[PREFERENCE_FIELDS.threeBackground] ?? null; }, async setThreeBackground(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.threeBackground, value, options); },
        async getThemePortal() { return clone((await readPreferences())[PREFERENCE_FIELDS.themePortal] ?? null); }, async setThemePortal(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.themePortal, value, options); },
        async getPracticeWidget() { return (await readPreferences())[PREFERENCE_FIELDS.practiceWidget] ?? null; }, async setPracticeWidget(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.practiceWidget, value, options); },
        async getPracticeDashboard() { return normalizePracticeDashboard((await readPreferences())[PREFERENCE_FIELDS.practiceDashboard]); },
        async patchPracticeDashboard(value, options) {
            return patchPreference(PREFERENCE_FIELDS.practiceDashboard, normalizePracticeDashboardPatch(value), options);
        },
        async getConsent() { return clone((await readPreferences())[PREFERENCE_FIELDS.consent] ?? {}); }, async setConsent(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.consent, asObject(value), options); },
        async getLogConfig() { return clone((await readPreferences())[PREFERENCE_FIELDS.logConfig] ?? null); }, async setLogConfig(value, options) { await ready; return writePreference(PREFERENCE_FIELDS.logConfig, asObject(value), options); }
    });

    const goals = Object.freeze({
        async list() { await ready; return kernel.read('goals.items'); },
        async save(goal, options = {}) { await ready; assertObject(goal, 'goals.save requires an object'); const mutation = optionsMutationOptions(options, 'goal-save', goal); const current = await readCollectionMeta('goals.items'); const id = idOf(goal, ['id', 'goalId']) || deterministicEntityId('goal', mutation.operationId); const item = Object.assign({}, clone(goal), { id }); const index = current.items.findIndex((entry) => idOf(entry, ['id', 'goalId']) === id); if (index >= 0) current.items[index] = item; else current.items.push(item); return kernel.mutate([{ logicalKey: 'goals.items', data: current.items, expectedRevision: current.revision }], mutation); },
        async delete(id, options = {}) { await ready; const current = await readCollectionMeta('goals.items'); return kernel.mutate([{ logicalKey: 'goals.items', data: current.items.filter((item) => idOf(item, ['id', 'goalId']) !== String(id)), expectedRevision: current.revision }], optionsMutationOptions(options, 'goal-delete', { id: String(id) })); }
    });

    function deliveryTimestamp(value) {
        const candidate = value && typeof value === 'object' ? value.unlockedAt : value;
        const time = typeof candidate === 'string' && candidate.trim() ? Date.parse(candidate) : NaN;
        return Number.isFinite(time) ? new Date(time).toISOString() : null;
    }

    function mergeDeliveryAcknowledgements(current, incoming) {
        const merged = Object.assign({}, asObject(current));
        for (const [id, value] of Object.entries(asObject(incoming))) {
            const key = String(id).trim();
            if (!key) continue;
            const previous = deliveryTimestamp(merged[key]);
            const next = deliveryTimestamp(value);
            if (!hasOwn(merged, key) || (next && (!previous || next < previous))) {
                merged[key] = next;
            } else if (previous) {
                merged[key] = previous;
            } else {
                merged[key] = null;
            }
        }
        return merged;
    }

    const achievements = Object.freeze({
        async getAll() {
            await ready;
            const progress = await retryMergeConflict({}, async () => {
                const [summaries, manual, current] = await Promise.all([
                    kernel.listEntities('practiceSummaries'),
                    kernel.read('achievements.manual'),
                    kernel.read('achievements.progress', { withMeta: true })
                ]);
                const projected = asObject(await computeAchievementProgress(summaries, manual, current.data));
                if (checksum(projected) !== checksum(asObject(current.data))) {
                    await kernel.mutate([{
                        logicalKey: 'achievements.progress',
                        data: projected,
                        expectedRevision: current.envelope ? Number(current.envelope.revision) : 0
                    }], {
                        operationId: `achievement-progress-${current.envelope ? Number(current.envelope.revision) : 0}-${checksum(projected)}`
                    });
                }
                return projected;
            }, 5);
            if (Object.prototype.hasOwnProperty.call(progress, 'fresh')) delete progress.fresh;
            Object.defineProperty(progress, 'fresh', { value: true, enumerable: false });
            return progress;
        },
        async retryPending() { return achievements.getAll(); },
        async acknowledgeDelivery(unlocked, options = {}) {
            await ready;
            assertObject(unlocked, 'achievements.acknowledgeDelivery requires an object');
            const requested = clone(unlocked);
            const mutation = optionsMutationOptions(options, 'achievement-delivery-acknowledge', requested);
            return retryMergeConflict({}, async () => {
                const current = await kernel.read('settings.values', { withMeta: true });
                const settingsValue = asObject(current.data);
                const delivery = asObject(settingsValue.achievementDelivery);
                const acknowledged = mergeDeliveryAcknowledgements(delivery.acknowledged, requested);
                return kernel.mutate([{
                    logicalKey: 'settings.values',
                    data: Object.assign({}, settingsValue, {
                        achievementDelivery: { version: 1, acknowledged }
                    }),
                    expectedRevision: current.envelope ? Number(current.envelope.revision) : 0
                }], mutation);
            }, 5);
        },
        async getManualState() { await ready; return kernel.read('achievements.manual'); }
    });

    const LEGACY_DOCUMENT_ALIASES = Object.freeze({
        'settings.values': ['user_settings', 'settings', 'system_settings'],
        'recovery.activeSessions': ['active_sessions'], 'recovery.drafts': ['temp_practice_records'],
        'recovery.interrupted': ['interrupted_records'], 'recovery.rejectedCompletions': ['rejected_completion_payloads'],
        'backups.entries': ['manual_backups'], 'backups.settings': ['backup_settings'],
        'backups.exportHistory': ['export_history'], 'backups.importHistory': ['import_history'],
        'vocab.words': ['vocab_words'], 'vocab.userConfig': ['vocab_user_config'], 'vocab.lists': ['vocab_lists'],
        'vocab.readingVocabWords': ['ielts_reading_vocab_words_v1'],
        'vocab.readingBookshelfExams': ['ielts_reading_bookshelf_exams_v1'],
        'preferences.values': ['ui_preferences'], 'goals.items': ['learning_goals'],
        'achievements.manual': ['achievement_manual_state', 'user_achievements']
    });
    const LEGACY_PREFERENCE_ALIASES = Object.freeze({
        theme: 'theme', preferred_theme: 'theme', browse_state: 'browse', browse_preferences: 'browse',
        practice_timer_preferences: 'timer', suite_preference: 'suite', candidate_code: 'candidateCode',
        ielts_reading_display_preferences_v1: 'readingDisplay', onboarding_completed: 'onboarding.completed'
    });
    const LEGACY_VOCAB_LIST_ALIASES = Object.freeze({
        'spelling-errors-p1': ['vocab_list_p1_errors', 'vocab_list_p1'],
        'spelling-errors-p4': ['vocab_list_p4_errors', 'vocab_list_p4'],
        'spelling-errors-master': ['vocab_list_master_errors', 'vocab_list_master'],
        custom: ['vocab_list_custom'],
        'reading-highlights': ['vocab_list_reading_highlights']
    });
    const LEGACY_VOCAB_LIST_IDS = Object.freeze({
        p1: 'spelling-errors-p1',
        'p1-errors': 'spelling-errors-p1',
        p1_errors: 'spelling-errors-p1',
        p4: 'spelling-errors-p4',
        'p4-errors': 'spelling-errors-p4',
        p4_errors: 'spelling-errors-p4',
        master: 'spelling-errors-master',
        'master-errors': 'spelling-errors-master',
        master_errors: 'spelling-errors-master',
        custom: 'custom',
        reading: 'reading-highlights',
        'reading-highlights': 'reading-highlights',
        vocab_list_p1_errors: 'spelling-errors-p1',
        vocab_list_p4_errors: 'spelling-errors-p4',
        vocab_list_master_errors: 'spelling-errors-master',
        vocab_list_custom: 'custom',
        vocab_list_reading_highlights: 'reading-highlights'
    });

    function setLegacyPath(target, pathValue, value) {
        const path = String(pathValue).split('.');
        let cursor = target;
        for (const part of path.slice(0, -1)) {
            cursor[part] = Object.assign({}, asObject(cursor[part]));
            cursor = cursor[part];
        }
        cursor[path[path.length - 1]] = clone(value);
    }
    function legacyPreferences(legacy) {
        const preferences = Object.assign({}, asObject(legacy.ui_preferences));
        for (const [alias, target] of Object.entries(LEGACY_PREFERENCE_ALIASES)) {
            if (Object.prototype.hasOwnProperty.call(legacy, alias)) {
                setLegacyPath(preferences, target, legacy[alias]);
            }
        }
        return Object.keys(preferences).length ? preferences : null;
    }
    function legacyVocabConfig(legacy) {
        const config = Object.assign({}, asObject(legacy.vocab_user_config));
        if (Object.prototype.hasOwnProperty.call(legacy, 'vocab_active_list_id')) {
            config.activeListId = clone(legacy.vocab_active_list_id);
        }
        if (config.activeListId !== undefined && config.activeListId !== null) {
            const rawId = String(config.activeListId);
            config.activeListId = LEGACY_VOCAB_LIST_IDS[rawId] || rawId;
        }
        return Object.keys(config).length ? config : null;
    }
    function legacyVocabLists(legacy) {
        const lists = {};
        for (const [rawId, value] of Object.entries(asObject(legacy.vocab_lists))) {
            const id = LEGACY_VOCAB_LIST_IDS[rawId] || String(rawId);
            lists[id] = clone(value);
        }
        for (const [id, aliases] of Object.entries(LEGACY_VOCAB_LIST_ALIASES)) {
            const alias = aliases.find((key) => Object.prototype.hasOwnProperty.call(legacy, key));
            if (alias) lists[id] = clone(legacy[alias]);
        }
        return Object.keys(lists).length ? lists : null;
    }
    function legacyCollectionIdentity(logicalKey, value) {
        if (logicalKey === 'vocab.words') {
            const word = typeof value === 'string'
                ? value.trim().toLowerCase()
                : collectionIdentity(logicalKey, value);
            if (word) return `word:${word}`;
        }
        const identity = collectionIdentity(logicalKey, value);
        return identity ? `id:${identity}` : `content:${checksum(value)}`;
    }
    function mergeLegacyCollection(legacyValue, currentValue, logicalKey) {
        const result = [];
        const positions = new Map();
        for (const item of asArray(legacyValue).concat(asArray(currentValue))) {
            const next = clone(item);
            const identity = legacyCollectionIdentity(logicalKey, next);
            if (positions.has(identity)) result[positions.get(identity)] = next;
            else {
                positions.set(identity, result.length);
                result.push(next);
            }
        }
        return result;
    }
    function reconcileLegacyValue(entry, legacyValue, currentValue) {
        if (entry.import === 'merge-by-id') {
            return mergeLegacyCollection(legacyValue, currentValue, entry.logicalKey);
        }
        if (entry.import === 'patch') {
            return Object.assign({}, asObject(legacyValue), asObject(currentValue));
        }
        return clone(currentValue);
    }
    function legacyDocumentCandidate(logicalKey, aliases, legacy) {
        if (logicalKey === 'preferences.values') {
            const value = legacyPreferences(legacy);
            return { found: value !== null, value };
        }
        if (logicalKey === 'vocab.userConfig') {
            const value = legacyVocabConfig(legacy);
            return { found: value !== null, value };
        }
        if (logicalKey === 'vocab.lists') {
            const value = legacyVocabLists(legacy);
            return { found: value !== null, value };
        }
        const alias = aliases.find((key) => Object.prototype.hasOwnProperty.call(legacy, key));
        return alias ? { found: true, value: clone(legacy[alias]) } : { found: false, value: null };
    }
    async function prepareLegacyDocumentChange(logicalKey, legacyValue) {
        const entry = catalog.get(logicalKey);
        // A completed reading installation owns its canonical records as well
        // as projections. An interrupted older, broader migration must not merge
        // stale default/list records back after an authoritative empty restore.
        if ((logicalKey === 'vocab.words' || logicalKey === 'vocab.lists')
            && await kernel.getEnvelope(READING_STATE_KEY)) return null;
        const currentEnvelope = await kernel.getEnvelope(logicalKey);
        if (!currentEnvelope) {
            return { logicalKey, data: clone(legacyValue), expectedRevision: 0 };
        }
        if (Object.prototype.hasOwnProperty.call(READING_LEGACY_KEYS, logicalKey)) return null;
        if (entry.import === 'replace' || entry.import === 'ignore') return null;
        const currentValue = await kernel.read(logicalKey);
        const next = reconcileLegacyValue(entry, legacyValue, currentValue);
        if (checksum(next) === checksum(currentValue)) return null;
        return {
            logicalKey,
            data: next,
            expectedRevision: Number(currentEnvelope.revision) || 0
        };
    }

    async function prepareLegacyEntityUpsert(store, recordId, data) {
        if (typeof kernel.getEntityRevision === 'function') {
            const revisionInfo = await kernel.getEntityRevision(store, recordId, { withPresence: true });
            if (revisionInfo && typeof revisionInfo === 'object') {
                if (revisionInfo.present === true) return null;
                return {
                    type: 'upsert',
                    store,
                    recordId,
                    data,
                    expectedRevision: Number(revisionInfo.revision) || 0
                };
            }
            if (await kernel.readEntity(store, recordId)) return null;
            return {
                type: 'upsert',
                store,
                recordId,
                data,
                expectedRevision: Number(revisionInfo) || 0
            };
        }
        if (await kernel.readEntity(store, recordId)) return null;
        return { type: 'upsert', store, recordId, data, expectedRevision: 0 };
    }

    function mergeLegacySources(indexedDbValue, externalValue) {
        const indexedDb = asObject(indexedDbValue);
        const external = asObject(externalValue);
        const merged = Object.assign({}, external, indexedDb);
        const records = new Map();
        const addRecords = (value) => {
            const list = Array.isArray(value) ? value : asArray(asObject(value).data);
            list.forEach((record) => {
                const id = idOf(record, ['id', 'recordId', 'sessionId']);
                records.set(id ? `id:${id}` : `content:${checksum(record)}`, clone(record));
            });
        };
        addRecords(external.practice_records || external.practiceRecords);
        addRecords(indexedDb.practice_records);
        if (records.size) merged.practice_records = Array.from(records.values());
        return merged;
    }

    function legacyLibraryBundle(legacy) {
        const idMap = new Map();
        const indexes = {};
        for (const [oldId, value] of Object.entries(asObject(legacy))) {
            if (!/^exam_index_/.test(oldId) || oldId === 'exam_index_configurations' || !asArray(value).length) continue;
            const id = `legacy-library-${checksum(oldId).replace(/^fnv1a-/, '')}`;
            idMap.set(oldId, id);
            indexes[id] = clone(value);
        }
        if (!idMap.size) return null;
        const configurations = new Map();
        asArray(legacy.exam_index_configurations).forEach((configuration) => {
            const oldId = idOf(configuration, ['id', 'key', 'configId']);
            const id = idMap.get(oldId);
            if (id) configurations.set(id, Object.assign({}, clone(configuration), { id, key: id, examCount: indexes[id].length }));
        });
        for (const [oldId, id] of idMap) {
            if (!configurations.has(id)) configurations.set(id, {
                id,
                key: id,
                name: `迁移的自定义题库 (${oldId})`,
                examCount: indexes[id].length,
                sourceType: 'legacy-import'
            });
        }
        return {
            configurations: Array.from(configurations.values()),
            indexes,
            activeId: idMap.get(String(legacy.active_exam_index_key || '')) || null
        };
    }

    async function migrateLegacyData({ includeExternal = false } = {}) {
        // Unit embedders may provide a deliberately minimal kernel bootstrap.
        if (typeof internals.readLegacyValues !== 'function') return;
        const migrationMeta = await kernel.read('system.migrations', { withMeta: true });
        const migrationState = asObject(migrationMeta.data);
        const v1Complete = asObject(migrationState.v1ToV2).status === 'complete';
        if (v1Complete && !includeExternal) return;
        const externalConsumed = asObject(migrationState.externalBackupV1).status === 'consumed';
        let externalBackup = null;
        if (!externalConsumed && typeof internals.readLegacyExternalBackup === 'function') {
            try { externalBackup = await internals.readLegacyExternalBackup(); }
            catch (error) {
                if (global.console && console.warn) console.warn('[AppData v2] legacy external backup skipped:', error && error.message);
            }
        }
        if (v1Complete && !externalBackup) return;

        // Once the durable marker is complete, never re-consume ExamSystemDB.
        // A legacy external backup may still be discovered later and is handled
        // independently without resurrecting subsequently deleted v1 data.
        const indexedDb = v1Complete ? {} : await internals.readLegacyValues();
        if (indexedDb && indexedDb.__legacyReadComplete === false) {
            throw new AppDataError('BACKEND_UNAVAILABLE', 'Legacy IndexedDB could not be read completely; migration will retry on next startup');
        }
        const legacy = mergeLegacySources(indexedDb, externalBackup);
        const changes = [];
        for (const [logicalKey, aliases] of Object.entries(LEGACY_DOCUMENT_ALIASES)) {
            const candidate = legacyDocumentCandidate(logicalKey, aliases, legacy);
            if (!candidate.found) continue;
            const change = await prepareLegacyDocumentChange(logicalKey, candidate.value);
            if (change) changes.push(change);
        }
        const libraryBundle = legacyLibraryBundle(legacy);
        if (libraryBundle) {
            for (const [logicalKey, value] of [
                ['library.configurations', libraryBundle.configurations],
                ['library.importedIndexes', libraryBundle.indexes],
                ['library.activeConfigurationId', libraryBundle.activeId]
            ]) {
                const change = await prepareLegacyDocumentChange(logicalKey, value);
                if (change) changes.push(change);
            }
        }
        if (changes.length) await kernel.mutate(changes, { operationId: `legacy-documents-${internals.checksum(changes)}` });
        const recordsValue = legacy.practice_records;
        const records = Array.isArray(recordsValue) ? recordsValue : asArray(asObject(recordsValue).data);
        const operations = [];
        for (const [index, record] of records.entries()) {
            let canonical;
            let parts;
            try {
                const candidate = clone(record);
                if (!idOf(candidate, ['id', 'recordId', 'sessionId'])) candidate.id = `legacy_${index}_${internals.checksum(record)}`;
                canonical = canonicalizeRecord(candidate);
                parts = splitPracticeRecord(canonical);
            } catch (error) {
                if (global.console && console.warn) console.warn(`[AppData v2] skipping malformed legacy practice record #${index}:`, error && error.message);
                continue;
            }
            for (const [store, data] of [
                ['practiceSummaries', parts.summary],
                ['practiceDetails', parts.detail],
                ['practiceAnnotations', parts.annotations]
            ]) {
                // A deleted entity has no physical row, but its sidecar revision
                // remains authoritative. Restore legacy backup data against that
                // tombstone instead of retrying forever with expectedRevision 0.
                // Storage/CAS failures intentionally escape this loop so the
                // migration marker is not consumed before every valid row lands.
                const operation = await prepareLegacyEntityUpsert(store, canonical.id, data);
                if (operation) operations.push(operation);
            }
        }
        if (operations.length) {
            await kernel.mutateEntities(operations, {
                operationId: `legacy-practice-${internals.checksum(operations)}`
            });
        }

        const nextMigrationState = Object.assign({}, migrationState);
        if (!v1Complete) nextMigrationState.v1ToV2 = {
            version: 1,
            status: 'complete',
            completedAt: nowIso(),
            sourceChecksum: checksum(indexedDb),
            sourceRecordCount: asArray(indexedDb.practice_records).length
        };
        if (externalBackup) nextMigrationState.externalBackupV1 = {
            version: 1,
            status: 'consumed',
            completedAt: nowIso(),
            sourceChecksum: checksum(externalBackup)
        };
        await kernel.mutate([{
            logicalKey: 'system.migrations',
            data: nextMigrationState,
            expectedRevision: migrationMeta.envelope ? Number(migrationMeta.envelope.revision) : 0
        }], { operationId: `legacy-migration-${checksum(nextMigrationState)}` });
    }

    const ready = kernel.initialize()
        .then(async () => {
            // Legacy migration and recovery cleanup are best-effort: a failure here
            // (e.g. one malformed v1 record) must not brick the data layer for every
            // read that awaits `ready`. Only a genuine backend init failure below is fatal.
            try {
                await migrateLegacyData();
            } catch (error) {
                if (global.console && console.error) console.error('[AppData v2] legacy migration skipped:', error);
            }
            try {
                await migrateLegacyReadingData();
            } catch (error) {
                if (global.console && console.warn) console.warn('[AppData v2] reading data sync skipped:', error);
            }
            return true;
        })
        .catch((error) => {
            if (global.console && console.error) console.error('[AppData v2] initialization blocked:', error);
            throw error instanceof AppDataError ? error : new AppDataError('INITIALIZATION_BLOCKED', error && error.message || 'AppData v2 initialization failed');
        });

    // Each recovery read prunes its own key. The startup sweep is maintenance,
    // and must not delay basic data availability or the first painted screen.
    ready.then(() => {
        const run = () => cleanupExpiredRecovery().catch(error => {
            if (global.console && console.warn) console.warn('[AppData v2] recovery cleanup skipped:', error);
        });
        if (typeof global.requestIdleCallback === 'function') global.requestIdleCallback(run, { timeout: 15000 });
        else if (typeof global.setTimeout === 'function') global.setTimeout(run, 5000);
    }).catch(() => {});

    function projectFolderSync(next, original, opId) {
        const model = global.FolderSyncModel;
        const readingChanged = !model.equal(next.documents[READING_STATE_KEY], original.documents[READING_STATE_KEY]);
        const wordsChanged = ['vocab.words', 'vocab.lists'].some(key => !model.equal(next.documents[key], original.documents[key]));
        if (readingChanged || wordsChanged) {
            const state = normalizeReadingState(next.documents[READING_STATE_KEY]);
            const snapshot = readingModel().createSnapshot({ words: next.documents['vocab.words'],
                lists: next.documents['vocab.lists'], reading: state.reading });
            if (readingChanged) {
                state.generation = opId;
                state.allowDefaultWordSeed = false;
                for (const [table, rows] of Object.entries(state.tombstones)) {
                    for (const stamp of table === 'all' ? (rows ? [rows] : []) : Object.values(rows)) {
                        stamp.revision = (original.revisions[READING_STATE_KEY] || 0) + 1;
                    }
                }
                next.documents[READING_STATE_KEY] = state;
            }
            const mirrors = readingProjection(snapshot);
            next.documents['vocab.readingVocabWords'] = mirrors.words;
            next.documents['vocab.readingBookshelfExams'] = mirrors.bookshelf;
        }
        return next;
    }
    const folderSync = Object.freeze({
        async status() { await ready; return (await kernel.folderSyncAction('status')).result; },
        async pending() { await ready; return (await kernel.folderSyncAction('pending')).result; },
        async known() { await ready; return (await kernel.folderSyncAction('known')).result; },
        async connect(spaceId, options = {}) {
            await ready;
            await backups.create({ type: 'pre-folder-sync' });
            return kernel.folderSyncAction('connect', { spaceId, preferences: options.preferences === true });
        },
        async disconnect() { await ready; return kernel.folderSyncAction('disconnect'); },
        async acknowledge(ids) { await ready; return kernel.folderSyncAction('ack', { ids }); },
        async receive(operation) { await ready; return kernel.folderSyncAction('receive', { operation }, projectFolderSync); },
        async resolve(key, headId) { await ready; return kernel.folderSyncAction('resolve', { key, headId }, projectFolderSync); },
        async approveDelete(id) { await ready; return kernel.folderSyncAction('approveDelete', { id }, projectFolderSync); },
        async setPreferences(enabled) { await ready; return kernel.folderSyncAction('preferences', { enabled }, projectFolderSync); }
    });
    const AppData = { practice, settings, library, recovery, backups, vocab, preferences, goals, achievements, folderSync };
    Object.defineProperties(AppData, {
        ready: { value: ready, enumerable: false },
        getOperationFailureState: { value: getOperationFailureState, enumerable: false },
        status: { value: () => kernel.status(), enumerable: false }
    });
    Object.freeze(AppData);
    Object.defineProperty(global, 'AppData', { value: AppData, enumerable: true, configurable: false, writable: false });
    if (!Reflect.deleteProperty(global, '__AppDataV2Internals')) {
        throw new Error('AppData v2 failed to close its internal bootstrap channel');
    }
    if (!Reflect.deleteProperty(global, '__AppDataV2Catalog')) {
        throw new Error('AppData v2 failed to close its catalog bootstrap channel');
    }
})(typeof window !== 'undefined' ? window : globalThis);
