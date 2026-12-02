(function (global) {
    'use strict';

    const own = (value, key) => !!value && Object.prototype.hasOwnProperty.call(value, key);
    const object = (value) => value && typeof value === 'object' ? value : {};

    function provenance(record) {
        const metadata = object(record && record.metadata);
        const source = own(metadata, 'libraryConfigurationId') ? metadata : record;
        if (!own(source, 'libraryConfigurationId')) return { known: false };
        const value = source.libraryConfigurationId;
        if (value === null) return { known: true, id: null };
        if (typeof value === 'string' && value.trim()) return { known: true, id: value.trim() };
        return { known: false };
    }

    function identity(record, isExam = false, parent = null) {
        const metadata = object(record && record.metadata);
        const id = isExam ? record && record.id : record && (record.examId || metadata.examId);
        let source = provenance(record);
        if (!source.known && parent && !own(metadata, 'libraryConfigurationId')
            && !own(record, 'libraryConfigurationId')) source = provenance(parent);
        return id && source.known ? JSON.stringify([source.id, 'reading', String(id)]) : null;
    }

    function completionIdentity(record, isExam = false) {
        const metadata = object(record && record.metadata);
        const id = isExam ? record && record.id : record && (record.examId || metadata.examId);
        return id ? JSON.stringify([null, 'reading', String(id)]) : null;
    }

    function number(value) {
        return (typeof value === 'number' || (typeof value === 'string' && value.trim()))
            && Number.isFinite(Number(value)) ? Number(value) : null;
    }

    function eligible(record) {
        if (!record || typeof record !== 'object') return false;
        if (global.PracticeRecordSource && !global.PracticeRecordSource.isRealPracticeRecord(record)) return false;
        const status = String(record.status || object(record.metadata).status || '').toLowerCase();
        return (!status || ['completed', 'submitted', 'graded'].includes(status))
            && record.graded !== false && record.gradable !== false;
    }

    function percentage(record) {
        if (!eligible(record)) return null;
        const score = object(record.scoreInfo || object(record.realData).scoreInfo);
        // AppData resolves old summaries against available detail evidence;
        // browseScore preserves unknown grading before history's display zeros.
        const earned = number(own(record, 'browseScore')
            ? object(record.browseScore).earned
            : record.correctAnswers ?? score.correctAnswers ?? score.correct);
        const possible = number(own(record, 'browseScore')
            ? object(record.browseScore).possible
            : record.totalQuestions ?? score.totalQuestions ?? score.total);
        if (earned === null || possible === null || possible <= 0 || earned < 0 || earned > possible) return null;
        return earned / possible * 100;
    }

    function timestamp(record) {
        const candidates = own(record.browseScore, 'submittedAt')
            ? [record.browseScore.submittedAt]
            : [record.completedAt, record.endTime, record.date, record.timestamp];
        for (const value of candidates) {
            if (value == null || value === '') continue;
            const parsed = new Date(value).getTime();
            if (Number.isFinite(parsed) && parsed > 0) return parsed;
        }
        return 0;
    }

    function buildExamResolver(exams) {
        const catalog = (Array.isArray(exams) ? exams : []).filter(exam => exam && exam.type === 'reading');
        const path = value => String(value || '').replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
        // Re-imports may change only the case or spacing of a saved title.
        const title = value => String(value || '').normalize('NFKC').toLowerCase().replace(/\s+/g, ' ').trim();
        const aliases = item => {
            const metadata = object(item.metadata);
            return [
                ['id', item.examId || metadata.examId || item.id],
                ['title', title(item.title || item.examTitle || metadata.examTitle)],
                ...['path', 'examPath', 'resourcePath', 'legacyPath'].map(field => ['path', path(item[field])]),
                ...['filename', 'examFile', 'examFilename', 'pdfFilename', 'legacyFilename'].map(field => ['file', path(item[field])])
            ].filter(([, value]) => value).map(([kind, value]) => JSON.stringify([kind, value]));
        };
        const map = new Map();
        const remember = (alias, key) => {
            if (!map.has(alias)) map.set(alias, key);
            else if (map.get(alias) !== key) map.set(alias, null);
        };
        for (const exam of catalog) {
            const key = completionIdentity(exam, true);
            if (key) remember(JSON.stringify(['id', exam.id]), key);
        }
        let aliasesReady = false;
        // Completion is cross-library: the exam ID alone identifies an article.
        // Without a catalog match, an untyped record cannot be proven reading.
        return (record, requireCatalog = false) => {
            const id = record.examId || object(record.metadata).examId || record.id;
            const exact = id && map.get(JSON.stringify(['id', id]));
            if (exact) return exact;
            if (!aliasesReady) {
                for (const exam of catalog) {
                    const key = completionIdentity(exam, true);
                    if (key) for (const alias of aliases({ ...exam, examId: exam.id })) remember(alias, key);
                }
                aliasesReady = true;
            }
            const values = aliases(record);
            // Older releases may use another exam ID. Accept a unique catalog
            // alias, while keeping identical titles from guessing between exams.
            const matches = new Set(values.map(value => map.get(value)).filter(Boolean));
            if (matches.size === 1) return matches.values().next().value;
            if (matches.size > 1 || requireCatalog) return null;
            return completionIdentity(record);
        };
    }

    function buildIndex(records, options = {}) {
        const index = new Map();
        const resolveExam = buildExamResolver(options.exams);
        for (const parent of Array.isArray(records) ? records : []) {
            if (!eligible(parent)) continue;
            const entries = Array.isArray(parent.suiteEntrySummaries) && parent.suiteEntrySummaries.length
                ? parent.suiteEntrySummaries : parent.suiteEntries;
            // A suite contributes only its passages, never its aggregate score.
            for (const record of Array.isArray(entries) && entries.length ? entries : [parent]) {
                if (!record) continue;
                const type = String(record.type || object(record.metadata).type || parent.type || '').toLowerCase();
                if (type && type !== 'reading' && type !== 'reading-suite') continue;
                const key = resolveExam(record, !type);
                const value = percentage(record);
                const time = timestamp(record) || (record !== parent ? timestamp(parent) : 0);
                if (!key || value === null || !time) continue;
                const tieBreak = String(record.id || record.sessionId || parent.id || parent.sessionId || '');
                const previous = index.get(key);
                if (!previous || time > previous.timestamp
                    || (time === previous.timestamp && tieBreak > previous.tieBreak)) {
                    index.set(key, {
                        percentage: value, wrong: value < 60, timestamp: time, tieBreak,
                        date: new Date(time).toISOString(), duration: Number(record.duration) || 0
                    });
                }
            }
        }
        return index;
    }

    function normalizeSelection(value) {
        const selection = object(value);
        return {
            learningState: ['unattempted', 'completed', 'wrong'].includes(selection.learningState)
                ? selection.learningState : 'all',
            favoritesOnly: selection.favoritesOnly === true
        };
    }

    function filter(exams, selection, favorites, getStatus) {
        const active = normalizeSelection(selection);
        if (active.learningState === 'all' && !active.favoritesOnly) return exams;
        return exams.filter((exam) => {
            if (exam.type !== 'reading') return false;
            const status = getStatus(exam);
            const key = identity(exam, true);
            if (active.favoritesOnly && (!key || !favorites.has(key))) return false;
            if (active.learningState === 'unattempted') return !status;
            if (active.learningState === 'completed') return !!status;
            if (active.learningState === 'wrong') return !!status && status.wrong;
            return true;
        });
    }

    global.BrowseLearningState = { identity, completionIdentity, provenance, percentage, buildIndex, normalizeSelection, filter };
})(window);
